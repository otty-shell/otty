//! The installed plugins: install one from a release or a folder, turn a
//! part on or off, remove one (spec 2026-11-19-agent-plugins, "Install
//! and update flow"). Updates and reloads are in `installer/updates.rs`.

pub(crate) mod updates;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use otty_plugin_manifest::PartRef;
use otty_plugin_types::{
    DiskWork, InstallError, InstallPlan, InstallStep, InstalledPlugin,
    PluginRecords, RepositoryUrl,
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
    use std::time::{Duration, SystemTime};

    use otty_plugin_host::PluginEngine;
    use otty_plugin_manifest::{PartRef, PluginVersion};
    use otty_plugin_types::{
        DiskWork, FileHashes, InstallStep, InstalledPart,
        OFFICIAL_ORGANIZATION, Source, Trust, UpdateOutcome, UpdateReport,
    };

    use super::*;
    use crate::compiler::{CompilerError, MockPluginCompiler};
    use crate::package::{MANIFEST_FILE, sha256_hex};
    use crate::testing::{
        FakeGithub, FakeRelease, MockRecords, TempDir, accepting_compiler,
        agent_only_wasm, download_steps, example_files, needs_agent_0_2,
        no_provider_contract_error, plugins_folder_in, rebuilt_wasm, recorded,
        step_recorder, test_installer, write_folder,
    };

    const REPO: &str = "someone/otty-plugin-example";
    const FORK: &str = "other/otty-plugin-example-fork";
    /// What an own login folder holds in the tests.
    const OWN_LOGIN_TEXT: &str = r#"{"tokens":"made-up"}"#;

    fn url(repo: &str) -> String {
        format!("https://github.com/{repo}")
    }

    fn agent() -> PartRef {
        PartRef::agent("example-agent")
    }

    fn provider() -> PartRef {
        PartRef::provider("example-cloud")
    }

    /// Installs the newest release of `repo`.
    fn install_from(installer: &mut Installer, repo: &str) {
        let plan = installer.find_release(&url(repo), false).expect("a plan");

        installer.install(&plan).expect("installed");
    }

    /// The template as another plugin, `example-fork`, with the same parts.
    fn fork_release(tag: &str, version: &str) -> FakeRelease {
        FakeRelease::example(tag, version)
            .with_manifest_edit("id = \"example\"", "id = \"example-fork\"")
    }

    /// The template with its agent part only, whose `.wasm` exports the agent
    /// contract only.
    fn agent_only(release: FakeRelease) -> FakeRelease {
        let text =
            String::from_utf8(example_files("0.1.0")[MANIFEST_FILE].clone())
                .expect("text");
        let provider_half = text
            .split_once("[[agents.provider]]")
            .expect("a provider")
            .1;

        release
            .with_manifest_edit(provider_half, "")
            .with_manifest_edit("[[agents.provider]]", "")
            .with_file("example.wasm", &agent_only_wasm())
    }

    fn part_is_on(installer: &Installer, plugin: &str, part: &PartRef) -> bool {
        installer
            .plugin(plugin)
            .and_then(|plugin| plugin.part(part))
            .expect("the part")
            .is_on()
    }

    fn version_of(installer: &Installer, plugin: &str) -> String {
        installer
            .plugin(plugin)
            .expect("installed")
            .version()
            .to_string()
    }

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

    #[test]
    fn a_release_installs_into_its_version_folder_and_is_recorded() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);

        let plan = installer.find_release(&url(REPO), false).expect("a plan");
        installer.install(&plan).expect("installed");

        let plugin = installer.plugin("example").expect("installed");
        assert_eq!(plan.trust(), Trust::Community);
        assert_eq!(plugin.tag(), "v0.1.0");
        assert_eq!(*plugin.source(), Source::Release { url: url(REPO) });
        assert!(plugin.parts().iter().all(InstalledPart::is_on));
        let files = installer.folder_of(plugin);
        assert_eq!(files, folder.path().join("data/plugins/example/0.1.0"));
        let wasm = std::fs::read(files.join("example.wasm")).expect("the wasm");
        assert_eq!(plugin.wasm_sha256(), Some(sha256_hex(&wasm).as_str()));
        assert_eq!(plugin.hashes()["v0.1.0"].len(), 4);
        let reopened = test_installer(&folder, &github);
        assert_eq!(reopened.plugins(), installer.plugins());
        assert_eq!(folder.kept().plugins(), installer.plugins());
    }

    #[test]
    fn official_follows_the_one_constant() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let official = format!("{OFFICIAL_ORGANIZATION}/otty-plugin-example");
        github
            .publish(&official, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let installer = test_installer(&folder, &github);

        let plan = installer
            .find_release(&url(&official), false)
            .expect("a plan");

        assert_eq!(plan.trust(), Trust::Official);
    }

    #[test]
    fn a_repository_with_no_semver_release_is_refused() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("latest", "0.1.0")]);
        let installer = test_installer(&folder, &github);

        let error = installer
            .find_release(&url(REPO), false)
            .expect_err("refused");

        assert_eq!(
            error.to_string(),
            "This repository has no release OTTY can install"
        );
    }

    #[test]
    fn a_repository_whose_releases_all_need_a_newer_otty_names_the_contract() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(
            REPO,
            vec![needs_agent_0_2(FakeRelease::example("v0.2.0", "0.2.0"))],
        );
        let installer = test_installer(&folder, &github);

        let error = installer
            .find_release(&url(REPO), false)
            .expect_err("refused");

        assert_eq!(
            error.to_string(),
            "Needs a newer OTTY (agents.agent contract 0.2)"
        );
    }

    #[test]
    fn a_plugin_id_taken_by_another_repository_is_refused_naming_it() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        github.publish(FORK, vec![FakeRelease::example("v0.3.0", "0.3.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);

        let taken = installer
            .find_release(&url(FORK), false)
            .expect_err("refused");
        let again = installer
            .find_release(&url(REPO), false)
            .expect_err("refused");

        assert_eq!(
            taken.to_string(),
            format!(
                "A plugin `example` is already installed from {}",
                url(REPO)
            )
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
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        github.publish(FORK, vec![fork_release("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);

        install_from(&mut installer, FORK);

        for plugin in ["example", "example-fork"] {
            assert!(part_is_on(&installer, plugin, &agent()), "{plugin}");
            assert!(part_is_on(&installer, plugin, &provider()), "{plugin}");
        }
    }

    /// Turning a part on or off changes only that part.
    #[test]
    fn turning_a_part_on_leaves_the_parts_of_other_plugins_as_they_are() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        github.publish(FORK, vec![fork_release("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        install_from(&mut installer, FORK);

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
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);

        installer
            .set_part_on("example", &agent(), false)
            .expect("off");
        let missing =
            installer.set_part_on("example", &PartRef::agent("nope"), false);

        let reopened = test_installer(&folder, &github);
        assert!(!part_is_on(&reopened, "example", &agent()));
        assert!(matches!(missing, Err(InstallError::NoSuchPart { .. })));
    }

    #[test]
    fn remove_deletes_the_folder_and_the_compiled_copy() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let wasm_hash = sha256_hex(&example_files("0.1.0")["example.wasm"]);
        let mut compiler = MockPluginCompiler::new();
        compiler.expect_compile().returning(|_, _| Ok(()));
        compiler
            .expect_remove_compiled()
            .withf(move |hash| hash == wasm_hash)
            .times(1)
            .returning(|_| Ok(()));
        let mut installer = Installer::open(
            plugins_folder_in(folder.path()),
            folder.records(),
            Box::new(github.client()),
            Box::new(compiler),
        )
        .expect("an installer");
        let plan = installer.find_release(&url(REPO), false).expect("a plan");
        installer.install(&plan).expect("installed");

        installer.remove("example").expect("removed");

        assert!(installer.plugins().is_empty());
        assert!(!folder.path().join("data/plugins/example").exists());
        assert!(test_installer(&folder, &github).plugins().is_empty());
    }

    /// Issue 13 of spec 2026-11-23-accounts-apart-from-profiles: OTTY's own
    /// logins of a plugin live in `<plugin>/accounts/`, so removing the plugin
    /// removes them with it.
    #[test]
    fn remove_deletes_the_own_logins_of_the_plugin_too() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        let own_login = own_login_file(folder.path(), "example");
        write_own_login(&own_login);

        installer.remove("example").expect("removed");

        assert!(!own_login.exists());
        assert!(!folder.path().join("data/plugins/example/accounts").exists());
    }

    /// Issue 13: an update replaces only `<plugin>/<version>/`, so the own
    /// logins in `<plugin>/accounts/` stay as they are, and `accounts` is
    /// never taken for the old version folder.
    #[test]
    fn an_update_keeps_the_own_logins_of_the_plugin() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        let own_login = own_login_file(folder.path(), "example");
        write_own_login(&own_login);
        github.publish(
            REPO,
            vec![
                FakeRelease::example("v0.1.0", "0.1.0"),
                FakeRelease::example("v0.2.0", "0.2.0")
                    .with_file("example.wasm", &rebuilt_wasm()),
            ],
        );

        let report = installer.check_update("example");

        assert!(
            matches!(report.outcome(), Ok(UpdateOutcome::Updated { .. })),
            "{report:?}"
        );
        assert!(!folder.path().join("data/plugins/example/0.1.0").exists());
        assert_eq!(
            std::fs::read_to_string(&own_login).expect("the own login stays"),
            OWN_LOGIN_TEXT
        );
    }

    /// Issue 13: Reload of a local plugin replaces its version folder and
    /// keeps its own logins.
    #[test]
    fn a_reload_keeps_the_own_logins_of_the_plugin() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &github);
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");
        let own_login = own_login_file(folder.path(), "example");
        write_own_login(&own_login);
        std::fs::write(local.path().join("example.wasm"), rebuilt_wasm())
            .expect("rebuild");

        let reload = installer.reload_local("example");

        assert!(matches!(reload, Ok(UpdateOutcome::Updated { .. })));
        assert_eq!(
            std::fs::read_to_string(&own_login).expect("the own login stays"),
            OWN_LOGIN_TEXT
        );
    }

    /// A part the user turned off stays off when another plugin is removed.
    #[test]
    fn removing_a_plugin_leaves_a_part_turned_off_by_hand_off() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        github.publish(FORK, vec![fork_release("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        install_from(&mut installer, FORK);
        installer
            .set_part_on("example", &provider(), false)
            .expect("off");

        installer.remove("example-fork").expect("removed");

        assert!(!part_is_on(&installer, "example", &provider()));
        assert!(part_is_on(&installer, "example", &agent()));
    }

    /// Issue 29: an update that adds a part whose id another plugin serves
    /// turns it on, and the other plugin's part stays on.
    #[test]
    fn an_update_that_adds_a_part_another_plugin_serves_turns_it_on() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(
            REPO,
            vec![agent_only(FakeRelease::example("v0.1.0", "0.1.0"))],
        );
        github.publish(FORK, vec![fork_release("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        install_from(&mut installer, FORK);
        github.publish(
            REPO,
            vec![
                agent_only(FakeRelease::example("v0.1.0", "0.1.0")),
                FakeRelease::example("v0.2.0", "0.2.0"),
            ],
        );
        let report = installer.check_update("example");

        assert!(
            matches!(report.outcome(), Ok(UpdateOutcome::Updated { .. })),
            "{report:?}"
        );
        assert_eq!(version_of(&installer, "example"), "0.2.0");
        assert!(part_is_on(&installer, "example", &provider()));
        assert!(part_is_on(&installer, "example-fork", &provider()));
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: a plugin has full
    /// access, so an update installs on its own, with no question, and the
    /// hashes recorded with it are the new version's.
    #[test]
    fn an_update_installs_on_its_own() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let old_hash = sha256_hex(&example_files("0.1.0")["example.wasm"]);
        let mut compiler = MockPluginCompiler::new();
        compiler.expect_compile().returning(|_, _| Ok(()));
        compiler
            .expect_remove_compiled()
            .withf(move |hash| hash == old_hash)
            .times(1)
            .returning(|_| Ok(()));
        let mut installer = Installer::open(
            plugins_folder_in(folder.path()),
            folder.records(),
            Box::new(github.client()),
            Box::new(compiler),
        )
        .expect("an installer");
        install_from(&mut installer, REPO);
        installer
            .set_part_on("example", &agent(), false)
            .expect("off");
        github.publish(
            REPO,
            vec![
                FakeRelease::example("v0.1.0", "0.1.0"),
                FakeRelease::example("v0.2.0", "0.2.0")
                    .with_file("example.wasm", &rebuilt_wasm()),
            ],
        );

        let report = installer.check_update("example");

        assert_eq!(
            *report.outcome(),
            Ok(UpdateOutcome::Updated {
                from: PluginVersion::parse("0.1.0").expect("version"),
                to: PluginVersion::parse("0.2.0").expect("version"),
            })
        );
        assert_eq!(version_of(&installer, "example"), "0.2.0");
        assert!(!part_is_on(&installer, "example", &agent()));
        assert!(part_is_on(&installer, "example", &provider()));
        assert!(!folder.path().join("data/plugins/example/0.1.0").exists());
        assert!(
            folder
                .path()
                .join("data/plugins/example/0.2.0/example.wasm")
                .exists()
        );
        let hashes = installer.plugin("example").expect("installed").hashes();
        assert_eq!(hashes.keys().collect::<Vec<_>>(), ["v0.1.0", "v0.2.0"]);
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: an update with a new
    /// part installs without asking, and the new part is on.
    #[test]
    fn an_update_with_a_new_part_installs_without_asking() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(
            REPO,
            vec![agent_only(FakeRelease::example("v0.1.0", "0.1.0"))],
        );
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        github.publish(
            REPO,
            vec![
                agent_only(FakeRelease::example("v0.1.0", "0.1.0")),
                FakeRelease::example("v0.2.0", "0.2.0"),
            ],
        );

        let report = installer.check_update("example");

        assert!(
            matches!(report.outcome(), Ok(UpdateOutcome::Updated { .. })),
            "{report:?}"
        );
        assert_eq!(version_of(&installer, "example"), "0.2.0");
        assert!(part_is_on(&installer, "example", &provider()));
    }

    #[test]
    fn a_newer_release_that_needs_a_newer_otty_is_reported_and_skipped() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        github.publish(
            REPO,
            vec![
                FakeRelease::example("v0.1.0", "0.1.0"),
                needs_agent_0_2(FakeRelease::example("v0.6.0", "0.6.0")),
            ],
        );

        let report = installer.check_update("example");

        assert_eq!(*report.outcome(), Ok(UpdateOutcome::UpToDate));
        assert_eq!(
            report.too_new().map(|skipped| skipped.tag()),
            Some("v0.6.0")
        );
        assert_eq!(version_of(&installer, "example"), "0.1.0");
    }

    #[test]
    fn a_changed_manifest_of_an_installed_tag_is_refused() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        github.publish(
            REPO,
            vec![FakeRelease::example("v0.1.0", "0.1.0").with_manifest_edit(
                "name = \"Example\"",
                "name = \"Changed\"",
            )],
        );

        let report = installer.check_update("example");

        let Err(error) = report.outcome() else {
            panic!("refused: {report:?}");
        };
        assert_eq!(
            error.to_string(),
            "The release v0.1.0 of Example changed after it was installed. OTTY keeps the installed copy."
        );
    }

    #[test]
    fn a_changed_asset_of_a_recorded_tag_is_refused() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        // OTTY recorded v0.2.0 with another `.wasm` before.
        installer.plugins[0].record_hashes(
            "v0.2.0",
            FileHashes::from([(
                "example.wasm".to_string(),
                sha256_hex(b"the first build"),
            )]),
        );
        github.publish(
            REPO,
            vec![
                FakeRelease::example("v0.1.0", "0.1.0"),
                FakeRelease::example("v0.2.0", "0.2.0")
                    .with_file("example.wasm", &rebuilt_wasm()),
            ],
        );

        let report = installer.check_update("example");

        assert_eq!(
            *report.outcome(),
            Err(InstallError::ReleaseChanged {
                tag: "v0.2.0".to_string(),
                name: "Example".to_string(),
            })
        );
        assert_eq!(version_of(&installer, "example"), "0.1.0");
    }

    #[test]
    fn the_daily_check_runs_once_a_day_and_leaves_local_plugins_out() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(FORK, vec![fork_release("v0.1.0", "0.1.0")]);
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, FORK);
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);

        let due_first = installer.is_update_check_due(now);
        let reports = installer.check_updates(now);

        assert!(due_first);
        assert_eq!(
            reports
                .iter()
                .map(UpdateReport::plugin_id)
                .collect::<Vec<_>>(),
            ["example-fork"]
        );
        assert!(
            !installer.is_update_check_due(now + Duration::from_secs(3600))
        );
        assert!(
            installer.is_update_check_due(now + Duration::from_secs(25 * 3600))
        );
    }

    /// The time of the daily check is kept with the records, so the next
    /// start does not check again within the day.
    #[test]
    fn the_time_of_the_update_check_is_kept_for_the_next_start() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let mut installer = test_installer(&folder, &github);

        let _reports = installer.check_updates(now);
        let reopened = test_installer(&folder, &github);

        assert!(!reopened.is_update_check_due(now + Duration::from_secs(3600)));
        assert!(
            reopened.is_update_check_due(now + Duration::from_secs(25 * 3600))
        );
    }

    /// Records that can not be read open no installer: the app refuses every
    /// change instead of writing over what is kept.
    #[test]
    fn records_that_can_not_be_read_open_no_installer() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let unreadable = InstallError::Disk {
            doing: DiskWork::ReadInstalledPlugins,
            reason: String::from("database is locked"),
        };
        let mut records = MockRecords::new();
        let answer = unreadable.clone();
        records.expect_load().returning(move || Err(answer.clone()));
        records.expect_last_update_check().returning(|| Ok(None));
        records.expect_save().never();

        let opened = Installer::open(
            plugins_folder_in(folder.path()),
            std::sync::Arc::new(records),
            Box::new(github.client()),
            Box::new(accepting_compiler()),
        );

        assert_eq!(opened.err(), Some(unreadable));
    }

    /// A change whose records can not be saved answers why.
    #[test]
    fn a_change_that_can_not_be_saved_answers_why() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let full = InstallError::Disk {
            doing: DiskWork::SaveInstalledPlugins,
            reason: String::from("disk full"),
        };
        let mut records = MockRecords::new();
        records.expect_load().returning(|| Ok(Vec::new()));
        records.expect_last_update_check().returning(|| Ok(None));
        let answer = full.clone();
        records
            .expect_save()
            .returning(move |_| Err(answer.clone()));
        let mut installer = Installer::open(
            plugins_folder_in(folder.path()),
            std::sync::Arc::new(records),
            Box::new(github.client()),
            Box::new(accepting_compiler()),
        )
        .expect("an installer");
        let plan = installer.find_release(&url(REPO), false).expect("a plan");

        let installed = installer.install(&plan);

        assert_eq!(installed, Err(full));
    }

    #[test]
    fn a_local_plugin_installs_from_a_folder_and_reload_picks_up_a_rebuilt_wasm()
     {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &github);

        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");
        std::fs::write(local.path().join("example.wasm"), rebuilt_wasm())
            .expect("rebuild");
        let reload = installer.reload_local("example");

        assert_eq!(plan.trust(), Trust::Local);
        assert!(matches!(reload, Ok(UpdateOutcome::Updated { .. })));
        let plugin = installer.plugin("example").expect("installed");
        assert_eq!(plugin.trust(), Trust::Local);
        assert_eq!(
            plugin.wasm_sha256(),
            Some(sha256_hex(&rebuilt_wasm()).as_str())
        );
        let installed =
            std::fs::read(installer.folder_of(plugin).join("example.wasm"))
                .expect("wasm");
        assert_eq!(installed, rebuilt_wasm());
        assert!(!folder.path().join("data/plugins/example/.staging").exists());
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: Reload of a local plugin
    /// takes its new copy without asking.
    #[test]
    fn reload_of_a_local_plugin_takes_the_new_copy() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &github);
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");
        let manifest =
            template_with("name = \"Example\"", "name = \"Changed\"");
        std::fs::write(local.path().join(MANIFEST_FILE), manifest)
            .expect("edit");

        let reload = installer.reload_local("example");
        let not_local = installer.reload_local("nothing");

        assert!(
            matches!(reload, Ok(UpdateOutcome::Updated { .. })),
            "{reload:?}"
        );
        assert_eq!(
            installer.plugin("example").expect("installed").name(),
            "Changed"
        );
        assert_eq!(
            not_local,
            Err(InstallError::NotInstalled("nothing".to_string()))
        );
    }

    /// Issue 17 of spec 2026-11-23-accounts-apart-from-profiles: Reinstall of
    /// a plugin from a repository whose installed manifest can not be read
    /// puts the newest release in its place, even the installed version, and
    /// keeps a part turned off by hand off.
    #[test]
    fn reinstall_puts_the_newest_release_in_place_of_a_broken_copy() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        installer
            .set_part_on("example", &agent(), false)
            .expect("off");
        let manifest = folder
            .path()
            .join("data/plugins/example/0.1.0")
            .join(MANIFEST_FILE);
        std::fs::write(&manifest, "[api]\nlanguage = \"0.1\"\n")
            .expect("broken");

        let same = installer.reinstall("example");
        let repaired = std::fs::read(&manifest).expect("the manifest");
        github.publish(
            REPO,
            vec![
                FakeRelease::example("v0.1.0", "0.1.0"),
                FakeRelease::example("v0.2.0", "0.2.0"),
            ],
        );
        let newer = installer.reinstall("example");

        assert_eq!(
            same,
            Ok(UpdateOutcome::Updated {
                from: PluginVersion::parse("0.1.0").expect("version"),
                to: PluginVersion::parse("0.1.0").expect("version"),
            })
        );
        assert_eq!(repaired, example_files("0.1.0")[MANIFEST_FILE]);
        assert!(matches!(newer, Ok(UpdateOutcome::Updated { .. })));
        assert_eq!(version_of(&installer, "example"), "0.2.0");
        assert!(!part_is_on(&installer, "example", &agent()));
        assert!(part_is_on(&installer, "example", &provider()));
    }

    /// Reinstall of a local plugin reads its folder again, as Reload does; a
    /// plugin that is not installed is refused.
    #[test]
    fn reinstall_of_a_local_plugin_reads_its_folder_again() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &github);
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");
        write_folder(local.path(), &example_files("0.1.1"));

        let reinstalled = installer.reinstall("example");
        let missing = installer.reinstall("nothing");

        assert!(matches!(reinstalled, Ok(UpdateOutcome::Updated { .. })));
        assert_eq!(version_of(&installer, "example"), "0.1.1");
        assert_eq!(
            missing,
            Err(InstallError::NotInstalled("nothing".to_string()))
        );
    }

    #[test]
    fn a_local_plugin_is_never_updated_on_its_own() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &github);
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");
        write_folder(local.path(), &example_files("0.2.0"));

        let reports = installer.check_updates(SystemTime::now());
        let on_demand = installer.check_update("example");

        assert!(reports.is_empty());
        assert_eq!(*on_demand.outcome(), Ok(UpdateOutcome::UpToDate));
        assert_eq!(version_of(&installer, "example"), "0.1.0");
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: finding and
    /// installing a release reports each step in order, each download with
    /// the bytes received and the total; the manifest and the `.wasm` come
    /// while the release is found, the icons while it installs.
    #[test]
    fn a_release_reports_its_steps_in_order_with_the_bytes_of_each_download() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        let (report, steps) = step_recorder();

        installer.with_steps(report, |installer| {
            install_from(installer, REPO);
        });

        let files = example_files("0.1.0");
        let mut expected = vec![InstallStep::ListingReleases];
        expected.extend(download_steps(MANIFEST_FILE, &files[MANIFEST_FILE]));
        expected.extend(download_steps("example.wasm", &files["example.wasm"]));
        expected.push(InstallStep::Checking);
        for icon in ["example-agent.svg", "example-cloud.svg"] {
            expected.extend(download_steps(icon, &files[icon]));
        }
        expected.extend([InstallStep::Compiling, InstallStep::PuttingInPlace]);
        assert_eq!(recorded(&steps), expected);
    }

    /// Issue 27: finding and installing a plugin from a folder reports
    /// reading the folder, the check, the compile and putting it in place;
    /// after the work, the steps go nowhere.
    #[test]
    fn a_folder_reports_its_steps_in_order() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &github);
        let (report, steps) = step_recorder();

        installer.with_steps(report, |installer| {
            let plan = installer.find_local(local.path()).expect("a plan");
            installer.install(&plan).expect("installed");
        });
        let reload = installer.reload_local("example");

        assert!(reload.is_ok());
        assert_eq!(
            recorded(&steps),
            [
                InstallStep::ReadingFolder,
                InstallStep::Checking,
                InstallStep::Compiling,
                InstallStep::PuttingInPlace,
            ]
        );
    }

    /// Issue 27: Reinstall of a plugin from a repository reports the steps of
    /// a release, and a compile that fails ends them at the compile.
    #[test]
    fn a_reinstall_reports_its_steps_and_a_failed_compile_ends_them() {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        github.publish(REPO, vec![FakeRelease::example("v0.1.0", "0.1.0")]);
        let mut installer = test_installer(&folder, &github);
        install_from(&mut installer, REPO);
        let mut refusing = MockPluginCompiler::new();
        refusing
            .expect_compile()
            .returning(|_, _| Err(CompilerError::new("it does not run")));
        refusing.expect_remove_compiled().returning(|_| Ok(()));
        let mut broken = Installer::open(
            plugins_folder_in(folder.path()),
            folder.records(),
            Box::new(github.client()),
            Box::new(refusing),
        )
        .expect("an installer");
        let (report, steps) = step_recorder();

        let reinstalled = broken
            .with_steps(report, |installer| installer.reinstall("example"));

        let steps = recorded(&steps);
        assert_eq!(
            reinstalled,
            Err(InstallError::Compile(String::from("it does not run")))
        );
        assert_eq!(steps.first(), Some(&InstallStep::ListingReleases));
        assert!(steps.contains(&InstallStep::Checking));
        assert_eq!(steps.last(), Some(&InstallStep::Compiling));
    }

    #[test]
    fn the_real_engine_compiles_the_template_and_a_wasm_that_does_not_serve_a_part_is_refused()
     {
        let folder = TempDir::new();
        let github = FakeGithub::new();
        let cache = folder.path().join("cache");
        let engine = PluginEngine::new(cache.clone()).expect("an engine");
        let mut installer = Installer::open(
            plugins_folder_in(folder.path()),
            folder.records(),
            Box::new(github.client()),
            Box::new(engine),
        )
        .expect("an installer");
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

    fn template_with(from: &str, to: &str) -> String {
        let text =
            String::from_utf8(example_files("0.1.0")[MANIFEST_FILE].clone())
                .expect("text");
        assert!(text.contains(from), "the manifest holds {from:?}");

        text.replacen(from, to, 1)
    }
}
