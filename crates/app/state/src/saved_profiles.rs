//! What Agents mode keeps: what the user changed in the default profiles,
//! the profiles the user added and hid, the accounts with the places of the
//! keys the user gave them, OTTY's own logins, the plugins allowed to read
//! the system keyring, and that the Found by OTTY report was shown.
//!
//! The accounts, own logins and keyring consent belong to an installed
//! plugin, so a write skips those of a plugin that is not installed, and a
//! plugin's removal takes them with it. Only the place of a key is kept,
//! never the key. A default profile with nothing changed is not kept: it is
//! the same as no change.

use std::collections::HashMap;
use std::path::PathBuf;

use otty_agents::{
    AccountKey, AgentId, DefaultProfileChanges, GivenKey, KeyRef, OwnLogin,
    Profile, ProviderId,
};
use otty_app_agents::{HiddenProfile, SavedAccount, SavedProfiles};
use rusqlite::Connection;

use crate::app_values::{self, FOUND_REPORT_SHOWN};
use crate::error::{StateError, path_text};

/// What Agents mode kept.
pub(crate) fn read(
    connection: &Connection,
) -> Result<SavedProfiles, StateError> {
    let mut saved = SavedProfiles::default();

    for changes in read_default_changes(connection)? {
        saved = saved.with_default_changes(changes);
    }
    for profile in read_added(connection)? {
        saved = saved.with_added(profile);
    }
    for account in read_accounts(connection)? {
        saved = saved.with_saved_account(account);
    }
    for hidden in read_hidden(connection)? {
        saved = saved.with_hidden_profile(hidden);
    }
    for login in read_own_logins(connection)? {
        saved = saved.with_own_login(login);
    }
    for plugin in read_keyring_allowed(connection)? {
        saved = saved.with_keyring_allowed_for(&plugin);
    }

    let is_found_report_shown: Option<bool> =
        app_values::read(connection, FOUND_REPORT_SHOWN)?;
    if is_found_report_shown == Some(true) {
        saved = saved.with_found_report_shown();
    }

    Ok(saved)
}

/// Save `saved` in place of what Agents mode kept, skipping the rows of a
/// plugin that is not installed.
pub(crate) fn write(
    connection: &Connection,
    saved: &SavedProfiles,
) -> Result<(), StateError> {
    // The given keys go with their accounts.
    for table in [
        "profile_default_change",
        "profile_added",
        "profile_hidden",
        "account",
        "own_login",
        "keyring_allowed",
    ] {
        connection.execute(&format!("DELETE FROM {table}"), [])?;
    }

    write_profiles(connection, saved)?;
    write_accounts(connection, saved)?;
    write_plugin_choices(connection, saved)?;
    app_values::write(
        connection,
        FOUND_REPORT_SHOWN,
        &saved.is_found_report_shown(),
    )?;

    Ok(())
}

/// Insert the changes of the default profiles, the added profiles in
/// their order and the hidden profiles.
fn write_profiles(
    connection: &Connection,
    saved: &SavedProfiles,
) -> Result<(), StateError> {
    let mut insert_change = connection.prepare(
        "INSERT INTO profile_default_change (agent, name, config_dir)
         VALUES (?1, ?2, ?3)",
    )?;
    for changes in saved.default_changes() {
        if changes.name().is_none() && changes.config_dir().is_none() {
            continue;
        }
        let config_dir = changes.config_dir().map(path_text).transpose()?;
        insert_change.execute((
            changes.agent().as_str(),
            changes.name(),
            config_dir,
        ))?;
    }

    let mut insert_added = connection.prepare(
        "INSERT INTO profile_added (agent, config_dir, name, position)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (position, profile) in (0_i64..).zip(saved.added()) {
        insert_added.execute((
            profile.agent().as_str(),
            path_text(profile.config_dir())?,
            profile.name(),
            position,
        ))?;
    }

    // A profile hidden twice is kept once.
    let mut insert_hidden = connection.prepare(
        "INSERT OR IGNORE INTO profile_hidden (agent, config_dir) VALUES (?1, ?2)",
    )?;
    for hidden in saved.hidden_profiles() {
        insert_hidden.execute((
            hidden.agent().as_str(),
            path_text(hidden.config_dir())?,
        ))?;
    }

    Ok(())
}

/// Insert the accounts of the installed plugins with the places of the
/// keys the user gave them.
fn write_accounts(
    connection: &Connection,
    saved: &SavedProfiles,
) -> Result<(), StateError> {
    let mut insert_account = connection.prepare(
        "INSERT INTO account (plugin, id, name, hidden)
         SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM plugin WHERE id = ?1)",
    )?;
    let mut insert_key = connection.prepare(
        "INSERT INTO given_key (plugin, account, slot, kind, place)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;

    for account in saved.accounts() {
        let key = account.key();
        let inserted = insert_account.execute((
            key.plugin(),
            key.id(),
            account.name(),
            account.is_hidden(),
        ))?;
        if inserted == 0 {
            log::info!(
                "account {} of the removed plugin {} not saved",
                key.id(),
                key.plugin()
            );
            continue;
        }

        for given in account.given_keys() {
            let (kind, place) = match given.key() {
                KeyRef::File(path) => ("file", path_text(path)?),
                KeyRef::EnvVar(name) => ("env", name.as_str()),
            };
            insert_key.execute((
                key.plugin(),
                key.id(),
                given.slot(),
                kind,
                place,
            ))?;
        }
    }

    Ok(())
}

/// Insert the own logins and the keyring consent of the installed plugins.
fn write_plugin_choices(
    connection: &Connection,
    saved: &SavedProfiles,
) -> Result<(), StateError> {
    let mut insert_login = connection.prepare(
        "INSERT INTO own_login (id, plugin, provider, agent, position)
         SELECT ?1, ?2, ?3, ?4, ?5
         WHERE EXISTS (SELECT 1 FROM plugin WHERE id = ?2)",
    )?;
    for (position, login) in (0_i64..).zip(saved.own_logins()) {
        insert_login.execute((
            login.id(),
            login.plugin(),
            login.provider().as_str(),
            login.agent().as_str(),
            position,
        ))?;
    }

    let mut insert_keyring = connection.prepare(
        "INSERT INTO keyring_allowed (plugin)
         SELECT ?1 WHERE EXISTS (SELECT 1 FROM plugin WHERE id = ?1)",
    )?;
    for plugin in saved.keyring_allowed_plugins() {
        insert_keyring.execute([plugin])?;
    }

    Ok(())
}

/// The changes of the default profiles, by agent.
fn read_default_changes(
    connection: &Connection,
) -> Result<Vec<DefaultProfileChanges>, StateError> {
    let mut statement = connection.prepare(
        "SELECT agent, name, config_dir FROM profile_default_change ORDER BY agent",
    )?;

    let rows = statement
        .query_map([], |row| {
            let mut changes = DefaultProfileChanges::new(AgentId::new(
                row.get::<_, String>(0)?,
            ));
            if let Some(name) = row.get::<_, Option<String>>(1)? {
                changes = changes.with_name(name);
            }
            if let Some(config_dir) = row.get::<_, Option<String>>(2)? {
                changes = changes.with_config_dir(PathBuf::from(config_dir));
            }
            Ok(changes)
        })?
        .collect::<Result<_, _>>()?;

    Ok(rows)
}

/// The profiles the user added, in their order.
fn read_added(connection: &Connection) -> Result<Vec<Profile>, StateError> {
    let mut statement = connection.prepare(
        "SELECT agent, name, config_dir FROM profile_added ORDER BY position",
    )?;

    let rows = statement
        .query_map([], |row| {
            Ok(Profile::added(
                AgentId::new(row.get::<_, String>(0)?),
                row.get::<_, String>(1)?,
                PathBuf::from(row.get::<_, String>(2)?),
            ))
        })?
        .collect::<Result<_, _>>()?;

    Ok(rows)
}

/// The accounts with the places of their given keys, by plugin and id.
fn read_accounts(
    connection: &Connection,
) -> Result<Vec<SavedAccount>, StateError> {
    let mut given_keys = read_given_keys(connection)?;
    let mut statement = connection.prepare(
        "SELECT plugin, id, name, hidden FROM account ORDER BY plugin, id",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, bool>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let accounts = rows
        .into_iter()
        .map(|(plugin, id, name, is_hidden)| {
            let keys = given_keys
                .remove(&(plugin.clone(), id.clone()))
                .unwrap_or_default();
            SavedAccount::new(
                AccountKey::new(plugin, id),
                name,
                is_hidden,
                keys,
            )
        })
        .collect();

    Ok(accounts)
}

/// The places of the keys the user gave, by account, each account's by
/// slot.
fn read_given_keys(
    connection: &Connection,
) -> Result<HashMap<(String, String), Vec<GivenKey>>, StateError> {
    let mut statement = connection.prepare(
        "SELECT plugin, account, slot, kind, place FROM given_key
         ORDER BY plugin, account, slot",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut given_keys = HashMap::<(String, String), Vec<GivenKey>>::new();
    for (plugin, account, slot, kind, place) in rows {
        let key = match kind.as_str() {
            "file" => KeyRef::File(PathBuf::from(place)),
            _ => KeyRef::EnvVar(place),
        };
        given_keys
            .entry((plugin, account))
            .or_default()
            .push(GivenKey::new(slot, key));
    }

    Ok(given_keys)
}

/// The profiles the user hid, by agent and config folder.
fn read_hidden(
    connection: &Connection,
) -> Result<Vec<HiddenProfile>, StateError> {
    let mut statement = connection.prepare(
        "SELECT agent, config_dir FROM profile_hidden ORDER BY agent, config_dir",
    )?;

    let rows = statement
        .query_map([], |row| {
            Ok(HiddenProfile::new(
                AgentId::new(row.get::<_, String>(0)?),
                PathBuf::from(row.get::<_, String>(1)?),
            ))
        })?
        .collect::<Result<_, _>>()?;

    Ok(rows)
}

/// OTTY's own logins, in the order they were made.
fn read_own_logins(
    connection: &Connection,
) -> Result<Vec<OwnLogin>, StateError> {
    let mut statement = connection.prepare(
        "SELECT id, plugin, provider, agent FROM own_login ORDER BY position",
    )?;

    let rows = statement
        .query_map([], |row| {
            Ok(OwnLogin::new(
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                ProviderId::new(row.get::<_, String>(2)?),
                AgentId::new(row.get::<_, String>(3)?),
            ))
        })?
        .collect::<Result<_, _>>()?;

    Ok(rows)
}

/// The plugins allowed to read the system keyring, by id.
fn read_keyring_allowed(
    connection: &Connection,
) -> Result<Vec<String>, StateError> {
    let mut statement = connection
        .prepare("SELECT plugin FROM keyring_allowed ORDER BY plugin")?;

    let rows = statement
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;

    Ok(rows)
}

#[cfg(test)]
mod tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{
        account, own_login, plugin, saved_profiles_of, store_in,
    };

    #[test]
    fn saved_profiles_are_read_back_the_same() {
        let folder = TempDir::new("state-profiles");
        let store = store_in(&folder);
        store
            .write_plugins(&[plugin("anthropic")])
            .expect("the plugin is saved");
        let saved = saved_profiles_of("anthropic");

        store
            .write_saved_profiles(&saved)
            .expect("the profiles are saved");
        let read = store.read_saved_profiles().expect("the profiles are read");

        assert_eq!(read, saved);
    }

    #[test]
    fn nothing_saved_reads_as_empty() {
        let folder = TempDir::new("state-profiles-empty");
        let store = store_in(&folder);

        let read = store.read_saved_profiles().expect("the profiles are read");

        assert_eq!(read, SavedProfiles::default());
    }

    #[test]
    fn new_profiles_replace_the_saved_ones() {
        let folder = TempDir::new("state-profiles-replace");
        let store = store_in(&folder);
        store
            .write_plugins(&[plugin("anthropic")])
            .expect("the plugin is saved");
        store
            .write_saved_profiles(&saved_profiles_of("anthropic"))
            .expect("the first profiles are saved");
        let second = SavedProfiles::default().with_added(Profile::added(
            AgentId::new("codex"),
            "Codex (New)",
            PathBuf::from("/data/codex"),
        ));

        store
            .write_saved_profiles(&second)
            .expect("the second profiles are saved");

        assert_eq!(store.read_saved_profiles().expect("read"), second);
    }

    /// A plugin removed between a read and this write: its rows are
    /// skipped and the rest is saved.
    #[test]
    fn a_write_after_its_plugin_is_gone_saves_the_rest() {
        let folder = TempDir::new("state-profiles-gone");
        let store = store_in(&folder);
        store
            .write_plugins(&[plugin("openai")])
            .expect("the plugin is saved");
        let kept = SavedProfiles::default()
            .with_added(Profile::added(
                AgentId::new("codex"),
                "Codex (Work)",
                PathBuf::from("/home/user/.codex-work"),
            ))
            .with_account_name(
                &account("openai", "org:a"),
                Some(String::from("Acme")),
            )
            .with_own_login(own_login("openai", "a1"))
            .with_keyring_allowed_for("openai");
        let with_gone = kept
            .clone()
            .with_given_key_of(
                &account("anthropic", "org:b"),
                "admin",
                Some(KeyRef::EnvVar(String::from("ORG_KEY"))),
            )
            .with_own_login(own_login("anthropic", "b2"))
            .with_keyring_allowed_for("anthropic");

        let written = store.write_saved_profiles(&with_gone);

        assert!(written.is_ok(), "{written:?}");
        assert_eq!(store.read_saved_profiles().expect("read"), kept);
    }

    #[test]
    fn a_given_key_without_its_account_is_refused() {
        let folder = TempDir::new("state-profiles-key");
        let store = store_in(&folder);
        store
            .write_plugins(&[plugin("anthropic")])
            .expect("the plugin is saved");

        let failed = store.connection().execute(
            "INSERT INTO given_key (plugin, account, slot, kind, place)
             VALUES ('anthropic', 'org:none', 'admin', 'env', 'ORG_KEY')",
            [],
        );

        assert!(failed.is_err(), "{failed:?}");
    }

    #[test]
    fn a_default_profile_with_nothing_changed_is_not_kept() {
        let folder = TempDir::new("state-profiles-unchanged");
        let store = store_in(&folder);
        let unchanged = SavedProfiles::default().with_default_changes(
            DefaultProfileChanges::new(AgentId::new("codex")),
        );

        store
            .write_saved_profiles(&unchanged)
            .expect("the profiles are saved");

        assert_eq!(
            store.read_saved_profiles().expect("read"),
            SavedProfiles::default()
        );
    }
}
