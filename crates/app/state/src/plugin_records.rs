//! The store as the installer's plugin records: the installed plugins,
//! the time of the last daily update check and the last catalog of the
//! plugin registry read, with a failure of the store told as the installer
//! tells a disk error.
//!
//! It stays apart from `store.rs` on purpose: it is the seam to the
//! installer's contract and turns store errors into installer errors,
//! which none of the store's own reads and writes do.

use otty_plugin_types::{
    DiskWork, InstallError, InstalledPlugin, KeptCatalog, PluginRecords,
};

use crate::error::StateError;
use crate::store::Store;

/// The plugin records of `otty-plugin-releases` kept in the store, so the
/// installer saves into `state.db` without depending on the app.
impl PluginRecords for Store {
    fn load(&self) -> Result<Vec<InstalledPlugin>, InstallError> {
        self.read_plugins()
            .map_err(|error| disk_error(DiskWork::ReadInstalledPlugins, &error))
    }

    fn save(&self, plugins: &[InstalledPlugin]) -> Result<(), InstallError> {
        self.write_plugins(plugins)
            .map_err(|error| disk_error(DiskWork::SaveInstalledPlugins, &error))
    }

    fn last_update_check(&self) -> Result<Option<u64>, InstallError> {
        self.read_last_update_check()
            .map_err(|error| disk_error(DiskWork::ReadUpdateCheckTime, &error))
    }

    fn save_last_update_check(&self, seconds: u64) -> Result<(), InstallError> {
        self.write_last_update_check(seconds)
            .map_err(|error| disk_error(DiskWork::SaveUpdateCheckTime, &error))
    }

    fn kept_catalog(&self) -> Result<Option<KeptCatalog>, InstallError> {
        self.read_plugin_catalog()
            .map_err(|error| disk_error(DiskWork::ReadCatalog, &error))
    }

    fn keep_catalog(&self, catalog: &KeptCatalog) -> Result<(), InstallError> {
        self.write_plugin_catalog(catalog)
            .map_err(|error| disk_error(DiskWork::SaveCatalog, &error))
    }
}

/// The installer's disk error for `error` of the store while `doing`.
fn disk_error(doing: DiskWork, error: &StateError) -> InstallError {
    InstallError::Disk {
        doing,
        reason: format!("{error}"),
    }
}

#[cfg(test)]
mod tests {
    use otty_app_testing::temp_dir::TempDir;
    use rusqlite::Connection;

    use super::*;
    use crate::store::STATE_FILE;
    use crate::testing::{plugin, store_in};

    #[test]
    fn the_records_keep_the_plugins_and_the_update_check() {
        let store = Store::in_memory();
        let records: &dyn PluginRecords = &store;
        let installed = [plugin("openai"), plugin("anthropic")];

        let before = (records.load(), records.last_update_check());
        records.save(&installed).expect("the plugins are kept");
        records
            .save_last_update_check(1_763_600_000)
            .expect("the check is kept");

        assert_eq!(before, (Ok(Vec::new()), Ok(None)));
        assert_eq!(records.load(), Ok(installed.to_vec()));
        assert_eq!(records.last_update_check(), Ok(Some(1_763_600_000)));
    }

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: the last catalog of
    /// the registry read is kept, in place of the one before, and read
    /// back at the next start.
    #[test]
    fn the_records_keep_the_last_catalog_read() {
        let folder = TempDir::new("state-records-catalog");
        let records: &dyn PluginRecords = &store_in(&folder);
        let before = records.kept_catalog();

        records
            .keep_catalog(&KeptCatalog::new("{\"old\": 1}", 1_763_600_000))
            .expect("kept");
        records
            .keep_catalog(&KeptCatalog::new("{\"new\": 2}", 1_763_700_000))
            .expect("kept");
        let reopened = store_in(&folder);

        assert_eq!(before, Ok(None));
        assert_eq!(
            PluginRecords::kept_catalog(&reopened),
            Ok(Some(KeptCatalog::new("{\"new\": 2}", 1_763_700_000)))
        );
    }

    /// Review 5: a failed read or save of the time of the last update
    /// check is told as that, not as a read or save of the installed
    /// plugins.
    #[test]
    fn a_failed_update_check_time_is_told_as_its_own_work() {
        let folder = TempDir::new("state-records-update-check");
        store_in(&folder)
            .connection()
            .execute(
                "INSERT INTO app_value (key, value)
                 VALUES ('plugins.last_update_check', '\"soon\"')",
                [],
            )
            .expect("a bad time is kept");
        Connection::open(folder.path().join(STATE_FILE))
            .and_then(|connection| {
                connection.pragma_update(None, "user_version", 7)
            })
            .expect("a newer OTTY moved the version on");
        let read_only = store_in(&folder);
        let records: &dyn PluginRecords = &read_only;

        let read = records.last_update_check();
        let saved = records.save_last_update_check(1_763_600_000);

        assert!(
            matches!(
                read,
                Err(InstallError::Disk {
                    doing: DiskWork::ReadUpdateCheckTime,
                    ..
                })
            ),
            "{read:?}"
        );
        assert!(
            matches!(
                saved,
                Err(InstallError::Disk {
                    doing: DiskWork::SaveUpdateCheckTime,
                    ..
                })
            ),
            "{saved:?}"
        );
    }

    /// A store that only reads refuses the save as a disk error the
    /// Plugins page tells: what OTTY was doing, and why.
    #[test]
    fn a_failure_of_the_store_is_a_disk_error_of_the_installer() {
        let error =
            disk_error(DiskWork::SaveInstalledPlugins, &StateError::ReadOnly);

        assert_eq!(
            error,
            InstallError::Disk {
                doing: DiskWork::SaveInstalledPlugins,
                reason: format!("{}", StateError::ReadOnly),
            }
        );
    }
}
