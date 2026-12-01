//! The installed plugins as the app holds them: one installer shared by
//! the work that runs on threads of its own, where the plugins live on
//! disk, and the plugins listed for the mode.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use otty_app_plugins::ListedPlugin;
use otty_plugin_manifest::{Manifest, PartRef};
use otty_plugin_process::{PluginProcess, RequestError};
use otty_plugin_releases::{
    CompilerError, HttpClient, InstalledFiles, Installer, PluginCompiler,
    UreqClient,
};
use otty_plugin_types::{InstallError, InstalledPlugin, PluginRecords};

/// The folder of the data folder that holds the installed plugins.
const PLUGINS_FOLDER: &str = "plugins";
/// The folder of the cache folder that keeps the icons of the tiles of
/// the catalog.
const CATALOG_ICONS_FOLDER: &str = "catalog-icons";

/// The installed plugins and everything that changes them, shared by the
/// work that runs on threads of its own; one change runs at a time. When
/// the records of the installed plugins could not be read, every change
/// answers why, and the records are left as they are.
#[derive(Clone)]
pub struct SharedInstaller {
    installer: Arc<Mutex<Result<Installer, InstallError>>>,
}

impl SharedInstaller {
    /// The installed plugins as `records` keep them, such as OTTY's state
    /// store, with their files in the data folder `data_dir`, and the last
    /// catalog of the registry `records` keep, the icons of its tiles in
    /// the cache folder `cache_dir`. The installer reaches the
    /// registry with OTTY's client and checks and compiles plugins in the
    /// plugin process `process` (issue 01 of spec
    /// 2026-11-27-plugins-on-trust), so a plugin that crashes the compiler
    /// takes down that process only.
    pub fn open(
        data_dir: &Path,
        cache_dir: &Path,
        records: Arc<dyn PluginRecords>,
        process: PluginProcess,
    ) -> Self {
        Self::open_with(
            data_dir,
            cache_dir,
            records,
            process,
            Box::new(UreqClient::new()),
        )
    }

    /// The installed plugins as [`SharedInstaller::open`] opens them, with
    /// the requests made by `http`: the tests give one with no network.
    pub(crate) fn open_with(
        data_dir: &Path,
        cache_dir: &Path,
        records: Arc<dyn PluginRecords>,
        process: PluginProcess,
        http: Box<dyn HttpClient>,
    ) -> Self {
        let opened = Installer::open(
            plugins_folder(data_dir),
            cache_dir.join(CATALOG_ICONS_FOLDER),
            records,
            http,
            Box::new(ProcessCompiler { process }),
        );
        if let Err(error) = &opened {
            log::warn!("the installed plugins can not be read: {error}");
        }

        Self {
            installer: Arc::new(Mutex::new(opened)),
        }
    }

    /// The installed plugins as the mode lists them; none when their
    /// records could not be read.
    pub fn plugins(&self) -> Vec<ListedPlugin> {
        self.with(|installer| Ok(listed(installer)))
            .unwrap_or_default()
    }

    /// Runs `work` on the installer, waiting for a change that runs.
    pub(crate) fn with<T>(
        &self,
        work: impl FnOnce(&mut Installer) -> Result<T, InstallError>,
    ) -> Result<T, InstallError> {
        let mut opened = self
            .installer
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        match opened.as_mut() {
            Ok(installer) => work(installer),
            Err(error) => Err(error.clone()),
        }
    }
}

/// The check and the compile of a plugin, run in the plugin process.
struct ProcessCompiler {
    process: PluginProcess,
}

impl PluginCompiler for ProcessCompiler {
    fn compile(
        &self,
        manifest: &Manifest,
        wasm: &Path,
    ) -> Result<(), CompilerError> {
        self.process.compile(manifest, wasm).map_err(compiler_error)
    }

    fn remove_compiled(&self, wasm_sha256: &str) -> Result<(), CompilerError> {
        self.process
            .remove_compiled(wasm_sha256)
            .map_err(compiler_error)
    }
}

/// Where the files of the installed plugins live: `<data_dir>/plugins/`,
/// such as `~/.local/share/otty/plugins/`.
///
/// # Example
///
/// ```
/// use std::path::{Path, PathBuf};
///
/// assert_eq!(
///     otty_app_plugins_io::plugins_folder(Path::new(
///         "/home/user/.local/share/otty"
///     )),
///     PathBuf::from("/home/user/.local/share/otty/plugins")
/// );
/// ```
pub fn plugins_folder(data_dir: &Path) -> PathBuf {
    data_dir.join(PLUGINS_FOLDER)
}

/// Each installed plugin of `installer` with the manifest and the icons
/// of its installed version, or why its manifest can not be read, such as
/// files that changed outside OTTY (issue 23 of spec
/// 2026-11-25-agents-review), and what the catalog of the registry says of
/// its version (issue 10 of spec 2026-11-27-plugins-on-trust). The load into Agents mode takes the manifest
/// and the icons from here, so they are read once (issue 08 of spec
/// 2026-11-27-agents-review-followups).
pub(crate) fn listed(installer: &Installer) -> Vec<ListedPlugin> {
    installer
        .plugins()
        .iter()
        .map(|plugin| {
            let folder = installer.folder_of(plugin);
            let manifest = InstalledFiles::read(&folder, plugin)
                .map(|files| files.into_parts().0);
            let icons = manifest
                .as_ref()
                .map(|manifest| part_icons(manifest, &folder, plugin))
                .unwrap_or_default();

            let mark = installer.mark_of(plugin);

            ListedPlugin::new(plugin.clone(), manifest, folder, icons, mark)
        })
        .collect()
}

/// The SVG of the icon of each part of `manifest`, in `folder`; a part
/// whose icon can not be read, or is no longer the file OTTY installed,
/// has none.
fn part_icons(
    manifest: &Manifest,
    folder: &Path,
    plugin: &InstalledPlugin,
) -> HashMap<PartRef, Vec<u8>> {
    manifest
        .parts()
        .into_iter()
        .filter_map(|part| {
            let icon = manifest.part(&part)?.icon();
            let svg = InstalledFiles::read_icon(folder, plugin, icon).ok()?;

            Some((part, svg))
        })
        .collect()
}

/// Why the plugin process did not check, compile or remove a plugin, as
/// the installer keeps it: the text of the engine's, the manifest's or
/// the process's reason, which the installer only shows.
fn compiler_error(error: RequestError) -> CompilerError {
    CompilerError::new(error.to_string())
}

#[cfg(test)]
mod tests {
    use mockall::mock;
    use otty_app_testing::temp_dir::TempDir;
    use otty_plugin_host::LoadError;
    use otty_plugin_process::fixtures::in_thread_process;
    use otty_plugin_process::{Refusal, Unanswered};
    use otty_plugin_types::{DiskWork, KeptCatalog};

    use super::*;

    mock! {
        /// The records of the installed plugins.
        Records {}

        impl PluginRecords for Records {
            fn load(&self) -> Result<Vec<InstalledPlugin>, InstallError>;
            fn save(&self, plugins: &[InstalledPlugin]) -> Result<(), InstallError>;
            fn last_update_check(&self) -> Result<Option<u64>, InstallError>;
            fn save_last_update_check(&self, seconds: u64) -> Result<(), InstallError>;
            fn kept_catalog(&self) -> Result<Option<KeptCatalog>, InstallError>;
            fn keep_catalog(&self, catalog: &KeptCatalog) -> Result<(), InstallError>;
        }
    }

    /// Records that can not be read list no plugin and refuse every
    /// change, so nothing is written over what they keep.
    #[test]
    fn records_that_can_not_be_read_list_nothing_and_refuse_changes() {
        let folder = TempDir::new("plugins-io-broken");
        let unreadable = InstallError::Disk {
            doing: DiskWork::ReadInstalledPlugins,
            reason: String::from("database is locked"),
        };
        let mut records = MockRecords::new();
        let answer = unreadable.clone();
        records.expect_load().returning(move || Err(answer.clone()));
        records.expect_last_update_check().returning(|| Ok(None));
        records.expect_save().never();
        let process = in_thread_process(&folder.path().join("cache"));

        let shared = SharedInstaller::open(
            &folder.path().join("data"),
            &folder.path().join("cache"),
            Arc::new(records),
            process,
        );

        assert!(shared.plugins().is_empty());
        assert_eq!(
            shared.with(|installer| installer.remove("x")),
            Err(unreadable)
        );
    }

    /// Why the plugin process refused a `.wasm` reaches the installer as
    /// the text of the engine's error.
    #[test]
    fn a_wasm_the_process_refuses_keeps_the_engines_reason() {
        let folder = TempDir::new("plugins-io-compile");
        let wasm = folder.path().join("plugin.wasm");
        std::fs::write(&wasm, b"not a component").expect("written");
        let compiler = ProcessCompiler {
            process: in_thread_process(&folder.path().join("cache")),
        };
        let manifest = Manifest::parse(
            "[plugin]\nid = \"example\"\nname = \"Example\"\nversion = \
             \"0.0.1\"\nwasm = \"plugin.wasm\"\n\n[[agents.agent]]\nid = \
             \"example\"\nname = \"Example\"\nicon = \"example.svg\"\n",
        )
        .expect("valid");

        let compiled = compiler.compile(&manifest, &wasm);

        let not_a_component = LoadError::Compile(String::new()).to_string();
        assert!(
            compiled.as_ref().is_err_and(|error| error
                .reason()
                .starts_with(&not_a_component)),
            "{compiled:?}"
        );
    }

    /// Any other reason of the plugin process, such as a request that took
    /// too long or an engine that is not set up, reaches the installer as
    /// the process's text.
    #[test]
    fn any_other_reason_of_the_process_is_kept_as_its_text() {
        let reasons = [
            RequestError::Unanswered(Unanswered::TooSlow(
                std::time::Duration::from_secs(30),
            )),
            RequestError::Refused(Refusal::NoEngine),
        ];

        for reason in reasons {
            assert_eq!(
                compiler_error(reason.clone()).reason(),
                reason.to_string()
            );
        }
    }
}
