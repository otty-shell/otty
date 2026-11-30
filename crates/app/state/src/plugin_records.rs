//! The store as the installer's plugin records: the installed plugins and
//! the time of the last daily update check, with a failure of the store
//! told as the installer tells a disk error.

use otty_plugin_types::{
    DiskWork, InstallError, InstalledPlugin, PluginRecords,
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
            .map_err(|error| disk_error(DiskWork::ReadInstalledPlugins, &error))
    }

    fn save_last_update_check(&self, seconds: u64) -> Result<(), InstallError> {
        self.write_last_update_check(seconds)
            .map_err(|error| disk_error(DiskWork::SaveInstalledPlugins, &error))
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
    use super::*;
    use crate::testing::plugin;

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
