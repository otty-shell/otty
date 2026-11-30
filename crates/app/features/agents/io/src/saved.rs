//! What Agents mode keeps, in OTTY's state database (`otty-app-state`): the
//! profiles the user added, changed and hid, the accounts with the places
//! of the keys the user gave them, OTTY's own logins and the choices of the
//! mode. The store keeps the rows of an account, an own login or a keyring
//! consent only while their plugin is installed, so a removed plugin's rows
//! are gone the next time this is read.
//!
//! An own login's folder is `<plugins folder>/<plugin>/accounts/<id>/`
//! (issue 13 of spec 2026-11-23-accounts-apart-from-profiles), so one whose
//! id or plugin is not a plain name, as a hand edit of the database could
//! make, is not read: its folder would be another place.

use otty_app_agents::{SavedProfiles, SavedProfilesError};
use otty_app_state::{StateError, Store};

/// Read what Agents mode keeps from `store`, with why it could not be
/// read. Nothing kept is the first start: no changes and nothing to tell.
/// A read that fails gives no changes and why.
pub(crate) fn read_saved(
    store: &Store,
) -> (SavedProfiles, Option<SavedProfilesError>) {
    saved_of(store.read_saved_profiles())
}

/// Save `saved` in `store` in place of what Agents mode kept.
pub(crate) fn write_saved(
    store: &Store,
    saved: &SavedProfiles,
) -> Result<(), SavedProfilesError> {
    store.write_saved_profiles(saved).map_err(|error| {
        log::warn!("saving the agent profiles failed: {error}");
        SavedProfilesError::new(format!("{error}"))
    })
}

/// What a read of the store gives Agents mode: what it kept, without the
/// own logins that are no plain names, or no changes and why.
fn saved_of(
    read: Result<SavedProfiles, StateError>,
) -> (SavedProfiles, Option<SavedProfilesError>) {
    let mut saved = match read {
        Ok(saved) => saved,
        Err(error) => {
            log::warn!("{error}; using the default agent profiles");
            let problem = SavedProfilesError::new(format!("{error}"));
            return (SavedProfiles::default(), Some(problem));
        },
    };

    let elsewhere: Vec<String> = saved
        .own_logins()
        .iter()
        .filter(|login| {
            !is_plain_id(login.id()) || !is_plain_id(login.plugin())
        })
        .map(|login| login.id().to_string())
        .collect();
    for id in elsewhere {
        log::warn!("the own login {id:?} is no plain name; not read");
        saved = saved.without_own_login(&id);
    }

    (saved, None)
}

/// Whether `id` can name a folder of the path of an own login: letters,
/// digits, `-` and `_` only, not empty.
fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().all(|char| {
            char.is_ascii_alphanumeric() || matches!(char, '-' | '_')
        })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use otty_agents::{
        Account, AccountKind, AgentId, KeyRef, OwnLogin, Profile, ProviderId,
    };
    use otty_plugin_manifest::PluginVersion;
    use otty_plugin_types::{InstalledPlugin, Source};

    use super::*;

    /// The installed plugin `id`, with no parts.
    fn plugin(id: &str) -> InstalledPlugin {
        InstalledPlugin::from_saved(
            id,
            id,
            Source::Release {
                url: format!("https://github.com/someone/{id}"),
            },
            PluginVersion::parse("0.1.0").expect("a version"),
            "v0.1.0",
            &format!("{id}.wasm"),
            BTreeMap::new(),
            Vec::new(),
        )
    }

    fn organization(plugin: &str) -> Account {
        Account::new(
            plugin,
            ProviderId::new(format!("{plugin}-cloud")),
            "org:made-up",
            "Made-up org",
            AccountKind::Organization,
            Vec::new(),
        )
    }

    fn own_login(plugin: &str, id: &str) -> OwnLogin {
        OwnLogin::new(
            id,
            plugin,
            ProviderId::new(format!("{plugin}-cloud")),
            AgentId::new("codex"),
        )
    }

    /// What Agents mode keeps for the plugin `plugin`: a named account
    /// with a given key, an own login and the keyring consent.
    fn kept_for(saved: SavedProfiles, plugin: &str) -> SavedProfiles {
        saved
            .with_account_name(
                &organization(plugin),
                Some(String::from("Acme")),
            )
            .with_given_key_of(
                &organization(plugin),
                "admin",
                Some(KeyRef::EnvVar(String::from("ORG_KEY"))),
            )
            .with_own_login(own_login(plugin, &format!("{plugin}-6f0c1e2a")))
            .with_keyring_allowed_for(plugin)
    }

    fn work_profile() -> SavedProfiles {
        SavedProfiles::default().with_added(Profile::added(
            AgentId::new("codex"),
            "Codex (Work)",
            PathBuf::from("/home/user/.codex-work"),
        ))
    }

    #[test]
    fn nothing_kept_is_no_change_and_nothing_to_tell() {
        let (saved, problem) = read_saved(&Store::in_memory());

        assert_eq!(saved, SavedProfiles::default());
        assert_eq!(problem, None);
    }

    #[test]
    fn what_was_saved_is_read_back() {
        let store = Store::in_memory();
        store
            .write_plugins(&[plugin("openai")])
            .expect("the plugin is saved");
        let saved = kept_for(work_profile(), "openai");

        let written = write_saved(&store, &saved);
        let (read, problem) = read_saved(&store);

        assert_eq!(written, Ok(()));
        assert_eq!(problem, None);
        assert_eq!(read, saved);
    }

    /// After a plugin is removed, Agents mode reads what it keeps again:
    /// the removed plugin's accounts with their given keys, its own logins
    /// and its keyring consent are gone, the rest stays.
    #[test]
    fn a_read_after_a_plugin_is_removed_has_nothing_of_it() {
        let store = Store::in_memory();
        store
            .write_plugins(&[plugin("openai"), plugin("anthropic")])
            .expect("the plugins are saved");
        let both = kept_for(kept_for(work_profile(), "openai"), "anthropic");
        write_saved(&store, &both).expect("saved");

        store
            .write_plugins(&[plugin("openai")])
            .expect("the plugin is removed");
        let (read, problem) = read_saved(&store);

        assert_eq!(problem, None);
        assert_eq!(read, kept_for(work_profile(), "openai"));
        assert!(read.given_keys_of(&organization("anthropic")).is_empty());
        assert!(!read.is_keyring_allowed_for("anthropic"));
        assert!(
            read.own_logins()
                .iter()
                .all(|login| login.plugin() == "openai")
        );
    }

    /// A read that fails gives no changes, and the user is told why.
    #[test]
    fn a_failed_read_gives_no_change_and_tells_why() {
        let failed = Err(StateError::Damaged(String::from("page 3")));

        let (saved, problem) = saved_of(failed);

        let reason = format!("{}", StateError::Damaged(String::from("page 3")));
        assert_eq!(saved, SavedProfiles::default());
        assert_eq!(problem, Some(SavedProfilesError::new(reason)));
    }

    #[test]
    fn a_write_skips_the_rows_of_a_plugin_that_is_not_installed() {
        let store = Store::in_memory();
        let of_a_gone_plugin = kept_for(work_profile(), "gone");

        let written = write_saved(&store, &of_a_gone_plugin);

        assert_eq!(written, Ok(()));
        assert_eq!(read_saved(&store).0, work_profile());
    }

    /// An own login whose id or plugin is no plain name is not read: its
    /// folder would be another place.
    #[test]
    fn an_own_login_that_is_no_plain_name_is_not_read() {
        let kept = work_profile()
            .with_own_login(own_login("openai", "6f0c1e2a"))
            .with_own_login(own_login("openai", "../../escape"))
            .with_own_login(own_login("../openai", "7a1d2b3c"));

        let (saved, problem) = saved_of(Ok(kept));

        assert_eq!(problem, None);
        assert_eq!(saved.own_logins(), [own_login("openai", "6f0c1e2a")]);
    }
}
