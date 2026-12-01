//! Delivers the intents of Plugins mode and reads what it reports: the
//! installs, updates and removals `otty-app-plugins-io` runs, the parts
//! Agents mode loads when the installed plugins change, and what Agents
//! mode shows of them. Settings and Agents mode open the mode at a place
//! through [`open_plugins_mode`].

use iced::Task;
use iced::widget::operation;
use otty_app_agents::AgentsIntent;
use otty_app_agents_io::{self as agents_io, LoadedReaders};
use otty_app_domain::mode::Mode;
use otty_app_domain::plugin_load::PartsToLoad;
use otty_app_domain::plugins::PluginsPlace;
use otty_app_notifications::NotificationsIntent;
use otty_app_plugins::{Plugins, PluginsCtx, PluginsIntent, PluginsOutcome};
use otty_app_plugins_io as plugins_io;

use super::{Delivery, deliver};
use crate::app::App;
use crate::message::AppEvent;

/// Plugins mode gets the pointer and the size of the main area for the
/// menu of a plugin, how many of OTTY's own logins each plugin made, which
/// its Remove dialog names, and whether the state store is only read, and
/// reads what it reports.
impl Delivery for PluginsIntent {
    type Component = Plugins;

    fn parts(app: &mut App) -> (&mut Plugins, PluginsCtx) {
        let ctx = PluginsCtx {
            cursor: app.sidebar.cursor(),
            screen_size: app.screen_size,
            own_logins: app.agents.own_logins_by_plugin(),
            is_state_read_only: app.store.is_read_only(),
        };

        (&mut app.plugins, ctx)
    }

    fn read(app: &mut App, outcome: PluginsOutcome) -> Task<AppEvent> {
        let installer = &app.plugin_io.installer;

        match outcome {
            PluginsOutcome::FocusField(id) => operation::focus(id),
            PluginsOutcome::RefreshCatalog => {
                plugins_io::refresh_catalog(installer).map(AppEvent::Plugins)
            },
            PluginsOutcome::ReadCatalog => {
                plugins_io::read_catalog(installer).map(AppEvent::Plugins)
            },
            PluginsOutcome::FindInCatalog(id) => {
                plugins_io::find_in_catalog(installer, id)
                    .map(AppEvent::Plugins)
            },
            PluginsOutcome::FindLocal(folder) => {
                plugins_io::find_local(installer, folder).map(AppEvent::Plugins)
            },
            PluginsOutcome::Install { plan } => {
                plugins_io::install(installer, *plan).map(AppEvent::Plugins)
            },
            PluginsOutcome::SetPartOn { plugin, part, on } => {
                plugins_io::set_part_on(installer, plugin, part, on)
                    .map(AppEvent::Plugins)
            },
            PluginsOutcome::Remove(plugin) => {
                plugins_io::remove(installer, plugin).map(AppEvent::Plugins)
            },
            // Agents mode forgets everything the agents setup keeps for the
            // plugin, its own logins, accounts, given keys and keyring
            // allowance, and takes the keyring back from it (issue 13 of
            // spec 2026-11-23-accounts-apart-from-profiles; issue 07 of
            // spec 2026-11-25-agents-review).
            PluginsOutcome::Removed(plugin) => {
                deliver(app, AgentsIntent::PluginRemoved(plugin))
            },
            PluginsOutcome::CheckUpdate(plugin) => {
                plugins_io::check_update(installer, plugin)
                    .map(AppEvent::Plugins)
            },
            PluginsOutcome::CheckUpdatesIfDue => {
                plugins_io::check_updates_if_due(installer)
                    .map(AppEvent::Plugins)
            },
            PluginsOutcome::Reload(plugin) => {
                plugins_io::reload(installer, plugin).map(AppEvent::Plugins)
            },
            PluginsOutcome::Reinstall(plugin) => {
                plugins_io::reinstall(installer, plugin).map(AppEvent::Plugins)
            },
            PluginsOutcome::OpenPage(page) => {
                plugins_io::open_page(page).map(AppEvent::Plugins)
            },
            PluginsOutcome::CopyText(text) => iced::clipboard::write(text),
            PluginsOutcome::LoadParts(parts) => load_parts(app, parts),
            PluginsOutcome::Notes(notes) => {
                deliver(app, AgentsIntent::PluginNotesChanged(notes))
            },
            // Try again starts a paused part: Agents mode reads again, and
            // the snapshot after this update shows the part running.
            PluginsOutcome::TryAgain { plugin, part } => {
                app.plugin_io.watch.try_again(&plugin, &part);
                deliver(app, AgentsIntent::Refresh)
            },
            // Restart plugins after the plugin process stopped too often.
            PluginsOutcome::RestartPlugins => {
                app.plugin_io.process.restart();
                Task::none()
            },
            // What Reload, Check for updates or an update did (issue 35).
            PluginsOutcome::Done(text) => {
                deliver(app, NotificationsIntent::PushDone(text))
            },
            PluginsOutcome::Failed(text) => {
                deliver(app, NotificationsIntent::Push(text))
            },
            // A plugin whose files changed outside OTTY: the press opens
            // its page (issue 23 of spec 2026-11-25-agents-review).
            PluginsOutcome::FailedWithPlace { text, place } => {
                deliver(app, NotificationsIntent::PushWithPlace { text, place })
            },
        }
    }
}

/// Show Plugins mode at `place`: Manage plugins…, "Read by",
/// Add plugin… of Agents mode (issue 30).
pub(crate) fn open_plugins_mode(
    app: &mut App,
    place: PluginsPlace,
) -> Task<AppEvent> {
    super::show_mode_then(app, Mode::Plugins, PluginsIntent::Open(place))
}

/// Loads the parts `parts` of the installed plugins in the background, as
/// at start and after each change of the installed plugins; only the
/// answer of the latest load is taken.
pub(crate) fn load_parts(
    app: &mut App,
    parts: Vec<PartsToLoad>,
) -> Task<AppEvent> {
    let load = app.plugin_loads.next();

    agents_io::load_readers(
        app.plugin_io.process.clone(),
        parts,
        app.agents.env().home().to_path_buf(),
        agents_io::plugin_variables(),
        app.hidden_entries.clone(),
    )
    .map(move |loaded| AppEvent::PluginsLoaded(load, loaded))
}

/// The parts of the installed plugins were loaded: Agents mode reads with
/// them and their provider parts from now on, the watch of Plugins mode
/// keeps their health and logs, and the mode shows the plugins that did
/// not load as broken.
pub(crate) fn loaded_plugins(
    app: &mut App,
    load: u64,
    loaded: LoadedReaders,
) -> Task<AppEvent> {
    // A load that an newer one followed, such as the one at start after a
    // part was turned on meanwhile, would bring back what that changed.
    if !app.plugin_loads.is_latest(load) {
        return Task::none();
    }

    app.plugin_providers = loaded.providers;
    app.language_receivers = loaded.language_receivers;
    app.plugin_io.watch.watch(loaded.running);

    let agents = deliver(app, AgentsIntent::ReadersChanged(loaded.readers));
    let plugins = deliver(
        app,
        PluginsIntent::Loaded {
            failed: loaded.failed,
        },
    );

    Task::batch([agents, plugins])
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;
    use otty_app_modes::ModesIntent;

    use super::*;
    use crate::testing::window::app;

    /// Issue 30: "Read by" of Agents mode shows Plugins mode; Esc in a
    /// dialog of the mode closes the dialog and stays in the mode.
    #[test]
    fn agents_mode_opens_plugins_mode_and_esc_closes_its_dialog() {
        use crate::guards::{Overlay, top_overlay};
        use crate::testing::keyboard::escape_press;
        use crate::update::update_input;

        let mut app = app();

        let _ = deliver(
            &mut app,
            AgentsIntent::OpenPlugin(String::from("example")),
        );
        let in_mode = app.modes.active();
        let _ =
            update_input(&mut app, AppEvent::Plugins(PluginsIntent::AddPlugin));
        let on_top = top_overlay(&app);
        let _ = update_input(&mut app, AppEvent::Keyboard(escape_press()));

        assert_eq!(in_mode, Mode::Plugins);
        assert_eq!(on_top, Some(Overlay::PluginsDialog));
        assert!(!app.plugins.has_dialog());
        assert_eq!(app.modes.active(), Mode::Plugins);
    }

    /// Issue 35: what Reload or Check for updates did, or why it failed,
    /// is a toast in the window.
    #[test]
    fn the_results_of_plugins_mode_are_notifications() {
        let mut app = app();

        let _done = PluginsIntent::read(
            &mut app,
            PluginsOutcome::Done(String::from("Plugin Example reloaded")),
        );
        let _failed = PluginsIntent::read(
            &mut app,
            PluginsOutcome::Failed(String::from(
                "Plugin Example could not be reloaded: no file",
            )),
        );

        let mut ui = simulator(crate::view::view(&app));
        assert!(ui.find("Plugin Example reloaded").is_ok());
        assert!(
            ui.find("Plugin Example could not be reloaded: no file")
                .is_ok()
        );
        assert_eq!(app.notifications.unseen_count(), 2);
    }

    /// Issue 23 of spec 2026-11-25-agents-review: a failure of Plugins
    /// mode that names a plugin is an error notification whose press
    /// opens Plugins mode.
    #[test]
    fn a_failure_with_a_plugin_is_a_notification_that_opens_plugins_mode() {
        use otty_app_domain::place::AppPlace;

        let mut app = app();
        let text = "The files of plugin Example changed outside OTTY";

        let _ = PluginsIntent::read(
            &mut app,
            PluginsOutcome::FailedWithPlace {
                text: String::from(text),
                place: AppPlace::Plugin {
                    plugin: String::from("example"),
                },
            },
        );
        let shown = simulator(crate::view::view(&app)).find(text).is_ok();
        // The first notification of a run has the id 0.
        let _ = deliver(&mut app, NotificationsIntent::Open(0));

        assert!(shown);
        assert_eq!(app.modes.active(), Mode::Plugins);
    }

    /// Issue 13 of spec 2026-11-23-accounts-apart-from-profiles: Plugins
    /// mode is told how many own logins each plugin made, and once a
    /// plugin is removed (the installer saved the plugins without it, so
    /// the store dropped its rows), Agents mode reads again and its own
    /// logins are gone.
    #[test]
    fn a_removed_plugin_takes_its_own_logins_out_of_agents_mode() {
        use std::collections::BTreeMap;

        use otty_agents::{AgentId, OwnLogin, ProviderId};
        use otty_app_agents::AgentsSetup;
        use otty_app_testing::task::task_outputs;
        use otty_plugin_types::Source;
        use otty_plugin_types::fixtures::{example_manifest, installed};

        use crate::testing::agents::saved_loaded;

        let login = |id: &str, plugin: &str| {
            OwnLogin::new(
                id,
                plugin,
                ProviderId::new(plugin),
                AgentId::new("coder"),
            )
        };
        let source = |name: &str| Source::Registry {
            repository: format!("https://github.com/someone/{name}"),
        };
        let example = installed(&example_manifest("0.1.0"), source("example"));
        let other_manifest = example_manifest("0.1.0").replacen(
            "id = \"example\"",
            "id = \"other\"",
            1,
        );
        let other = installed(&other_manifest, source("other"));
        let saved = AgentsSetup::default()
            .with_found_report_shown()
            .with_own_login(login("a1", "example"))
            .with_own_login(login("b2", "other"));
        let mut app = app();
        app.store
            .write_plugins(&[example, other.clone()])
            .expect("the plugins are saved");
        app.store
            .write_agents_setup(&saved)
            .expect("the profiles are saved");
        let _ = deliver(&mut app, saved_loaded(saved));
        let (_, asked) = PluginsIntent::parts(&mut app);

        app.store
            .write_plugins(&[other])
            .expect("the plugin is removed");
        let reread = PluginsIntent::read(
            &mut app,
            PluginsOutcome::Removed(String::from("example")),
        );
        for answer in task_outputs(reread) {
            let _ = super::super::dispatch(&mut app, answer);
        }

        assert_eq!(
            asked.own_logins,
            BTreeMap::from([
                (String::from("example"), 1),
                (String::from("other"), 1),
            ])
        );
        assert_eq!(
            app.agents.own_logins_by_plugin(),
            BTreeMap::from([(String::from("other"), 1)])
        );
    }

    /// A dialog of Plugins mode is not on screen in another mode, so it
    /// takes no input there.
    #[test]
    fn the_dialog_of_plugins_mode_counts_only_in_the_mode() {
        use crate::guards::top_overlay;

        let mut app = app();
        let _ = open_plugins_mode(&mut app, PluginsPlace::AddPlugin);
        let in_mode = top_overlay(&app);

        let _ = deliver(&mut app, ModesIntent::Select(Mode::Terminal));

        assert!(in_mode.is_some());
        assert_eq!(top_overlay(&app), None);
    }

    /// Issue 01 of spec 2026-11-27-plugins-on-trust: the load at start may
    /// answer after a load asked later, as when a part was turned on
    /// meanwhile; its answer is dropped, so it does not bring back what
    /// the later load changed.
    #[test]
    fn the_answer_of_an_older_load_is_dropped() {
        let mut app = app();
        let readers = || {
            agents_io::readers_now(
                &app_process(),
                &[],
                std::env::temp_dir(),
                &[],
                &[String::from("codex")],
            )
        };
        let older = app.plugin_loads.next();
        let newer = app.plugin_loads.next();

        let _none = loaded_plugins(&mut app, older, readers());
        let after_older = app.agents.known_agents().len();
        let _none = loaded_plugins(&mut app, newer, readers());
        let after_newer = app.agents.known_agents().len();

        assert_eq!(after_older, 1, "the older answer is dropped");
        assert_eq!(after_newer, 0, "the newer answer is taken");
    }

    /// A process for loads of no plugin.
    fn app_process() -> otty_plugin_process::PluginProcess {
        otty_plugin_process::PluginProcess::new(
            otty_plugin_process::ProcessCommand::child(
                std::path::PathBuf::from("/no/such/otty"),
                Vec::new(),
            ),
            agents_io::engine_setup(&std::env::temp_dir(), "/bin/sh", &[]),
        )
    }

    /// Issue 07, left for issue 09: the loaded parts give Agents mode its
    /// readers and the provider parts that read the accounts.
    #[test]
    fn loaded_plugins_reach_agents_mode() {
        let mut app = app();
        let loaded = agents_io::readers_now(
            &app.plugin_io.process,
            &[],
            std::env::temp_dir(),
            &[],
            &[String::from("codex")],
        );

        let load = app.plugin_loads.next();
        let _none = loaded_plugins(&mut app, load, loaded);

        assert!(
            app.agents.known_agents().iter().all(|agent| agent
                .entry()
                .id()
                .as_str()
                != "codex")
        );
        assert!(app.plugin_providers.is_empty());
    }
}
