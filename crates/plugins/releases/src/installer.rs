//! The installed plugins: install one from the catalog of the registry or
//! from a folder, turn a part on or off, remove one (spec
//! 2026-11-19-agent-plugins, "Install and update flow"; issue 10 of spec
//! 2026-11-27-plugins-on-trust). Updates and reloads are in
//! `installer/updates.rs`.

pub(crate) mod updates;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use otty_plugin_manifest::PartRef;
use otty_plugin_types::{
    CatalogListing, DiskWork, InstallError, InstallPlan, InstallStep,
    InstalledPlugin, PluginRecords, Source, VersionMark,
};

use crate::catalog::Catalog;
use crate::choose::pick_version;
use crate::compiler::PluginCompiler;
use crate::download::of_catalog;
use crate::http::HttpClient;
use crate::package::{self, files_to_install, hashes_of, sha256_hex};

/// The installed plugins, the catalog of the registry, and everything that
/// changes them. Each change is kept in the plugin records before it
/// returns.
pub struct Installer {
    /// `~/.local/share/otty/plugins/`: one folder per plugin and version.
    plugins_folder: PathBuf,
    records: Arc<dyn PluginRecords>,
    http: Box<dyn HttpClient>,
    compiler: Box<dyn PluginCompiler>,
    plugins: Vec<InstalledPlugin>,
    catalog: Catalog,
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

    /// The plugins of the catalog for the Add plugin dialog, and whether
    /// the catalog is fresh, could not be refreshed, or is missing.
    pub fn catalog(&self) -> CatalogListing {
        self.catalog.listing()
    }

    /// What the catalog says of the installed version of `plugin`: yanked
    /// or blocked, or nothing. A blocked version is not loaded: the app
    /// leaves it out of the plugins it loads.
    pub fn mark_of(&self, plugin: &InstalledPlugin) -> Option<VersionMark> {
        self.catalog.mark_of(plugin)
    }

    /// The installed plugins as `records` keep them, with their files in
    /// `plugins_folder`, such as `~/.local/share/otty/plugins/`, and the
    /// last catalog of the registry `records` keep, so a blocked version
    /// is known before the catalog is read again. The icons of the tiles
    /// of the catalog are kept in `icons_folder`, a folder of OTTY's
    /// cache such as `~/.cache/otty/catalog-icons/`.
    pub fn open(
        plugins_folder: PathBuf,
        icons_folder: PathBuf,
        records: Arc<dyn PluginRecords>,
        http: Box<dyn HttpClient>,
        compiler: Box<dyn PluginCompiler>,
    ) -> Result<Self, InstallError> {
        let plugins = records.load()?;
        let last_update_check = records.last_update_check()?;
        let catalog = Catalog::kept(records.as_ref(), icons_folder);

        Ok(Self {
            plugins_folder,
            records,
            http,
            compiler,
            plugins,
            catalog,
            last_update_check,
            report: Box::new(no_report),
        })
    }

    /// Reads the catalog of the registry again when an hour has passed
    /// since it was last read or tried, at `now`, and keeps it in the
    /// records: Plugins mode opening and the daily check. With no network the catalog read before stays, and
    /// [`Installer::catalog`] says it could not be refreshed.
    pub fn refresh_catalog(&mut self, now: SystemTime) {
        self.catalog.refresh(
            self.http.as_ref(),
            self.records.as_ref(),
            seconds_of(now),
        );
    }

    /// Reads the catalog of the registry at once, however recently it was
    /// read, at `now`, and keeps it in the records: Add plugin and Check
    /// for updates, which the user asks for. With no network the catalog
    /// read before stays, as with [`Installer::refresh_catalog`].
    pub fn read_catalog_now(&mut self, now: SystemTime) {
        self.catalog.read_now(
            self.http.as_ref(),
            self.records.as_ref(),
            seconds_of(now),
        );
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
    /// let plan = installer.with_steps(
    ///     |step: InstallStep| println!("{step:?}"),
    ///     |installer| installer.find_in_catalog("anthropic"),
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

    /// The newest version of the plugin `id` of the catalog this OTTY can
    /// install, downloaded and checked, ready for the install dialog: not
    /// a pre-release, not yanked or blocked, and with contracts this OTTY
    /// knows. Each file must have the SHA-256 the catalog lists.
    pub fn find_in_catalog(
        &self,
        id: &str,
    ) -> Result<InstallPlan, InstallError> {
        let Some(registry) = self.catalog.registry() else {
            return Err(InstallError::NoCatalog);
        };
        let Some(plugin) = registry.plugins().get(id) else {
            return Err(InstallError::NotInCatalog(id.to_string()));
        };
        let source = Source::Registry {
            repository: plugin.repository().to_string(),
        };
        self.check_id_is_free(id, &source)?;

        let picked = pick_version(plugin, None);
        let Some(version) = picked.version else {
            return Err(picked.no_version_error());
        };

        of_catalog(
            self.http.as_ref(),
            &self.report,
            registry,
            id,
            plugin,
            version,
        )
    }

    /// The plugin in the local folder `folder` ("Add plugin from
    /// folder…"), checked and ready for the install dialog.
    pub fn find_local(
        &self,
        folder: &Path,
    ) -> Result<InstallPlan, InstallError> {
        let package = package::of_folder(folder, &self.report)?;

        self.check_id_is_free(package.id(), package.source())?;
        Ok(package)
    }

    /// Installs the plugin of `plan`: checks its files, compiles it and
    /// records it with every part on. A part whose id or host another
    /// plugin serves too is on as well: both read (issue 29).
    pub fn install(&mut self, plan: &InstallPlan) -> Result<(), InstallError> {
        self.check_id_is_free(plan.id(), plan.source())?;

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

    /// Refuses the plugin `id` from `source` when a plugin with that id is
    /// installed already.
    fn check_id_is_free(
        &self,
        id: &str,
        source: &Source,
    ) -> Result<(), InstallError> {
        let Some(installed) = self.plugin(id) else {
            return Ok(());
        };

        if installed.source() == source {
            return Err(InstallError::AlreadyInstalled(id.to_string()));
        }
        Err(InstallError::IdTaken {
            id: id.to_string(),
            origin: installed.source().origin(),
        })
    }

    /// Installs `package` as a new plugin, every part on.
    fn install_package(
        &mut self,
        package: &InstallPlan,
    ) -> Result<(), InstallError> {
        let files = files_to_install(package)?;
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
            return Err(InstallError::Compile(error.to_string()));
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

/// `time` in seconds since 1970.
fn seconds_of(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default()
}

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

#[cfg(test)]
mod tests {
    use otty_plugin_host::PluginEngine;
    use otty_plugin_manifest::{ContractVersion, PartRef};
    use otty_plugin_types::{
        CatalogFreshness, DiskWork, InstalledPart, Source, Trust,
    };

    use super::*;
    use crate::compiler::MockPluginCompiler;
    use crate::package::sha256_hex;
    use crate::testing::{
        FakeRegistry, FakeVersion, MockRecords, TempDir, accepting_compiler,
        agent, agent_beta_error, agent_only_wasm, at, example_files,
        fork_version, icons_folder_in, install_from_catalog,
        needs_agent_v2_error, no_provider_contract_error, open_installer,
        part_is_on, plugins_folder_in, provider, test_installer, write_folder,
    };

    const REPO: &str = "someone/otty-plugin-example";
    const FORK: &str = "other/otty-plugin-example-fork";
    const OFFICIAL: &str = "otty-shell/otty-plugin-example";
    /// What an own login folder holds in the tests.
    const OWN_LOGIN_TEXT: &str = r#"{"tokens":"made-up"}"#;

    /// A file of OTTY's own login `6f0c1e2a` of the plugin `plugin` installed
    /// under `folder`.
    fn own_login_file(folder: &Path, plugin: &str) -> PathBuf {
        folder
            .join("data/plugins")
            .join(plugin)
            .join("accounts/6f0c1e2a/auth.json")
    }

    fn write_own_login(file: &Path) {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).expect("the own login folder");
        }
        std::fs::write(file, OWN_LOGIN_TEXT).expect("the own login");
    }

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: a plugin of the
    /// catalog installs by its id into its version folder, from the
    /// registry, with the hashes of its files recorded for its release tag.
    #[test]
    fn a_plugin_of_the_catalog_installs_by_id_and_is_recorded() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);

        let plan = installer.find_in_catalog("example").expect("a plan");
        installer.install(&plan).expect("installed");

        let plugin = installer.plugin("example").expect("installed");
        assert_eq!(plan.trust(), Trust::Community);
        assert_eq!(plugin.tag(), "example-v0.1.0");
        assert_eq!(
            *plugin.source(),
            Source::Registry {
                repository: format!("https://github.com/{REPO}"),
            }
        );
        assert!(plugin.parts().iter().all(InstalledPart::is_on));
        let files = installer.folder_of(plugin);
        assert_eq!(files, folder.path().join("data/plugins/example/0.1.0"));
        let wasm = std::fs::read(files.join("example.wasm")).expect("the wasm");
        assert_eq!(plugin.wasm_sha256(), Some(sha256_hex(&wasm).as_str()));
        assert_eq!(plugin.hashes()["example-v0.1.0"].len(), 4);
        let reopened = test_installer(&folder, &registry);
        assert_eq!(reopened.plugins(), installer.plugins());
        assert_eq!(folder.kept().plugins(), installer.plugins());
    }

    #[test]
    fn official_follows_the_catalog() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            OFFICIAL,
            vec![FakeVersion::example("0.1.0")],
        );
        let installer = test_installer(&folder, &registry);

        let plan = installer.find_in_catalog("example").expect("a plan");

        assert_eq!(plan.trust(), Trust::Official);
        assert_eq!(installer.catalog().entries()[0].trust(), Trust::Official);
    }

    #[test]
    fn a_plugin_that_is_not_in_the_catalog_is_refused() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let installer = test_installer(&folder, &registry);

        let error = installer.find_in_catalog("nothing").expect_err("refused");

        assert_eq!(error, InstallError::NotInCatalog("nothing".to_string()));
    }

    /// With no network and no catalog kept, nothing installs from the
    /// catalog, and a local folder still does.
    #[test]
    fn with_no_catalog_only_a_folder_installs() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.go_offline();
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &registry);

        let from_catalog = installer.find_in_catalog("example");
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");

        assert_eq!(from_catalog, Err(InstallError::NoCatalog));
        assert_eq!(installer.catalog().freshness(), CatalogFreshness::Missing);
        assert!(installer.plugin("example").is_some());
    }

    #[test]
    fn a_plugin_whose_versions_all_need_a_newer_otty_names_the_contract() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.2.0").needs_agent_v2()],
        );
        let installer = test_installer(&folder, &registry);

        let error = installer.find_in_catalog("example").expect_err("refused");

        assert_eq!(error, needs_agent_v2_error());
    }

    /// The review of PR #147: a plugin whose only release is built for a
    /// beta of v1 is unsupported, never "Needs a newer OTTY".
    #[test]
    fn a_plugin_built_only_for_an_earlier_contract_is_unsupported() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.2.0")
                    .lists_agent_at(ContractVersion::beta(1, 1)),
            ],
        );
        let installer = test_installer(&folder, &registry);

        let error = installer.find_in_catalog("example").expect_err("refused");

        assert_eq!(error, agent_beta_error());
    }

    /// A newer release built for a beta of v1 is skipped, and the lower
    /// release built for v1 is the one to install.
    #[test]
    fn a_mixed_catalog_installs_the_release_built_for_v1() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.2.0"),
                FakeVersion::example("0.3.0")
                    .lists_agent_at(ContractVersion::beta(1, 1)),
            ],
        );
        let installer = test_installer(&folder, &registry);

        let plan = installer.find_in_catalog("example").expect("a version");

        assert_eq!(plan.manifest().plugin().version().to_string(), "0.2.0");
    }

    #[test]
    fn a_plugin_whose_versions_are_all_yanked_or_blocked_is_refused() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0").blocked("harm"),
                FakeVersion::example("0.2.0").yanked("a bug"),
            ],
        );
        let installer = test_installer(&folder, &registry);

        let error = installer.find_in_catalog("example").expect_err("refused");

        assert_eq!(error, InstallError::NoVersion);
    }

    #[test]
    fn a_plugin_id_taken_by_a_folder_is_refused_naming_it() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &registry);
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");

        let taken = installer.find_in_catalog("example").expect_err("refused");
        let again = installer.find_local(local.path()).expect_err("refused");

        let local = std::fs::canonicalize(local.path()).expect("the folder");
        assert_eq!(
            taken,
            InstallError::IdTaken {
                id: "example".to_string(),
                origin: local.display().to_string(),
            }
        );
        assert_eq!(
            again,
            InstallError::AlreadyInstalled("example".to_string())
        );
    }

    /// Issue 29: a plugin whose parts serve the ids and hosts another plugin
    /// serves installs with every part on, and the other plugin's parts stay
    /// on: both read, and nothing is asked.
    #[test]
    fn a_plugin_that_serves_what_another_serves_installs_with_every_part_on() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        registry.publish("example-fork", FORK, vec![fork_version("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");

        install_from_catalog(&mut installer, "example-fork");

        for plugin in ["example", "example-fork"] {
            assert!(part_is_on(&installer, plugin, &agent()), "{plugin}");
            assert!(part_is_on(&installer, plugin, &provider()), "{plugin}");
        }
    }

    /// Turning a part on or off changes only that part.
    #[test]
    fn turning_a_part_on_leaves_the_parts_of_other_plugins_as_they_are() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        registry.publish("example-fork", FORK, vec![fork_version("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        install_from_catalog(&mut installer, "example-fork");

        installer
            .set_part_on("example-fork", &provider(), false)
            .expect("off");
        installer
            .set_part_on("example-fork", &provider(), true)
            .expect("on");

        assert!(part_is_on(&installer, "example-fork", &provider()));
        assert!(part_is_on(&installer, "example", &provider()));
    }

    #[test]
    fn a_part_turned_off_stays_off_after_reopening() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");

        installer
            .set_part_on("example", &agent(), false)
            .expect("off");
        let missing =
            installer.set_part_on("example", &PartRef::agent("nope"), false);

        let reopened = test_installer(&folder, &registry);
        assert!(!part_is_on(&reopened, "example", &agent()));
        assert!(matches!(missing, Err(InstallError::NoSuchPart { .. })));
    }

    #[test]
    fn remove_deletes_the_folder_and_the_compiled_copy() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let wasm_hash = sha256_hex(&example_files("0.1.0")["example.wasm"]);
        let mut compiler = MockPluginCompiler::new();
        compiler.expect_compile().returning(|_, _| Ok(()));
        compiler
            .expect_remove_compiled()
            .withf(move |hash| hash == wasm_hash)
            .times(1)
            .returning(|_| Ok(()));
        let mut installer =
            open_installer(&folder, &registry, Box::new(compiler));
        install_from_catalog(&mut installer, "example");

        installer.remove("example").expect("removed");

        assert!(installer.plugins().is_empty());
        assert!(!folder.path().join("data/plugins/example").exists());
        assert!(test_installer(&folder, &registry).plugins().is_empty());
    }

    /// Issue 13 of spec 2026-11-23-accounts-apart-from-profiles: OTTY's own
    /// logins of a plugin live in `<plugin>/accounts/`, so removing the plugin
    /// removes them with it.
    #[test]
    fn remove_deletes_the_own_logins_of_the_plugin_too() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        let own_login = own_login_file(folder.path(), "example");
        write_own_login(&own_login);

        installer.remove("example").expect("removed");

        assert!(!own_login.exists());
        assert!(!folder.path().join("data/plugins/example/accounts").exists());
    }

    /// A part the user turned off stays off when another plugin is removed.
    #[test]
    fn removing_a_plugin_leaves_a_part_turned_off_by_hand_off() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        registry.publish("example-fork", FORK, vec![fork_version("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        install_from_catalog(&mut installer, "example-fork");
        installer
            .set_part_on("example", &provider(), false)
            .expect("off");

        installer.remove("example-fork").expect("removed");

        assert!(!part_is_on(&installer, "example", &provider()));
        assert!(part_is_on(&installer, "example", &agent()));
    }

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: an installed yanked
    /// version shows the reason, and whether a newer version can replace
    /// it; with nothing newer only Remove is offered.
    #[test]
    fn an_installed_yanked_version_is_marked_with_whether_it_can_update() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0").yanked("counts wrong")],
        );
        installer.refresh_catalog(at(2));
        let alone = installer.mark_of(&installer.plugins()[0]);
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0").yanked("counts wrong"),
                FakeVersion::example("0.2.0"),
            ],
        );
        installer.refresh_catalog(at(4));
        let with_newer = installer.mark_of(&installer.plugins()[0]);

        let yanked = |can_update| VersionMark::Yanked {
            reason: "counts wrong".to_string(),
            can_update,
        };
        assert_eq!(alone, Some(yanked(false)));
        assert_eq!(with_newer, Some(yanked(true)));
    }

    /// Issue 10: an installed blocked version is marked from the moment
    /// OTTY reads that catalog, and at the next start too, with no
    /// network: the kept catalog says so.
    #[test]
    fn an_installed_blocked_version_stays_marked_at_a_start_with_no_network() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        let before = installer.mark_of(&installer.plugins()[0]);
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0").blocked("steals keys")],
        );

        installer.refresh_catalog(at(2));
        let read = installer.mark_of(&installer.plugins()[0]);
        registry.go_offline();
        let mut restarted = test_installer(&folder, &registry);
        restarted.refresh_catalog(at(10));
        let offline = restarted.mark_of(&restarted.plugins()[0]);

        let blocked = VersionMark::Blocked {
            reason: "steals keys".to_string(),
        };
        assert_eq!(before, None);
        assert_eq!(read, Some(blocked.clone()));
        assert_eq!(offline, Some(blocked));
        assert_eq!(
            restarted.catalog().freshness(),
            CatalogFreshness::NotRefreshed
        );
    }

    /// A local plugin has no mark, even under the id of a blocked one.
    #[test]
    fn a_local_plugin_is_not_marked() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0").blocked("harm")],
        );
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &registry);
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");

        assert_eq!(installer.mark_of(&installer.plugins()[0]), None);
    }

    /// Records that can not be read open no installer: the app refuses every
    /// change instead of writing over what is kept.
    #[test]
    fn records_that_can_not_be_read_open_no_installer() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        let unreadable = InstallError::Disk {
            doing: DiskWork::ReadInstalledPlugins,
            reason: String::from("database is locked"),
        };
        let mut records = MockRecords::new();
        let answer = unreadable.clone();
        records.expect_load().returning(move || Err(answer.clone()));
        records.expect_last_update_check().returning(|| Ok(None));
        records.expect_kept_catalog().returning(|| Ok(None));
        records.expect_save().never();

        let opened = Installer::open(
            plugins_folder_in(folder.path()),
            icons_folder_in(folder.path()),
            Arc::new(records),
            Box::new(registry.client()),
            Box::new(accepting_compiler()),
        );

        assert_eq!(opened.err(), Some(unreadable));
    }

    /// A change whose records can not be saved answers why.
    #[test]
    fn a_change_that_can_not_be_saved_answers_why() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let full = InstallError::Disk {
            doing: DiskWork::SaveInstalledPlugins,
            reason: String::from("disk full"),
        };
        let mut records = MockRecords::new();
        records.expect_load().returning(|| Ok(Vec::new()));
        records.expect_last_update_check().returning(|| Ok(None));
        records.expect_kept_catalog().returning(|| Ok(None));
        records.expect_keep_catalog().returning(|_| Ok(()));
        let answer = full.clone();
        records
            .expect_save()
            .returning(move |_| Err(answer.clone()));
        let mut installer = Installer::open(
            plugins_folder_in(folder.path()),
            icons_folder_in(folder.path()),
            Arc::new(records),
            Box::new(registry.client()),
            Box::new(accepting_compiler()),
        )
        .expect("an installer");
        installer.refresh_catalog(at(0));
        let plan = installer.find_in_catalog("example").expect("a plan");

        let installed = installer.install(&plan);

        assert_eq!(installed, Err(full));
    }

    #[test]
    fn the_real_engine_compiles_the_template_and_a_wasm_that_does_not_serve_a_part_is_refused()
     {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        let cache = folder.path().join("cache");
        let engine = PluginEngine::new(cache.clone()).expect("an engine");
        let mut installer =
            open_installer(&folder, &registry, Box::new(engine));
        let good = TempDir::new();
        write_folder(good.path(), &example_files("0.1.0"));
        let bad = TempDir::new();
        let mut files = example_files("0.1.0");
        files.insert("example.wasm".to_string(), agent_only_wasm());
        write_folder(bad.path(), &files);

        let refused = installer
            .find_local(bad.path())
            .and_then(|plan| installer.install(&plan));
        let plan = installer.find_local(good.path()).expect("a plan");
        installer.install(&plan).expect("installed");
        let compiled = std::fs::read_dir(&cache).expect("the cache").count();
        installer.remove("example").expect("removed");

        assert_eq!(refused, Err(no_provider_contract_error()));
        assert_eq!(compiled, 1);
        assert_eq!(std::fs::read_dir(&cache).expect("the cache").count(), 0);
    }
}
