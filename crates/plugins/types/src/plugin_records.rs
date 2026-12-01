//! Where the installer keeps the installed plugins between runs.

use crate::catalog::KeptCatalog;
use crate::install_error::InstallError;
use crate::installed_plugin::InstalledPlugin;

/// Where the installer keeps the installed plugins, the time of its last
/// daily update check and the last catalog of the registry it read
/// between runs: OTTY's state database in the app.
///
/// It is a trait because it crosses the storage boundary:
/// `otty-plugin-releases` is a library that must not depend on a crate of
/// the app, and the app's state store must not reach the plugin engine
/// through the installer. So the installer takes this trait,
/// `otty-app-state` implements it, and the installer's tests use a mock.
///
/// # Example
///
/// ```
/// use std::sync::Mutex;
///
/// use otty_plugin_types::{
///     InstallError, InstalledPlugin, KeptCatalog, PluginRecords,
/// };
///
/// /// The records of one run, kept in memory.
/// #[derive(Default)]
/// struct InMemory {
///     plugins: Mutex<Vec<InstalledPlugin>>,
///     last_check: Mutex<Option<u64>>,
///     catalog: Mutex<Option<KeptCatalog>>,
/// }
///
/// impl PluginRecords for InMemory {
///     fn load(&self) -> Result<Vec<InstalledPlugin>, InstallError> {
///         Ok(self.plugins.lock().expect("not poisoned").clone())
///     }
///
///     fn save(
///         &self,
///         plugins: &[InstalledPlugin],
///     ) -> Result<(), InstallError> {
///         *self.plugins.lock().expect("not poisoned") = plugins.to_vec();
///         Ok(())
///     }
///
///     fn last_update_check(&self) -> Result<Option<u64>, InstallError> {
///         Ok(*self.last_check.lock().expect("not poisoned"))
///     }
///
///     fn save_last_update_check(
///         &self,
///         seconds: u64,
///     ) -> Result<(), InstallError> {
///         *self.last_check.lock().expect("not poisoned") = Some(seconds);
///         Ok(())
///     }
///
///     fn kept_catalog(&self) -> Result<Option<KeptCatalog>, InstallError> {
///         Ok(self.catalog.lock().expect("not poisoned").clone())
///     }
///
///     fn keep_catalog(
///         &self,
///         catalog: &KeptCatalog,
///     ) -> Result<(), InstallError> {
///         *self.catalog.lock().expect("not poisoned") = Some(catalog.clone());
///         Ok(())
///     }
/// }
///
/// let records = InMemory::default();
///
/// assert_eq!(records.load(), Ok(Vec::new()));
/// ```
pub trait PluginRecords: Send + Sync {
    /// The installed plugins, in the order they were installed; none
    /// before the first install.
    fn load(&self) -> Result<Vec<InstalledPlugin>, InstallError>;

    /// Keep `plugins` as the installed plugins, in place of those kept
    /// before. A plugin that is no longer among them is removed.
    fn save(&self, plugins: &[InstalledPlugin]) -> Result<(), InstallError>;

    /// When the last daily update check ran, in seconds since 1970, or
    /// `None` before the first one.
    fn last_update_check(&self) -> Result<Option<u64>, InstallError>;

    /// Keep that the daily update check ran at `seconds` since 1970.
    fn save_last_update_check(&self, seconds: u64) -> Result<(), InstallError>;

    /// The last catalog of the registry the installer read, or `None`
    /// before the first read.
    fn kept_catalog(&self) -> Result<Option<KeptCatalog>, InstallError>;

    /// Keep `catalog` as the last catalog read, in place of the one kept
    /// before.
    fn keep_catalog(&self, catalog: &KeptCatalog) -> Result<(), InstallError>;
}
