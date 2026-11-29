//! The work Plugins mode asks for, each on a thread of its own: it may
//! reach GitHub, copy and check files and compile a plugin, so it never
//! holds up the window. Each sends the steps the installer reaches as
//! [`PluginsIntent::Progressed`], then answers with the mode's intent
//! (issue 27 of spec 2026-11-23-accounts-apart-from-profiles).

use std::path::PathBuf;
use std::time::SystemTime;

use iced::Task;
use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, StreamExt};
use otty_app_plugins::{ChangeAnswer, ListedPlugin, PluginsIntent};
use otty_plugin_manifest::PartRef;
use otty_plugin_releases::Installer;
use otty_plugin_types::{
    InstallError, InstallPlan, InstallStep, UpdateOutcome, UpdateReport,
};

use crate::installed::{SharedInstaller, listed};

/// How many intents of one work wait for the window before the work waits
/// too.
const WAITING_INTENTS: usize = 16;

/// Where a work sends each step it reaches: to the window, as
/// [`PluginsIntent::Progressed`].
type Report = Box<dyn Fn(InstallStep) + Send>;

/// What a reload or a reinstall gives: what it did, or why not, and the
/// installed plugins after it; no plugins when it stopped before it
/// answered.
type RedoAnswer = (
    Result<UpdateOutcome, InstallError>,
    Option<Vec<ListedPlugin>>,
);

/// What the thread of a work sends: each step it reaches, then its answer.
enum Sent<T> {
    Step(InstallStep),
    Answer(T),
}

/// Finds the newest release of the GitHub repository at `url` this OTTY
/// can run; answers [`PluginsIntent::Found`].
pub fn find_release(
    shared: &SharedInstaller,
    url: String,
) -> Task<PluginsIntent> {
    let shared = shared.clone();

    on_own_thread(
        move |report| {
            shared
                .with(|installer| {
                    installer.with_steps(report, |installer| {
                        installer.find_release(&url, false)
                    })
                })
                .map(Box::new)
        },
        stopped,
        PluginsIntent::Found,
    )
}

/// Finds the plugin in the local folder `folder`; answers
/// [`PluginsIntent::Found`].
pub fn find_local(
    shared: &SharedInstaller,
    folder: PathBuf,
) -> Task<PluginsIntent> {
    let shared = shared.clone();

    on_own_thread(
        move |report| {
            shared
                .with(|installer| {
                    installer.with_steps(report, |installer| {
                        installer.find_local(&folder)
                    })
                })
                .map(Box::new)
        },
        stopped,
        PluginsIntent::Found,
    )
}

/// Installs the plugin of `plan`; answers [`PluginsIntent::Changed`].
pub fn install(
    shared: &SharedInstaller,
    plan: InstallPlan,
) -> Task<PluginsIntent> {
    change(shared, move |installer| installer.install(&plan))
}

/// Turns the part `part` of the plugin `plugin` on or off; answers
/// [`PluginsIntent::Changed`].
pub fn set_part_on(
    shared: &SharedInstaller,
    plugin: String,
    part: PartRef,
    on: bool,
) -> Task<PluginsIntent> {
    change(shared, move |installer| {
        installer.set_part_on(&plugin, &part, on)
    })
}

/// Removes the plugin `plugin`; answers [`PluginsIntent::Changed`].
pub fn remove(shared: &SharedInstaller, plugin: String) -> Task<PluginsIntent> {
    change(shared, move |installer| installer.remove(&plugin))
}

/// Check for updates of the plugin `plugin`; answers
/// [`PluginsIntent::Checked`].
pub fn check_update(
    shared: &SharedInstaller,
    plugin: String,
) -> Task<PluginsIntent> {
    let stopped_plugin = plugin.clone();

    checks(
        shared,
        true,
        move |installer| vec![installer.check_update(&plugin)],
        move || {
            vec![UpdateReport::failed(&stopped_plugin, InstallError::Stopped)]
        },
    )
}

/// The daily update check of every plugin installed from releases, when a
/// day has passed since the last one; answers [`PluginsIntent::Checked`],
/// with no reports when it is not due. A check that stopped says nothing:
/// the user did not ask for it.
pub fn check_updates_if_due(shared: &SharedInstaller) -> Task<PluginsIntent> {
    checks(
        shared,
        false,
        |installer| {
            let now = SystemTime::now();
            if !installer.is_update_check_due(now) {
                return Vec::new();
            }

            installer.check_updates(now)
        },
        Vec::new,
    )
}

/// Reads the folder of the local plugin `plugin` again; answers
/// [`PluginsIntent::Reloaded`].
pub fn reload(shared: &SharedInstaller, plugin: String) -> Task<PluginsIntent> {
    let shared = shared.clone();
    let answer_plugin = plugin.clone();

    on_own_thread(
        move |report| {
            let outcome = shared.with(|installer| {
                installer.with_steps(report, |installer| {
                    installer.reload_local(&plugin)
                })
            });
            (outcome, Some(shared.plugins()))
        },
        stopped_redo,
        move |(outcome, plugins): RedoAnswer| PluginsIntent::Reloaded {
            plugin: answer_plugin,
            outcome,
            plugins,
        },
    )
}

/// Installs the source of the broken plugin `plugin` again: the newest
/// release of its repository, or its folder for a local plugin; answers
/// [`PluginsIntent::Reinstalled`].
pub fn reinstall(
    shared: &SharedInstaller,
    plugin: String,
) -> Task<PluginsIntent> {
    let shared = shared.clone();
    let answer_plugin = plugin.clone();

    on_own_thread(
        move |report| {
            let outcome = shared.with(|installer| {
                installer.with_steps(report, |installer| {
                    installer.reinstall(&plugin)
                })
            });
            (outcome, Some(shared.plugins()))
        },
        stopped_redo,
        move |(outcome, plugins): RedoAnswer| PluginsIntent::Reinstalled {
            plugin: answer_plugin,
            outcome,
            plugins,
        },
    )
}

/// Runs the change `work` and answers with the installed plugins after it.
fn change(
    shared: &SharedInstaller,
    work: impl FnOnce(&mut Installer) -> Result<(), InstallError> + Send + 'static,
) -> Task<PluginsIntent> {
    let shared = shared.clone();

    on_own_thread(
        move |report| -> ChangeAnswer {
            shared.with(|installer| {
                installer.with_steps(report, work)?;
                Ok(listed(installer))
            })
        },
        stopped,
        PluginsIntent::Changed,
    )
}

/// Runs the checks `work` and answers with their reports and the
/// installed plugins after them; `asked` when the user asked for them.
/// Only a check the user asked for sends its steps. Checks that stopped
/// before they answered give the reports of `stopped_reports` and no
/// plugin list, so the mode keeps the one it has.
fn checks(
    shared: &SharedInstaller,
    asked: bool,
    work: impl FnOnce(&mut Installer) -> Vec<UpdateReport> + Send + 'static,
    stopped_reports: impl FnOnce() -> Vec<UpdateReport> + Send + 'static,
) -> Task<PluginsIntent> {
    let shared = shared.clone();

    on_own_thread(
        move |report| {
            let reports = shared
                .with(|installer| {
                    if !asked {
                        return Ok(work(installer));
                    }
                    Ok(installer.with_steps(report, work))
                })
                .unwrap_or_default();
            (reports, Some(shared.plugins()))
        },
        move || (stopped_reports(), None),
        move |(reports, plugins)| PluginsIntent::Checked {
            reports,
            plugins,
            asked,
        },
    )
}

/// What a work that stopped before it answered gives: why, in the user's
/// language when the mode shows it.
fn stopped<T>() -> Result<T, InstallError> {
    Err(InstallError::Stopped)
}

/// What a reload or a reinstall that stopped before it answered gives:
/// why, and no plugin list, so the mode keeps the one it has (issue 02 of
/// spec 2026-11-27-agents-review-followups).
fn stopped_redo() -> RedoAnswer {
    (stopped(), None)
}

/// Runs `work` on a thread of its own and sends each step it reports,
/// then `answer` of what it gave, or of what `stopped` gives when the
/// thread could not start or ended without an answer. Not on the runtime's
/// blocking pool: closing the runtime waits for that pool, and a download
/// may be slow.
fn on_own_thread<T: Send + 'static>(
    work: impl FnOnce(Report) -> T + Send + 'static,
    stopped: impl FnOnce() -> T + Send + 'static,
    answer: impl FnOnce(T) -> PluginsIntent + Send + 'static,
) -> Task<PluginsIntent> {
    let intents =
        iced::stream::channel(WAITING_INTENTS, async move |mut output| {
            let (sender, mut sent) = mpsc::unbounded();
            let steps = sender.clone();
            let report: Report = Box::new(move |step| {
                let _ = steps.unbounded_send(Sent::Step(step));
            });

            let thread = std::thread::Builder::new()
                .name(String::from("otty-plugins-io"))
                .spawn(move || {
                    let _ = sender.unbounded_send(Sent::Answer(work(report)));
                });
            if let Err(error) = thread {
                log::warn!("no thread for the work on the plugins: {error}");
            }

            while let Some(next) = sent.next().await {
                match next {
                    Sent::Step(step) => {
                        let _ =
                            output.send(PluginsIntent::Progressed(step)).await;
                    },
                    Sent::Answer(given) => {
                        let _ = output.send(answer(given)).await;
                        return;
                    },
                }
            }

            log::warn!("the work on the plugins stopped before it answered");
            let _ = output.send(answer(stopped())).await;
        });

    Task::stream(intents)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use iced::futures::StreamExt;
    use iced::futures::executor::block_on;
    use iced_test::runtime::Action;
    use iced_test::runtime::task::into_stream;
    use otty_app_testing::temp_dir::TempDir;
    use otty_plugin_process::fixtures::in_thread_process;
    use otty_plugin_types::InstalledFilesError;

    use super::*;
    use crate::installed::places;

    /// Every intent `task` sends, in order: the steps, then the answer.
    fn sent(task: Task<PluginsIntent>) -> Vec<PluginsIntent> {
        let stream = into_stream(task).expect("a task");
        let actions: Vec<Action<PluginsIntent>> = block_on(stream.collect());

        actions
            .into_iter()
            .filter_map(|action| match action {
                Action::Output(intent) => Some(intent),
                _ => None,
            })
            .collect()
    }

    /// The answer of `task`: the last intent it sends.
    fn run(task: Task<PluginsIntent>) -> PluginsIntent {
        sent(task).pop().expect("an answer")
    }

    /// The steps among `intents`.
    fn steps_of(intents: &[PluginsIntent]) -> Vec<InstallStep> {
        intents
            .iter()
            .filter_map(|intent| match intent {
                PluginsIntent::Progressed(step) => Some(step.clone()),
                _ => None,
            })
            .collect()
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: finding
    /// and installing a plugin from a folder send their steps, in order,
    /// before the answer.
    #[test]
    fn a_folder_install_sends_its_steps_before_the_answer() {
        let folder = TempDir::new("plugins-io-steps");
        let shared = shared_in(&folder);

        let found = sent(find_local(&shared, template_folder()));
        let Some(PluginsIntent::Found(Ok(plan))) = found.last().cloned() else {
            panic!("the template is found: {found:?}");
        };
        let installed = sent(install(&shared, *plan));

        assert_eq!(
            steps_of(&found),
            [InstallStep::ReadingFolder, InstallStep::Checking]
        );
        assert_eq!(
            steps_of(&installed),
            [InstallStep::Compiling, InstallStep::PuttingInPlace]
        );
        assert!(matches!(
            installed.last(),
            Some(PluginsIntent::Changed(Ok(_)))
        ));
    }

    /// Issue 27: the daily update check shows no steps; nothing the user
    /// asked for runs.
    #[test]
    fn the_daily_check_sends_no_steps() {
        let folder = TempDir::new("plugins-io-daily-steps");
        let shared = shared_in(&folder);

        let checked = sent(check_updates_if_due(&shared));

        assert_eq!(checked.len(), 1);
    }

    /// The built example test plugin of `otty-plugin-host`, a copy of the
    /// plugin template, as an installed plugin folder holds it.
    fn template_folder() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../plugins/host/tests/fixtures/example")
    }

    fn shared_in(folder: &TempDir) -> SharedInstaller {
        let process = in_thread_process(&folder.path().join("cache"));

        SharedInstaller::open(
            places(&folder.path().join("config"), &folder.path().join("data")),
            process,
        )
    }

    /// Issue 09: Add plugin from folder finds the template plugin, the
    /// install keeps it marked "Local", turning a part off leaves the
    /// other on, and Remove takes it away.
    #[test]
    fn a_local_plugin_installs_turns_a_part_off_and_is_removed() {
        let folder = TempDir::new("plugins-io-local");
        let shared = shared_in(&folder);

        let PluginsIntent::Found(Ok(plan)) =
            run(find_local(&shared, template_folder()))
        else {
            panic!("the template is found");
        };
        let installed = run(install(&shared, *plan));
        let off = run(set_part_on(
            &shared,
            String::from("example"),
            PartRef::agent("example-agent"),
            false,
        ));
        let removed = run(remove(&shared, String::from("example")));

        let PluginsIntent::Changed(Ok(plugins)) = installed else {
            panic!("installed: {installed:?}");
        };
        assert_eq!(plugins.len(), 1);
        assert_eq!(
            plugins[0].installed.trust(),
            otty_plugin_types::Trust::Local
        );
        assert!(plugins[0].manifest.is_ok());
        assert!(plugins[0].icon().is_some());
        let PluginsIntent::Changed(Ok(plugins)) = off else {
            panic!("off: {off:?}");
        };
        let parts = plugins[0].installed.parts();
        assert!(!parts[0].is_on());
        assert!(parts[1].is_on());
        assert!(
            matches!(removed, PluginsIntent::Changed(Ok(plugins)) if plugins.is_empty())
        );
    }

    /// Issue 28: OTTY carries no plugin, so a first start has none; a
    /// plugin the user installs is there on the next start, read back
    /// from `plugins.json`.
    #[test]
    fn a_first_start_has_no_plugin_and_an_installed_one_stays() {
        let folder = TempDir::new("plugins-io-next-start");
        let first_start = shared_in(&folder);
        let before = first_start.plugins();

        let PluginsIntent::Found(Ok(plan)) =
            run(find_local(&first_start, template_folder()))
        else {
            panic!("the template is found");
        };
        let installed = run(install(&first_start, *plan));
        drop(first_start);
        let next_start = shared_in(&folder).plugins();

        assert!(before.is_empty());
        assert!(matches!(installed, PluginsIntent::Changed(Ok(_))));
        let ids: Vec<&str> = next_start
            .iter()
            .map(|plugin| plugin.installed.id())
            .collect();
        assert_eq!(ids, ["example"]);
        assert!(
            next_start[0]
                .installed
                .parts()
                .iter()
                .all(|part| part.is_on())
        );
    }

    /// Installs the template from its built folder and adds `[api]` to
    /// the manifest of the installed copy outside OTTY, so its files are
    /// no longer the ones OTTY installed (issue 23 of spec
    /// 2026-11-25-agents-review).
    fn broken_template(shared: &SharedInstaller) -> PathBuf {
        let PluginsIntent::Found(Ok(plan)) =
            run(find_local(shared, template_folder()))
        else {
            panic!("the template is found");
        };
        let installed = run(install(shared, *plan));
        assert!(matches!(installed, PluginsIntent::Changed(Ok(_))));
        let folder = shared.plugins()[0].folder.clone();
        let manifest = folder.join(otty_plugin_releases::MANIFEST_FILE);
        let text = std::fs::read_to_string(&manifest).expect("the manifest");
        std::fs::write(
            &manifest,
            format!("{text}\n[api]\nlanguage = \"0.1\"\n"),
        )
        .expect("the broken manifest");

        folder
    }

    /// Issue 23 of spec 2026-11-25-agents-review: an installed manifest
    /// changed outside OTTY is listed as changed, with no manifest and no
    /// icon: the mode shows none of what it says.
    #[test]
    fn an_installed_manifest_changed_outside_otty_is_listed_as_changed() {
        let folder = TempDir::new("plugins-io-broken-manifest");
        let shared = shared_in(&folder);
        let _ = broken_template(&shared);

        let plugins = shared.plugins();

        assert_eq!(
            plugins[0].manifest,
            Err(InstalledFilesError::Changed {
                file: String::from(otty_plugin_releases::MANIFEST_FILE),
            })
        );
        assert_eq!(plugins[0].icon(), None);
    }

    /// Issue 17 of spec 2026-11-23-accounts-apart-from-profiles and issue
    /// 23: Reload of a local plugin whose installed files changed installs
    /// the folder's current version in their place.
    #[test]
    fn reload_of_a_broken_local_plugin_installs_the_folder_again() {
        let folder = TempDir::new("plugins-io-broken-reload");
        let shared = shared_in(&folder);
        let _ = broken_template(&shared);

        let reloaded = run(reload(&shared, String::from("example")));

        let PluginsIntent::Reloaded {
            outcome, plugins, ..
        } = reloaded
        else {
            panic!("reloaded: {reloaded:?}");
        };
        assert!(matches!(outcome, Ok(UpdateOutcome::Updated { .. })));
        let plugins = plugins.expect("the plugins after the reload");
        assert!(plugins[0].manifest.is_ok());
        assert!(plugins[0].icon().is_some());
    }

    /// Issue 17: Reinstall answers with what it did and the plugins after
    /// it; a plugin that is not installed says why.
    #[test]
    fn reinstall_of_a_broken_local_plugin_reads_its_folder_again() {
        let folder = TempDir::new("plugins-io-broken-reinstall");
        let shared = shared_in(&folder);
        let _ = broken_template(&shared);

        let reinstalled = run(reinstall(&shared, String::from("example")));
        let missing = run(reinstall(&shared, String::from("nothing")));

        assert!(matches!(
            reinstalled,
            PluginsIntent::Reinstalled {
                outcome: Ok(_),
                plugins: Some(plugins),
                ..
            } if plugins[0].manifest.is_ok()
        ));
        assert!(matches!(
            missing,
            PluginsIntent::Reinstalled {
                outcome: Err(_),
                ..
            }
        ));
    }

    /// Issue 02 of spec 2026-11-27-agents-review-followups: a work whose
    /// thread ends without an answer, such as by a panic, answers what
    /// `stopped` gives: here a change that says the work stopped.
    #[test]
    fn a_work_that_ends_without_an_answer_answers_what_stopped_gives() {
        let answer = run(on_own_thread(
            |_| -> ChangeAnswer { panic!("the work broke") },
            stopped,
            PluginsIntent::Changed,
        ));

        assert!(matches!(
            answer,
            PluginsIntent::Changed(Err(InstallError::Stopped))
        ));
    }

    #[test]
    fn a_folder_with_no_plugin_says_why() {
        let folder = TempDir::new("plugins-io-empty");
        let shared = shared_in(&folder);

        let found = run(find_local(&shared, folder.path().join("nothing")));

        assert!(matches!(found, PluginsIntent::Found(Err(_))));
    }

    #[test]
    fn the_daily_check_with_no_plugins_reports_nothing() {
        let folder = TempDir::new("plugins-io-daily");
        let shared = shared_in(&folder);

        let checked = run(check_updates_if_due(&shared));

        assert!(matches!(
            checked,
            PluginsIntent::Checked {
                reports,
                plugins: Some(plugins),
                asked: false,
            } if reports.is_empty() && plugins.is_empty()
        ));
    }
}
