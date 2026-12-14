//! New versions of installed plugins: the daily and on-demand update
//! check in the catalog of the registry, the Reinstall of a broken plugin
//! and the Reload of a local plugin (spec 2026-11-19-agent-plugins,
//! "Updates", "Local plugins"; issue 10 of spec
//! 2026-11-27-plugins-on-trust).

use std::time::{Duration, SystemTime};

use otty_plugin_types::{
    InstallError, InstallPlan, InstalledPlugin, SkippedVersion, Source,
    UpdateOutcome, UpdateReport,
};

use crate::choose::pick_version;
use crate::download::of_catalog;
use crate::installer::{Installer, remove_folder, seconds_of, version_folder};
use crate::package::{self, files_to_install, hashes_of};

/// How often the update check runs on its own.
pub const UPDATE_CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

impl Installer {
    /// Whether a day has passed since the last update check of
    /// [`Installer::check_updates`].
    pub fn is_update_check_due(&self, now: SystemTime) -> bool {
        let Some(last) = self.last_update_check else {
            return true;
        };

        seconds_of(now).saturating_sub(last) >= UPDATE_CHECK_EVERY.as_secs()
    }

    /// The daily update check: the catalog is read again, at most once an
    /// hour, and every plugin installed from the registry is checked with
    /// [`Installer::check_update`]. Local plugins are left out, and so is
    /// everything when no catalog was ever read.
    pub fn check_updates(&mut self, now: SystemTime) -> Vec<UpdateReport> {
        let seconds = seconds_of(now);
        self.last_update_check = Some(seconds);
        if let Err(error) = self.records.save_last_update_check(seconds) {
            log::warn!("the time of the update check was not kept: {error}");
        }

        self.refresh_catalog(now);
        if self.catalog.registry().is_none() {
            log::warn!("no plugin catalog was read: no update is looked for");
            return Vec::new();
        }

        let ids: Vec<String> = self
            .plugins
            .iter()
            .filter(|plugin| matches!(plugin.source(), Source::Registry { .. }))
            .map(|plugin| plugin.id().to_string())
            .collect();

        ids.iter().map(|id| self.check_update(id)).collect()
    }

    /// Looks for a newer version of the plugin `plugin_id` in the catalog
    /// as it was last read ("Check for updates"); nothing is downloaded to
    /// find out. The newest version this OTTY can run installs on its own,
    /// with no question (ADR 0002): a plugin has full access, so an update
    /// can do anything an install can, and the registry review is what
    /// checks it. A plugin no longer in the catalog keeps working and gets
    /// no update.
    pub fn check_update(&mut self, plugin_id: &str) -> UpdateReport {
        let (package, too_new) = match self.find_update(plugin_id) {
            Ok(found) => found,
            Err(error) => {
                return UpdateReport::new(plugin_id, Err(error), None);
            },
        };

        let outcome = match package {
            None => Ok(UpdateOutcome::UpToDate),
            Some(package) => self.update_to(plugin_id, &package),
        };

        UpdateReport::new(plugin_id, outcome, too_new)
    }

    /// Reload of a local plugin: copies and checks its folder again and
    /// switches to the new copy.
    pub fn reload_local(
        &mut self,
        plugin_id: &str,
    ) -> Result<UpdateOutcome, InstallError> {
        let Some(installed) = self.plugin(plugin_id) else {
            return Err(InstallError::NotInstalled(plugin_id.to_string()));
        };
        let Source::Local { folder } = installed.source() else {
            return Err(InstallError::NotLocal(plugin_id.to_string()));
        };

        let package = package::of_folder(folder, &self.report)?;

        self.update_to(plugin_id, &package)
    }

    /// Reinstall of a broken plugin, whose installed manifest can not be
    /// read or which failed to load: the newest version of the catalog
    /// this OTTY can run replaces the installed copy, even when it is the
    /// same version, but never an older one. A local plugin reads its
    /// folder again, as Reload does. Parts keep their on or off state.
    pub fn reinstall(
        &mut self,
        plugin_id: &str,
    ) -> Result<UpdateOutcome, InstallError> {
        let Some(installed) = self.plugin(plugin_id) else {
            return Err(InstallError::NotInstalled(plugin_id.to_string()));
        };
        if !matches!(installed.source(), Source::Registry { .. }) {
            return self.reload_local(plugin_id);
        }

        let package = self.newest_in_catalog(installed)?;

        self.update_to(plugin_id, &package)
    }

    /// The newest version of the catalog of `installed` this OTTY can run,
    /// downloaded, when it is not older than the installed one.
    fn newest_in_catalog(
        &self,
        installed: &InstalledPlugin,
    ) -> Result<InstallPlan, InstallError> {
        let id = installed.id();
        let Some(registry) = self.catalog.registry() else {
            return Err(InstallError::NoCatalog);
        };
        let Some(plugin) = registry.plugins().get(id) else {
            return Err(InstallError::NotInCatalog(id.to_string()));
        };

        let picked = pick_version(plugin, None);
        let Some(version) = picked.version.filter(|version| {
            version.version() >= installed.version().semver()
        }) else {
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

    /// The newest version of the plugin `plugin_id` in the catalog newer
    /// than the installed one, downloaded, and the newest version skipped
    /// for needing a newer OTTY.
    fn find_update(
        &self,
        plugin_id: &str,
    ) -> Result<(Option<InstallPlan>, Option<SkippedVersion>), InstallError>
    {
        let Some(installed) = self.plugin(plugin_id) else {
            return Err(InstallError::NotInstalled(plugin_id.to_string()));
        };
        if !matches!(installed.source(), Source::Registry { .. }) {
            return Ok((None, None));
        }
        let Some(registry) = self.catalog.registry() else {
            return Err(InstallError::NoCatalog);
        };
        let Some(plugin) = registry.plugins().get(plugin_id) else {
            return Ok((None, None));
        };

        let picked = pick_version(plugin, Some(installed.version()));
        let Some(version) = picked.version else {
            return Ok((None, picked.too_new));
        };

        let package = of_catalog(
            self.http.as_ref(),
            &self.report,
            registry,
            plugin_id,
            plugin,
            version,
        )?;
        Ok((Some(package), picked.too_new))
    }

    /// Installs `package` in place of the installed version of the plugin
    /// `plugin_id`, which it must be a version of.
    fn update_to(
        &mut self,
        plugin_id: &str,
        package: &InstallPlan,
    ) -> Result<UpdateOutcome, InstallError> {
        let Some(installed) = self.plugin(plugin_id) else {
            return Err(InstallError::NotInstalled(plugin_id.to_string()));
        };
        if package.id() != installed.id() {
            return Err(InstallError::OtherPlugin {
                expected: installed.id().to_string(),
                found: package.id().to_string(),
            });
        }
        let from = installed.version().clone();

        self.switch_to(package)?;

        Ok(UpdateOutcome::Updated {
            from,
            to: package.manifest().plugin().version().clone(),
        })
    }

    /// Installs `package` next to the installed version of its plugin,
    /// switches the record to it, then removes the old folder and compiled
    /// copy. Parts keep their on or off state; a new part is on.
    fn switch_to(&mut self, package: &InstallPlan) -> Result<(), InstallError> {
        let id = package.id();
        let Some(old) = self.plugin(id).cloned() else {
            return Err(InstallError::NotInstalled(id.to_string()));
        };
        let manifest = package.manifest();

        let files = files_to_install(package)?;
        let hashes = hashes_of(&files);
        self.put_in_place(package, &files)?;

        if let Some(record) = self.plugin_mut(id) {
            record.switch_to(manifest, package.tag(), hashes);
        }
        self.save()?;

        if old.version() != manifest.plugin().version() {
            remove_folder(&version_folder(
                &self.plugins_folder,
                id,
                &old.version().to_string(),
            ));
        }
        let new_hash = self.plugin(id).and_then(InstalledPlugin::wasm_sha256);
        if let Some(old_hash) = old.wasm_sha256()
            && Some(old_hash) != new_hash
        {
            self.forget_compiled(old_hash);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use otty_plugin_manifest::{ContractVersion, PluginVersion};
    use otty_plugin_types::{InstallStep, Trust};

    use super::*;
    use crate::compiler::{CompilerError, MockPluginCompiler};
    use crate::package::{MANIFEST_FILE, sha256_hex};
    use crate::testing::{
        FakeRegistry, FakeVersion, TempDir, agent, agent_beta_error,
        agent_only, at, example_files, fork_version, install_from_catalog,
        open_installer, part_is_on, provider, rebuilt_wasm, recorded,
        step_recorder, template_manifest, test_installer, version_of,
        write_folder,
    };

    const REPO: &str = "someone/otty-plugin-example";
    const FORK: &str = "other/otty-plugin-example-fork";
    /// What an own login folder holds in the tests.
    const OWN_LOGIN_TEXT: &str = r#"{"tokens":"made-up"}"#;

    fn version(text: &str) -> PluginVersion {
        PluginVersion::parse(text).expect("a version")
    }

    /// Writes an own login of the plugin `plugin` under `folder`, and
    /// gives its file.
    fn own_login(folder: &Path, plugin: &str) -> std::path::PathBuf {
        let file = folder
            .join("data/plugins")
            .join(plugin)
            .join("accounts/6f0c1e2a/auth.json");
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).expect("the own login folder");
        }
        std::fs::write(&file, OWN_LOGIN_TEXT).expect("the own login");

        file
    }

    /// An installer in `folder` with the example plugin installed from a
    /// local folder in `local`.
    fn with_local_example(folder: &TempDir, local: &TempDir) -> Installer {
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(folder, &FakeRegistry::new());
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");

        installer
    }

    fn template_with(from: &str, to: &str) -> String {
        let text = template_manifest("0.1.0");
        assert!(text.contains(from), "the manifest holds {from:?}");

        text.replacen(from, to, 1)
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: a plugin has full
    /// access, so an update installs on its own, with no question, and the
    /// hashes recorded with it are the new version's.
    #[test]
    fn an_update_installs_on_its_own() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let old_hash = sha256_hex(&example_files("0.1.0")["example.wasm"]);
        let mut compiler = MockPluginCompiler::new();
        compiler.expect_compile().returning(|_, _| Ok(()));
        compiler
            .expect_remove_compiled()
            .withf(move |hash| hash == old_hash)
            .times(1)
            .returning(|_| Ok(()));
        let mut installer =
            open_installer(&folder, &registry, Box::new(compiler));
        install_from_catalog(&mut installer, "example");
        installer
            .set_part_on("example", &agent(), false)
            .expect("off");
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0"),
                FakeVersion::example("0.2.0")
                    .with_file("example.wasm", &rebuilt_wasm()),
            ],
        );
        installer.refresh_catalog(at(2));

        let report = installer.check_update("example");

        assert_eq!(
            *report.outcome(),
            Ok(UpdateOutcome::Updated {
                from: version("0.1.0"),
                to: version("0.2.0"),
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
        assert_eq!(
            hashes.keys().collect::<Vec<_>>(),
            ["example-v0.1.0", "example-v0.2.0"]
        );
    }

    /// Issue 13 of spec 2026-11-23-accounts-apart-from-profiles: an update
    /// replaces only `<plugin>/<version>/`, so the own logins in
    /// `<plugin>/accounts/` stay as they are.
    #[test]
    fn an_update_keeps_the_own_logins_of_the_plugin() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        let own_login = own_login(folder.path(), "example");
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0"), FakeVersion::example("0.2.0")],
        );
        installer.refresh_catalog(at(2));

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

    /// Issue 29: an update that adds a part whose id another plugin serves
    /// turns it on, and the other plugin's part stays on. Issue 02 of spec
    /// 2026-11-27-plugins-on-trust: it installs without asking.
    #[test]
    fn an_update_with_a_new_part_turns_it_on_without_asking() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![agent_only(FakeVersion::example("0.1.0"))],
        );
        registry.publish("example-fork", FORK, vec![fork_version("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        install_from_catalog(&mut installer, "example-fork");
        registry.publish(
            "example",
            REPO,
            vec![
                agent_only(FakeVersion::example("0.1.0")),
                FakeVersion::example("0.2.0"),
            ],
        );
        installer.refresh_catalog(at(2));

        let report = installer.check_update("example");

        assert!(
            matches!(report.outcome(), Ok(UpdateOutcome::Updated { .. })),
            "{report:?}"
        );
        assert_eq!(version_of(&installer, "example"), "0.2.0");
        assert!(part_is_on(&installer, "example", &provider()));
        assert!(part_is_on(&installer, "example-fork", &provider()));
    }

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: the catalog names the
    /// contracts of a newer version, so one that needs a newer OTTY is
    /// told with nothing downloaded.
    #[test]
    fn a_newer_version_that_needs_a_newer_otty_is_reported_and_skipped() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0"),
                FakeVersion::example("0.6.0").needs_agent_v2(),
            ],
        );
        installer.refresh_catalog(at(2));
        // Nothing of 0.6.0 can be downloaded: the check needs none of it.
        registry.go_offline();

        let report = installer.check_update("example");

        assert_eq!(*report.outcome(), Ok(UpdateOutcome::UpToDate));
        assert_eq!(
            report.too_new().map(|skipped| skipped.version()),
            Some("0.6.0")
        );
        assert_eq!(version_of(&installer, "example"), "0.1.0");
    }

    /// The review of PR #147: a newer version built for a beta of v1 is
    /// no update, and the check names no version that needs a newer OTTY.
    #[test]
    fn a_newer_version_of_an_earlier_contract_is_not_too_new() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0"),
                FakeVersion::example("0.6.0")
                    .lists_agent_at(ContractVersion::beta(1, 1)),
            ],
        );
        installer.refresh_catalog(at(2));

        let report = installer.check_update("example");

        assert_eq!(*report.outcome(), Ok(UpdateOutcome::UpToDate));
        assert_eq!(report.too_new(), None);
        assert_eq!(version_of(&installer, "example"), "0.1.0");
    }

    /// A reinstall when the catalog offers only a release built for a
    /// beta of v1 is unsupported, never "Needs a newer OTTY".
    #[test]
    fn a_reinstall_with_only_an_earlier_contract_release_is_unsupported() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0").blocked("harm"),
                FakeVersion::example("0.2.0")
                    .lists_agent_at(ContractVersion::beta(1, 1)),
            ],
        );
        installer.refresh_catalog(at(2));

        let reinstalled = installer.reinstall("example");

        assert_eq!(reinstalled, Err(agent_beta_error()));
    }

    /// A newer version whose file is not the one the catalog lists is
    /// refused, and the installed version stays.
    #[test]
    fn an_update_whose_file_does_not_match_the_catalog_is_refused() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0"),
                FakeVersion::example("0.2.0")
                    .serving("example.wasm", &rebuilt_wasm()),
            ],
        );
        installer.refresh_catalog(at(2));

        let report = installer.check_update("example");

        assert_eq!(
            *report.outcome(),
            Err(InstallError::HashMismatch {
                name: "example.wasm".to_string(),
            })
        );
        assert_eq!(version_of(&installer, "example"), "0.1.0");
    }

    /// Issue 10: a plugin whose id left the catalog keeps working and gets
    /// no updates.
    #[test]
    fn a_plugin_that_left_the_catalog_keeps_working_with_no_updates() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        registry.unlist("example");

        let reports = installer.check_updates(at(2));

        assert_eq!(reports.len(), 1);
        assert_eq!(*reports[0].outcome(), Ok(UpdateOutcome::UpToDate));
        assert_eq!(installer.mark_of(&installer.plugins()[0]), None);
        assert_eq!(version_of(&installer, "example"), "0.1.0");
        assert_eq!(installer.plugins()[0].trust(), Trust::Community);
    }

    /// The daily check reads the catalog again, so a version published
    /// since installs; local plugins are left out.
    #[test]
    fn the_daily_check_reads_the_catalog_again_and_leaves_local_plugins_out() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example-fork", FORK, vec![fork_version("0.1.0")]);
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example-fork");
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");
        registry.publish(
            "example-fork",
            FORK,
            vec![fork_version("0.1.0"), fork_version("0.2.0")],
        );

        let due_first = installer.is_update_check_due(at(2));
        let reports = installer.check_updates(at(2));

        assert!(due_first);
        assert_eq!(
            reports
                .iter()
                .map(UpdateReport::plugin_id)
                .collect::<Vec<_>>(),
            ["example-fork"]
        );
        assert_eq!(version_of(&installer, "example-fork"), "0.2.0");
        assert_eq!(version_of(&installer, "example"), "0.1.0");
        assert!(!installer.is_update_check_due(at(3)));
        assert!(installer.is_update_check_due(at(27)));
    }

    /// The time of the daily check is kept with the records, so the next
    /// start does not check again within the day.
    #[test]
    fn the_time_of_the_update_check_is_kept_for_the_next_start() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        let mut installer = test_installer(&folder, &registry);

        let _reports = installer.check_updates(at(0));
        let reopened = test_installer(&folder, &registry);

        assert!(!reopened.is_update_check_due(at(1)));
        assert!(reopened.is_update_check_due(at(25)));
    }

    #[test]
    fn a_local_plugin_installs_from_a_folder_and_reload_picks_up_a_rebuilt_wasm()
     {
        let folder = TempDir::new();
        let local = TempDir::new();
        let mut installer = with_local_example(&folder, &local);
        std::fs::write(local.path().join("example.wasm"), rebuilt_wasm())
            .expect("rebuild");

        let reload = installer.reload_local("example");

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
    /// takes its new copy without asking, and keeps its own logins (issue
    /// 13 of spec 2026-11-23-accounts-apart-from-profiles).
    #[test]
    fn reload_of_a_local_plugin_takes_the_new_copy() {
        let folder = TempDir::new();
        let local = TempDir::new();
        let mut installer = with_local_example(&folder, &local);
        let own_login = own_login(folder.path(), "example");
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
        assert_eq!(
            std::fs::read_to_string(&own_login).expect("the own login stays"),
            OWN_LOGIN_TEXT
        );
    }

    /// Issue 17 of spec 2026-11-23-accounts-apart-from-profiles: Reinstall of
    /// a plugin of the registry whose installed manifest can not be read
    /// puts the newest version in its place, even the installed version,
    /// and keeps a part turned off by hand off.
    #[test]
    fn reinstall_puts_the_newest_version_in_place_of_a_broken_copy() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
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
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0"), FakeVersion::example("0.2.0")],
        );
        installer.refresh_catalog(at(2));
        let newer = installer.reinstall("example");

        assert_eq!(
            same,
            Ok(UpdateOutcome::Updated {
                from: version("0.1.0"),
                to: version("0.1.0"),
            })
        );
        assert_eq!(repaired, example_files("0.1.0")[MANIFEST_FILE]);
        assert!(matches!(newer, Ok(UpdateOutcome::Updated { .. })));
        assert_eq!(version_of(&installer, "example"), "0.2.0");
        assert!(!part_is_on(&installer, "example", &agent()));
        assert!(part_is_on(&installer, "example", &provider()));
    }

    /// Reinstall never puts an older version in place: with the installed
    /// version yanked and only an older one left, it says there is none.
    #[test]
    fn reinstall_never_goes_back_to_an_older_version() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0"), FakeVersion::example("0.2.0")],
        );
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.1.0"),
                FakeVersion::example("0.2.0").yanked("a bug"),
            ],
        );
        installer.refresh_catalog(at(2));

        let reinstalled = installer.reinstall("example");

        assert_eq!(reinstalled, Err(InstallError::NoVersion));
        assert_eq!(version_of(&installer, "example"), "0.2.0");
    }

    /// Reinstall of a local plugin reads its folder again, as Reload does; a
    /// plugin that is not installed is refused.
    #[test]
    fn reinstall_of_a_local_plugin_reads_its_folder_again() {
        let folder = TempDir::new();
        let local = TempDir::new();
        let mut installer = with_local_example(&folder, &local);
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
        let local = TempDir::new();
        let mut installer = with_local_example(&folder, &local);
        write_folder(local.path(), &example_files("0.2.0"));

        let reports = installer.check_updates(at(2));
        let on_demand = installer.check_update("example");

        assert!(reports.is_empty());
        assert_eq!(*on_demand.outcome(), Ok(UpdateOutcome::UpToDate));
        assert_eq!(version_of(&installer, "example"), "0.1.0");
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: finding and
    /// installing a plugin from a folder reports reading the folder, the
    /// check, the compile and putting it in place; after the work, the
    /// steps go nowhere.
    #[test]
    fn a_folder_reports_its_steps_in_order() {
        let folder = TempDir::new();
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(&folder, &FakeRegistry::new());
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

    /// Issue 27: Reinstall of a plugin of the registry reports its
    /// downloads and the check, and a compile that fails ends them at the
    /// compile.
    #[test]
    fn a_reinstall_reports_its_steps_and_a_failed_compile_ends_them() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut installer = test_installer(&folder, &registry);
        install_from_catalog(&mut installer, "example");
        let mut refusing = MockPluginCompiler::new();
        refusing
            .expect_compile()
            .returning(|_, _| Err(CompilerError::new("it does not run")));
        refusing.expect_remove_compiled().returning(|_| Ok(()));
        let mut broken = open_installer(&folder, &registry, Box::new(refusing));
        let (report, steps) = step_recorder();

        let reinstalled = broken
            .with_steps(report, |installer| installer.reinstall("example"));

        let steps = recorded(&steps);
        assert_eq!(
            reinstalled,
            Err(InstallError::Compile(String::from("it does not run")))
        );
        assert!(matches!(
            steps.first(),
            Some(InstallStep::Downloading { name, .. }) if name == MANIFEST_FILE
        ));
        assert!(steps.contains(&InstallStep::Checking));
        assert_eq!(steps.last(), Some(&InstallStep::Compiling));
    }
}
