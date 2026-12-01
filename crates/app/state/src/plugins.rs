//! The installed plugins: a row of `plugin` for each, the SHA-256 of its
//! files in `plugin_file_hash`, and its parts in `plugin_part`. The rows
//! of Agents mode (accounts, given keys, own logins, keyring consent) link
//! to `plugin`, so removing a plugin's row removes them too, and a write
//! changes a plugin that stays in place instead of removing it.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use otty_plugin_manifest::{PartKind, PluginVersion};
use otty_plugin_types::{FileHashes, InstalledPart, InstalledPlugin, Source};
use rusqlite::Connection;

use crate::error::{StateError, bad_row, json_column, path_text};

/// A row of `plugin`.
struct PluginRow {
    id: String,
    name: String,
    source_kind: String,
    source: String,
    version: String,
    tag: String,
    wasm: String,
}

/// The installed plugins, in the order they were installed.
pub(crate) fn read(
    connection: &Connection,
) -> Result<Vec<InstalledPlugin>, StateError> {
    let rows = read_plugin_rows(connection)?;
    let mut hashes = read_hashes(connection)?;
    let mut parts = read_parts(connection)?;

    let mut installed = Vec::with_capacity(rows.len());
    for row in rows {
        let source = match row.source_kind.as_str() {
            "local" => Source::Local {
                folder: PathBuf::from(row.source),
            },
            _ => Source::Registry {
                repository: row.source,
            },
        };
        let Some(version) = PluginVersion::parse(&row.version) else {
            return Err(bad_row(
                "plugin",
                format!("{:?} of {} is no version", row.version, row.id),
            ));
        };

        installed.push(InstalledPlugin::from_saved(
            &row.id,
            &row.name,
            source,
            version,
            &row.tag,
            &row.wasm,
            hashes.remove(&row.id).unwrap_or_default(),
            parts.remove(&row.id).unwrap_or_default(),
        ));
    }

    Ok(installed)
}

/// Save `installed` as the installed plugins: a plugin no longer among
/// them is removed with all its rows.
pub(crate) fn write(
    connection: &Connection,
    installed: &[InstalledPlugin],
) -> Result<(), StateError> {
    let mut saved_ids = connection.prepare("SELECT id FROM plugin")?;
    let saved_ids = saved_ids
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;

    for id in saved_ids {
        let is_kept = installed.iter().any(|plugin| plugin.id() == id);
        if !is_kept {
            // The rows of every group that belong to it go with it.
            connection.execute("DELETE FROM plugin WHERE id = ?1", [&id])?;
        }
    }
    for (position, plugin) in (0_i64..).zip(installed) {
        write_plugin(connection, position, plugin)?;
    }

    Ok(())
}

/// Save `plugin` at `position` of the list in place of its saved rows. Its
/// row is changed, not removed, so what Agents mode keeps for it stays.
fn write_plugin(
    connection: &Connection,
    position: i64,
    plugin: &InstalledPlugin,
) -> Result<(), StateError> {
    let (source_kind, source) = match plugin.source() {
        Source::Local { folder } => ("local", path_text(folder)?),
        // `source` keeps the repository of a plugin of the registry.
        Source::Registry { repository } => ("registry", repository.as_str()),
    };
    let id = plugin.id();

    connection.execute(
        "INSERT INTO plugin
         (id, name, source_kind, source, version, tag, wasm, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (id) DO UPDATE SET
             name = excluded.name,
             source_kind = excluded.source_kind,
             source = excluded.source,
             version = excluded.version,
             tag = excluded.tag,
             wasm = excluded.wasm,
             position = excluded.position",
        (
            id,
            plugin.name(),
            source_kind,
            source,
            plugin.version().to_string(),
            plugin.tag(),
            plugin.wasm(),
            position,
        ),
    )?;
    connection
        .execute("DELETE FROM plugin_file_hash WHERE plugin = ?1", [id])?;
    connection.execute("DELETE FROM plugin_part WHERE plugin = ?1", [id])?;

    let mut insert_hash = connection.prepare(
        "INSERT INTO plugin_file_hash (plugin, tag, file, hash)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (tag, files) in plugin.hashes() {
        for (file, hash) in files {
            insert_hash.execute((id, tag, file, hash))?;
        }
    }

    let mut insert_part = connection.prepare(
        "INSERT INTO plugin_part (plugin, kind, id, is_on, hosts, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (position, part) in (0_i64..).zip(plugin.parts()) {
        let part_ref = part.part();
        insert_part.execute((
            id,
            part_ref.kind().key(),
            part_ref.id(),
            part.is_on(),
            serde_json::to_string(part.hosts())?,
            position,
        ))?;
    }

    Ok(())
}

/// Every row of `plugin`, in the order they were installed.
fn read_plugin_rows(
    connection: &Connection,
) -> Result<Vec<PluginRow>, StateError> {
    let mut statement = connection.prepare(
        "SELECT id, name, source_kind, source, version, tag, wasm
         FROM plugin ORDER BY position",
    )?;

    let rows = statement
        .query_map([], |row| {
            Ok(PluginRow {
                id: row.get(0)?,
                name: row.get(1)?,
                source_kind: row.get(2)?,
                source: row.get(3)?,
                version: row.get(4)?,
                tag: row.get(5)?,
                wasm: row.get(6)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    Ok(rows)
}

/// The hashes of the files of each plugin, by plugin and release tag.
fn read_hashes(
    connection: &Connection,
) -> Result<HashMap<String, BTreeMap<String, FileHashes>>, StateError> {
    let mut statement = connection
        .prepare("SELECT plugin, tag, file, hash FROM plugin_file_hash")?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut hashes = HashMap::<String, BTreeMap<String, FileHashes>>::new();
    for (plugin, tag, file, hash) in rows {
        hashes
            .entry(plugin)
            .or_default()
            .entry(tag)
            .or_default()
            .insert(file, hash);
    }

    Ok(hashes)
}

/// The parts of each plugin, by plugin, in the order of its manifest.
fn read_parts(
    connection: &Connection,
) -> Result<HashMap<String, Vec<InstalledPart>>, StateError> {
    let mut statement = connection.prepare(
        "SELECT plugin, kind, id, is_on, hosts FROM plugin_part
         ORDER BY plugin, position",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, bool>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut parts = HashMap::<String, Vec<InstalledPart>>::new();
    for (plugin, kind, id, is_on, hosts) in rows {
        let Some(kind) = PartKind::from_key(&kind) else {
            let detail = format!("{kind:?} of {plugin} is no part kind");
            return Err(bad_row("plugin_part", detail));
        };
        let hosts: Vec<String> =
            json_column("plugin_part", &format!("hosts of {plugin}"), &hosts)?;

        let part = InstalledPart::new(kind, &id, is_on, hosts);
        parts.entry(plugin).or_default().push(part);
    }

    Ok(parts)
}

#[cfg(test)]
mod tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{agents_setup_of, plugin, store_in};

    /// The number of rows of `table` that belong to the plugin `id`.
    fn rows_of(store: &crate::store::Store, table: &str, id: &str) -> i64 {
        let column = if table == "plugin" { "id" } else { "plugin" };

        store
            .connection()
            .query_row(
                &format!("SELECT count(*) FROM {table} WHERE {column} = ?1"),
                [id],
                |row| row.get(0),
            )
            .expect("the rows are counted")
    }

    #[test]
    fn installed_plugins_are_read_back_the_same() {
        let folder = TempDir::new("state-plugins");
        let store = store_in(&folder);
        let mut local = plugin("local");
        local = InstalledPlugin::from_saved(
            local.id(),
            local.name(),
            Source::Local {
                folder: PathBuf::from("/home/user/src/otty-plugin-local"),
            },
            local.version().clone(),
            "0.1.0",
            local.wasm(),
            BTreeMap::new(),
            local.parts().to_vec(),
        );
        // Listed as installed, not by id.
        let installed = vec![local, plugin("anthropic")];

        store
            .write_plugins(&installed)
            .expect("the plugins are saved");
        let read = store.read_plugins().expect("the plugins are read");

        assert_eq!(read, installed);
    }

    #[test]
    fn a_plugin_of_the_registry_is_kept_as_registry() {
        let folder = TempDir::new("state-plugins-kind");
        let store = store_in(&folder);

        store
            .write_plugins(&[plugin("anthropic")])
            .expect("the plugin is saved");
        let kind: String = store
            .connection()
            .query_row(
                "SELECT source_kind FROM plugin WHERE id = 'anthropic'",
                [],
                |row| row.get(0),
            )
            .expect("the kind is read");

        assert_eq!(kind, "registry");
    }

    #[test]
    fn the_last_update_check_is_read_back() {
        let folder = TempDir::new("state-plugins-check");
        let store = store_in(&folder);

        let before = store.read_last_update_check().expect("read");
        store
            .write_last_update_check(1_763_600_000)
            .expect("the check is saved");
        let after = store.read_last_update_check().expect("read");

        assert_eq!(before, None);
        assert_eq!(after, Some(1_763_600_000));
    }

    /// Removing a plugin removes its parts, hashes, accounts, given keys,
    /// own logins and keyring consent, and leaves the other plugin's rows.
    #[test]
    fn a_removed_plugin_takes_its_rows_with_it() {
        let folder = TempDir::new("state-plugins-removed");
        let store = store_in(&folder);
        store
            .write_plugins(&[plugin("anthropic"), plugin("openai")])
            .expect("the plugins are saved");
        let both = agents_setup_of("anthropic");
        let openai = agents_setup_of("openai");
        let mut saved = both;
        for account in openai.accounts() {
            saved = saved.with_saved_account(account.clone());
        }
        for login in openai.own_logins() {
            saved = saved.with_own_login(login.clone());
        }
        let saved = saved.with_keyring_allowed_for("openai");
        store
            .write_agents_setup(&saved)
            .expect("the profiles are saved");

        store
            .write_plugins(&[plugin("openai")])
            .expect("the plugins are saved");

        for table in [
            "plugin",
            "plugin_part",
            "plugin_file_hash",
            "account",
            "given_key",
            "own_login",
            "keyring_allowed",
        ] {
            assert_eq!(rows_of(&store, table, "anthropic"), 0, "{table}");
            assert!(rows_of(&store, table, "openai") > 0, "{table}");
        }
        assert_eq!(
            store.read_plugins().expect("the plugins are read"),
            [plugin("openai")]
        );
    }

    /// An update writes the plugin again: what Agents mode keeps for it
    /// stays, and the parts are the new ones.
    #[test]
    fn a_plugin_written_again_keeps_the_rows_of_agents_mode() {
        let folder = TempDir::new("state-plugins-updated");
        let store = store_in(&folder);
        store
            .write_plugins(&[plugin("anthropic")])
            .expect("the plugin is saved");
        store
            .write_agents_setup(&agents_setup_of("anthropic"))
            .expect("the profiles are saved");
        let old = plugin("anthropic");
        let updated = InstalledPlugin::from_saved(
            old.id(),
            "Anthropic",
            old.source().clone(),
            PluginVersion::parse("0.2.0").expect("a version"),
            "v0.2.0",
            old.wasm(),
            old.hashes().clone(),
            old.parts()[..1].to_vec(),
        );

        store
            .write_plugins(std::slice::from_ref(&updated))
            .expect("the update is saved");

        assert_eq!(store.read_plugins().expect("read"), [updated]);
        assert_eq!(
            store.read_agents_setup().expect("read"),
            agents_setup_of("anthropic")
        );
    }

    #[test]
    fn a_part_of_a_plugin_that_is_not_installed_is_refused() {
        let folder = TempDir::new("state-plugins-part");
        let store = store_in(&folder);

        let failed = store.connection().execute(
            "INSERT INTO plugin_part (plugin, kind, id, is_on)
             VALUES ('gone', 'agents.agent', 'gone-agent', 1)",
            [],
        );

        assert!(failed.is_err(), "{failed:?}");
    }
}
