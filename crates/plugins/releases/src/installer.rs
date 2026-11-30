//! The installed plugins: install one from a release or a folder, turn a
//! part on or off, remove one (spec 2026-11-19-agent-plugins, "Install
//! and update flow"). Updates and reloads are in `installer/updates.rs`.

pub(crate) mod updates;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use otty_plugin_manifest::{Manifest, PartRef};
use otty_plugin_types::{
    DiskWork, FileHashes, InstallError, InstallPlan, InstallStep,
    InstalledPlugin, PluginRecords, RepositoryUrl,
};

use crate::choose::{Picked, list_releases, pick_release};
use crate::compiler::PluginCompiler;
use crate::http::HttpClient;
use crate::package::{self, hashes_of, sha256_hex};

/// The installed plugins and everything that changes them. Each change is
/// kept in the plugin records before it returns.
pub struct Installer {
    /// `~/.local/share/otty/plugins/`: one folder per plugin and version.
    plugins_folder: PathBuf,
    records: Arc<dyn PluginRecords>,
    http: Box<dyn HttpClient>,
    compiler: Box<dyn PluginCompiler>,
    plugins: Vec<InstalledPlugin>,
    /// When the last daily update check ran, in seconds since 1970.
    last_update_check: Option<u64>,
    report: Box<dyn Fn(InstallStep) + Send>,
}

impl Installer {
    /// The installed plugins.
    pub fn plugins(&self) -> &[InstalledPlugin] {
        &self.plugins
    }

    /// The installed plugin `id`.
    pub fn plugin(&self, id: &str) -> Option<&InstalledPlugin> {
        self.plugins.iter().find(|plugin| plugin.id() == id)
    }

    /// The folder that holds the files of the installed version of
    /// `plugin`: `<plugins folder>/<id>/<version>/`.
    pub fn folder_of(&self, plugin: &InstalledPlugin) -> PathBuf {
        version_folder(
            &self.plugins_folder,
            plugin.id(),
            &plugin.version().to_string(),
        )
    }

    /// The installed plugins as `records` keep them, with their files in
    /// `plugins_folder`, such as `~/.local/share/otty/plugins/`.
    pub fn open(
        plugins_folder: PathBuf,
        records: Arc<dyn PluginRecords>,
        http: Box<dyn HttpClient>,
        compiler: Box<dyn PluginCompiler>,
    ) -> Result<Self, InstallError> {
        let plugins = records.load()?;
        let last_update_check = records.last_update_check()?;

        Ok(Self {
            plugins_folder,
            records,
            http,
            compiler,
            plugins,
            last_update_check,
            report: Box::new(no_report),
        })
    }

    /// Runs `work` on this installer with each step of the installs,
    /// updates and reloads it does sent to `report` as it reaches it, so
    /// a window can show how far the work is. Outside `work` the steps go
    /// nowhere.
    ///
    /// ```no_run
    /// # use otty_plugin_releases::Installer;
    /// # use otty_plugin_types::{InstallError, InstallStep};
    /// # fn find(installer: &mut Installer) -> Result<(), InstallError> {
    /// let url = "https://github.com/someone/otty-plugin-example";
    /// let plan = installer.with_steps(
    ///     |step: InstallStep| println!("{step:?}"),
    ///     |installer| installer.find_release(url, false),
    /// )?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_steps<T>(
        &mut self,
        report: impl Fn(InstallStep) + Send + 'static,
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.report = Box::new(report);
        let given = work(self);
        self.report = Box::new(no_report);

        given
    }

    /// The newest release of the GitHub repository `url` this OTTY can
    /// run, checked and ready for the install dialog. Only its manifest is
    /// downloaded. Pre-releases count only with `include_prereleases`.
    pub fn find_release(
        &self,
        url: &str,
        include_prereleases: bool,
    ) -> Result<InstallPlan, InstallError> {
        let package = self.newest_package(url, include_prereleases)?;

        self.plan_for(package)
    }

    /// The plugin in the local folder `folder` ("Add plugin from
    /// folder…"), checked and ready for the install dialog.
    pub fn find_local(
        &self,
        folder: &Path,
    ) -> Result<InstallPlan, InstallError> {
        let package = package::of_folder(folder, &self.report)?;

        self.plan_for(package)
    }

    /// Installs the plugin of `plan`: downloads or copies its files,
    /// checks them, compiles it and records it with every part on. A part
    /// whose id or host another plugin serves too is on as well: both
    /// read (issue 29).
    pub fn install(&mut self, plan: &InstallPlan) -> Result<(), InstallError> {
        self.check_id_is_free(plan)?;

        self.install_package(plan)
    }

    /// Turns the part `part` of the plugin `plugin_id` on or off; the
    /// parts of other plugins stay as they are.
    pub fn set_part_on(
        &mut self,
        plugin_id: &str,
        part: &PartRef,
        on: bool,
    ) -> Result<(), InstallError> {
        let Some(plugin) = self.plugin(plugin_id) else {
            return Err(InstallError::NotInstalled(plugin_id.to_string()));
        };
        if plugin.part(part).is_none() {
            return Err(InstallError::NoSuchPart {
                plugin: plugin_id.to_string(),
                part: part.clone(),
            });
        }

        if let Some(plugin) = self.plugin_mut(plugin_id) {
            plugin.set_part_on(part, on);
        }

        self.save()
    }

    /// Removes the plugin `plugin_id`: its record, its folder and its
    /// compiled copy. The records drop what Agents mode keeps for it with
    /// its record; the app tells Agents mode, which reads it again.
    pub fn remove(&mut self, plugin_id: &str) -> Result<(), InstallError> {
        let Some(index) = self
            .plugins
            .iter()
            .position(|plugin| plugin.id() == plugin_id)
        else {
            return Err(InstallError::NotInstalled(plugin_id.to_string()));
        };

        let removed = self.plugins.remove(index);
        self.save()?;

        remove_folder(&self.plugins_folder.join(plugin_id));
        if let Some(hash) = removed.wasm_sha256() {
            self.forget_compiled(hash);
        }

        Ok(())
    }

    /// The install plan `package`, refused when its id is taken.
    /// The newest release of the GitHub repository `url` this OTTY can
    /// run, newer than `installed` when it is given, and the newest release
    /// skipped for needing a newer OTTY. Pre-releases count only with
    /// `include_prereleases`.
    fn newest_release(
        &self,
        url: &str,
        installed: Option<&InstalledPlugin>,
        include_prereleases: bool,
    ) -> Result<Picked, InstallError> {
        let repository = RepositoryUrl::parse(url)?;

        let releases =
            list_releases(self.http.as_ref(), &self.report, &repository)?;

        pick_release(
            self.http.as_ref(),
            &self.report,
            &repository,
            &releases,
            installed,
            include_prereleases,
        )
    }

    /// The package of the newest release of the GitHub repository `url`
    /// this OTTY can run, or why there is none: no release, or only
    /// releases that need a newer OTTY.
    fn newest_package(
        &self,
        url: &str,
        include_prereleases: bool,
    ) -> Result<InstallPlan, InstallError> {
        let picked = self.newest_release(url, None, include_prereleases)?;

        let Some(package) = picked.package else {
            return Err(match picked.too_new {
                Some(skipped) => skipped.needs_newer_otty(),
                None => InstallError::NoRelease,
            });
        };
        Ok(package)
    }

    fn plan_for(
        &self,
        package: InstallPlan,
    ) -> Result<InstallPlan, InstallError> {
        self.check_id_is_free(&package)?;

        Ok(package)
    }

    /// Refuses a plugin whose id is installed already.
    fn check_id_is_free(
        &self,
        package: &InstallPlan,
    ) -> Result<(), InstallError> {
        let Some(installed) = self.plugin(package.id()) else {
            return Ok(());
        };

        if installed.source() == package.source() {
            return Err(InstallError::AlreadyInstalled(
                package.id().to_string(),
            ));
        }
        Err(InstallError::IdTaken {
            id: package.id().to_string(),
            origin: installed.source().origin(),
        })
    }

    /// Installs `package` as a new plugin, every part on.
    fn install_package(
        &mut self,
        package: &InstallPlan,
    ) -> Result<(), InstallError> {
        let files = package::fetch(package, self.http.as_ref(), &self.report)?;
        let hashes = hashes_of(&files);
        self.put_in_place(package, &files)?;

        let mut plugin = InstalledPlugin::new(
            package.manifest(),
            package.source().clone(),
            package.tag(),
        );
        plugin.record_hashes(package.tag(), hashes);
        self.plugins.push(plugin);

        self.save()
    }

    /// Writes `files` to the folder of the package's version through a
    /// staging folder, and compiles the `.wasm`. A version folder that is
    /// there already, as on a reload, is replaced.
    fn put_in_place(
        &self,
        package: &InstallPlan,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), InstallError> {
        let manifest = package.manifest();
        let plugin_folder = self.plugins_folder.join(package.id());
        let staging = plugin_folder.join(".staging");
        let target = version_folder(
            &self.plugins_folder,
            package.id(),
            &manifest.plugin().version().to_string(),
        );
        let disk = |doing: DiskWork| {
            move |error: std::io::Error| {
                InstallError::disk(doing.clone(), &error)
            }
        };

        remove_folder(&staging);
        fs::create_dir_all(&staging)
            .map_err(disk(DiskWork::CreatePluginFolder))?;
        for (name, bytes) in files {
            fs::write(staging.join(name), bytes)
                .map_err(disk(DiskWork::WritePluginFiles))?;
        }

        (self.report)(InstallStep::Compiling);
        let compiled = self
            .compiler
            .compile(manifest, &staging.join(manifest.plugin().wasm()));
        if let Err(error) = compiled {
            // The engine may have compiled it before refusing its imports
            // or exports: that copy goes too.
            if let Some(bytes) = files.get(manifest.plugin().wasm()) {
                self.forget_compiled(&sha256_hex(bytes));
            }
            remove_folder(&staging);
            return Err(InstallError::Compile(error));
        }

        (self.report)(InstallStep::PuttingInPlace);
        if target.exists() {
            fs::remove_dir_all(&target)
                .map_err(disk(DiskWork::ReplacePluginFolder))?;
        }
        fs::rename(&staging, &target).map_err(disk(DiskWork::MovePluginFolder))
    }

    /// Removes the compiled copy of a `.wasm`; a failure only leaves a
    /// file in the cache.
    fn forget_compiled(&self, wasm_sha256: &str) {
        if let Err(reason) = self.compiler.remove_compiled(wasm_sha256) {
            log::warn!(
                "a compiled plugin could not be removed from the cache: {reason}"
            );
        }
    }

    /// The installed plugin `id`, to change.
    fn plugin_mut(&mut self, id: &str) -> Option<&mut InstalledPlugin> {
        self.plugins.iter_mut().find(|plugin| plugin.id() == id)
    }

    /// Keep the installed plugins in the records.
    fn save(&self) -> Result<(), InstallError> {
        self.records.save(&self.plugins)
    }
}

/// Where the steps go outside [`Installer::with_steps`]: nowhere.
fn no_report(_: InstallStep) {}

/// `<plugins folder>/<id>/<version>/`.
fn version_folder(plugins_folder: &Path, id: &str, version: &str) -> PathBuf {
    plugins_folder.join(id).join(version)
}

/// Removes `folder` and what it holds; a failure only leaves files behind.
fn remove_folder(folder: &Path) {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            log::warn!("{} could not be removed: {error}", folder.display());
        },
        _ => {},
    }
}

/// The SHA-256 of the `.wasm` among `hashes`.
fn recorded_wasm_hash<'a>(
    hashes: &'a FileHashes,
    manifest: &Manifest,
) -> Option<&'a str> {
    hashes.get(manifest.plugin().wasm()).map(String::as_str)
}

#[cfg(test)]
mod tests;
