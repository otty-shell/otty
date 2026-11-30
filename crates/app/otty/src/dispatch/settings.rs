//! Delivers the intents of the Settings dialog and reads what it reports:
//! the reads and writes of the saved settings, the export and the import,
//! the saved settings the window takes, the keyboard and what to tell. An
//! import also gives the launches of its file and the pinned modes it
//! saved to their features.

use std::sync::Arc;

use iced::Task;
use otty_app_agents::AgentsIntent;
use otty_app_i18n as i18n;
use otty_app_modes::ModesIntent;
use otty_app_notifications::NotificationsIntent;
use otty_app_quick_launch::QuickLaunchIntent;
use otty_app_settings::{
    Settings, SettingsData, SettingsIntent, SettingsOutcome,
};
use otty_app_settings_io::ImportAnswer;
use otty_app_terminal::TerminalIntent;

use super::{Delivery, deliver};
use crate::app::App;
use crate::language;
use crate::message::AppEvent;

/// The Settings dialog reads what it reports.
impl Delivery for SettingsIntent {
    type Component = Settings;

    fn parts(app: &mut App) -> (&mut Settings, ()) {
        (&mut app.settings, ())
    }

    fn read(app: &mut App, outcome: SettingsOutcome) -> Task<AppEvent> {
        match outcome {
            // The open dialog takes the keyboard from the terminal, so typed
            // keys do not reach the shell and Esc reaches the frame.
            SettingsOutcome::Opened => super::take_keyboard(),
            SettingsOutcome::ReadSaved => otty_app_settings_io::read(
                &app.store,
                app.default_shell.clone(),
            )
            .map(AppEvent::Settings),
            SettingsOutcome::WriteSaved(settings) => {
                otty_app_settings_io::write(&app.store, settings)
                    .map(AppEvent::Settings)
            },
            SettingsOutcome::Applied(settings) => apply(app, &settings),
            // The terminal decides: in Terminal mode the active pane gets its
            // keys back; in Containers mode nothing takes them.
            SettingsOutcome::Closed => {
                deliver(app, TerminalIntent::FocusActive)
            },
            // Applied settings come first, so the text is in their language.
            SettingsOutcome::Failed(problem) => {
                deliver(app, NotificationsIntent::Push(problem.text()))
            },
            SettingsOutcome::Export => otty_app_settings_io::export(
                &app.store,
                app.default_shell.clone(),
            )
            .map(AppEvent::Settings),
            SettingsOutcome::Import => otty_app_settings_io::import(
                &app.store,
                app.default_shell.clone(),
                Arc::clone(&app.login_env),
            )
            .map(AppEvent::SettingsImported),
            SettingsOutcome::Told(notice) => {
                deliver(app, NotificationsIntent::Push(notice.text()))
            },
        }
    }
}

/// Give each feature its part of a finished import: the launches of its
/// file, which quick launch adds and saves, and the pinned modes it saved
/// first, then the settings, which apply and tell
/// the user. A given-up or failed import changed nothing.
pub(crate) fn imported(app: &mut App, answer: ImportAnswer) -> Task<AppEvent> {
    match answer {
        ImportAnswer::Imported {
            settings,
            saved,
            file,
        } => {
            let (launches, pinned) = saved.into_parts();

            let tree = deliver(app, QuickLaunchIntent::Imported(launches));
            let modes = match pinned {
                Some(pinned) => {
                    deliver(app, ModesIntent::PinnedImported(pinned))
                },
                None => Task::none(),
            };
            let applied = deliver(
                app,
                SettingsIntent::ImportCompleted {
                    imported: settings,
                    file,
                },
            );

            Task::batch([tree, modes, applied])
        },
        ImportAnswer::Cancelled => {
            deliver(app, SettingsIntent::TransferCancelled)
        },
        ImportAnswer::Failed(problem) => {
            deliver(app, SettingsIntent::TransferFailed(problem))
        },
    }
}

/// Give saved settings to the window and the terminals: the language of
/// the interface, of the fonts and of the plugins, the theme with its
/// colors for the open terminals, and the shell with its integration
/// files, written in the background.
///
/// New terminals take the theme from `app.theme_manager` and the shell
/// from `app.shell_session`; the saved editor and the equalize-panes switch
/// stay in `app.settings.saved()`.
fn apply(app: &mut App, saved: &SettingsData) -> Task<AppEvent> {
    let language_before = i18n::current_locale();
    language::apply(saved.language().fixed());
    let told = if i18n::current_locale() == language_before {
        Task::none()
    } else {
        tell_plugins_language(app)
    };
    app.theme_manager.set_theme(saved.theme());
    let palette = Box::new(app.theme_manager.current().terminal_palette());
    let recolored = deliver(app, TerminalIntent::ApplyTheme { palette });

    let integrated = otty_app_shell::integrate(
        saved.terminal_shell().to_string(),
        app.shell_integration_dir.clone(),
        app.login_env.otty_zdotdirs().to_vec(),
    )
    .map(AppEvent::ShellIntegrated);

    Task::batch([recolored, integrated, told])
}

/// Give the plugins the language of the interface the user just picked.
/// When a plugin with the language receiver answers that its texts depend
/// on it, Agents mode reads again at once, as its Refresh button does, so
/// the needs of the plugins show in the new language (spec
/// 2026-11-19-agent-plugins, issue 20).
fn tell_plugins_language(app: &App) -> Task<AppEvent> {
    let tag = i18n::current_locale().tag().to_string();

    otty_app_agents_io::tell_language(
        app.plugin_io.process.clone(),
        Arc::clone(&app.language_receivers),
        tag,
    )
    .then(|changed| {
        if changed {
            Task::done(AppEvent::Agents(AgentsIntent::Refresh))
        } else {
            Task::none()
        }
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced_test::simulator;
    use otty_app_domain::mode::Mode;
    use otty_app_settings::{
        SettingsLoad, SettingsLoadStatus, SettingsNotice, SettingsProblem,
    };
    use otty_app_state::{ExportFile, Store};
    use otty_app_testing::task::task_outputs;
    use otty_app_theme::theme::BuiltinTheme;

    use super::*;
    use crate::testing::task_outputs::{
        focuses_nothing, runs_widget_operation,
    };
    use crate::testing::window::{
        app, edit_the_shell, open_settings, open_shell_tab, test_settings,
    };
    use crate::view::view;

    /// Saved settings with the light theme, that apply without switching
    /// the language of the other tests or writing shell files.
    fn light_settings() -> SettingsData {
        let mut saved = test_settings();
        saved.set_theme(BuiltinTheme::OttyLight);

        saved
    }

    /// The open dialog takes the keyboard from the terminal, as any
    /// overlay does, and the saved settings are read again.
    #[test]
    fn an_opened_dialog_takes_the_keyboard_and_reads_the_file() {
        let mut app = app();

        let task = deliver(&mut app, SettingsIntent::Open);

        assert!(app.settings.is_open());
        assert!(focuses_nothing(task));
    }

    /// Save keeps the dialog open; the written settings come back as
    /// SaveCompleted and the window takes their theme.
    #[test]
    fn a_finished_save_gives_the_window_the_saved_theme_and_keeps_the_dialog() {
        let mut app = app();
        open_settings(&mut app);

        let task =
            deliver(&mut app, SettingsIntent::SaveCompleted(light_settings()));

        assert!(app.settings.is_open());
        assert_eq!(app.theme().to_string(), BuiltinTheme::OttyLight.title());
        assert_eq!(app.settings.saved(), &light_settings());
        // The shell of the saved settings is integrated in the background
        // and becomes the session new terminals start.
        let events = task_outputs(task);
        assert!(matches!(
            events.as_slice(),
            [AppEvent::ShellIntegrated(session)]
                if session.name() == "sh"
        ));
    }

    /// The settings read when the dialog opens apply too: someone may have
    /// changed the file since the start.
    #[test]
    fn settings_read_again_give_the_window_their_theme() {
        let mut app = app();
        open_settings(&mut app);

        let _shell = deliver(
            &mut app,
            SettingsIntent::ReloadLoaded(SettingsLoad::new(
                light_settings(),
                SettingsLoadStatus::Loaded,
            )),
        );

        assert_eq!(app.theme().to_string(), BuiltinTheme::OttyLight.title());
    }

    /// A failed read, a failed save and a broken file each become a toast.
    #[test]
    fn a_failure_becomes_a_toast() {
        let failures = [
            (
                SettingsIntent::ReloadFailed(String::from("no access")),
                SettingsProblem::ReadFailed(String::from("no access")),
            ),
            (
                SettingsIntent::SaveFailed(String::from("disk full")),
                SettingsProblem::SaveFailed(String::from("disk full")),
            ),
        ];

        for (failure, problem) in failures {
            let mut app = app();
            open_settings(&mut app);

            let _none = deliver(&mut app, failure);

            let mut ui = simulator(view(&app));
            assert_eq!(app.notifications.unseen_count(), 1);
            assert!(ui.find(problem.text()).is_ok(), "{problem:?}");
        }
    }

    #[test]
    fn a_broken_file_applies_the_defaults_and_becomes_a_toast() {
        let mut app = app();
        app.theme_manager.set_theme(BuiltinTheme::OttyLight);
        open_settings(&mut app);
        edit_the_shell(&mut app, "/bin/edited");

        let _shell = deliver(
            &mut app,
            SettingsIntent::ReloadLoaded(SettingsLoad::new(
                test_settings(),
                SettingsLoadStatus::Invalid(String::from("expected value")),
            )),
        );

        let problem =
            SettingsProblem::FileInvalid(String::from("expected value"));
        assert_eq!(app.theme().to_string(), BuiltinTheme::OttyDark.title());
        assert!(!app.settings.has_unsaved_edits());
        assert_eq!(app.notifications.unseen_count(), 1);
        assert!(simulator(view(&app)).find(problem.text()).is_ok());
    }

    /// Closing drops the edits; without a terminal tab nothing takes the
    /// keyboard after it.
    #[test]
    fn a_closed_dialog_drops_the_edits() {
        let mut app = app();
        open_settings(&mut app);
        edit_the_shell(&mut app, "/bin/edited");

        let task = deliver(&mut app, SettingsIntent::Close);

        assert!(!app.settings.is_open());
        assert!(!app.settings.has_unsaved_edits());
        assert_eq!(task.units(), 0);
    }

    /// Owner, Q1 variant A of the old app: in Terminal mode the active pane
    /// gets its keys back when Settings closes.
    #[test]
    fn closing_settings_gives_the_pane_its_keys_in_terminal_mode() {
        let mut app = app();
        let _tab = open_shell_tab(&mut app);
        open_settings(&mut app);

        let task = deliver(&mut app, SettingsIntent::Close);

        assert!(!app.settings.is_open());
        assert!(runs_widget_operation(task));
    }

    /// Saved settings bring their theme colors to the terminals: new ones
    /// start with them (the open ones take them too, see the terminal
    /// feature).
    #[test]
    fn saved_settings_color_new_terminals() {
        let mut app = app();
        let _tab = open_shell_tab(&mut app);
        let before = render_background(&app);

        let _shell =
            deliver(&mut app, SettingsIntent::SaveCompleted(light_settings()));

        assert_ne!(render_background(&app), before);
        assert_eq!(
            render_background(&app),
            BuiltinTheme::OttyLight.terminal_palette().background
        );
    }

    /// The background new terminals start with now.
    fn render_background(app: &App) -> String {
        crate::dispatch::terminal::base_settings(app)
            .theme
            .color_pallete
            .background
            .clone()
    }

    /// Save writes in the background; the saved settings stay as they were
    /// until the answer comes back.
    #[test]
    fn save_writes_in_the_background() {
        let mut app = app();
        open_settings(&mut app);
        edit_the_shell(&mut app, "/bin/edited");

        let task = deliver(&mut app, SettingsIntent::Save);

        assert_eq!(task.units(), 1);
        assert_eq!(
            app.settings.saved().terminal_shell(),
            test_settings().terminal_shell()
        );
    }

    /// The answer of an import of a file with the light theme, a shell
    /// this computer does not have, the launch "laptop" and Plugins mode
    /// pinned, saved in a store of its own.
    fn imported_answer() -> ImportAnswer {
        let file = ExportFile::from_json(
            &serde_json::json!({
                "version": 1,
                "settings": {
                    "theme": { "name": BuiltinTheme::OttyLight.name() },
                    "terminal": { "shell": "/opt/otty-test/missing-shell" },
                },
                "quick_launches": {
                    "version": 1,
                    "root": {"title": "Root", "expanded": true, "children": [{
                        "kind": "Command", "title": "laptop",
                        "spec": {"type": "Custom", "custom": {
                            "program": "ssh", "args": [], "env": [],
                            "working_directory": null}}
                    }]}
                },
                "pinned_modes": ["plugins"],
            })
            .to_string(),
        )
        .expect("the file is an export file");
        let settings = test_settings().imported(file.settings(), |_| false);
        let saved = Store::in_memory()
            .import(&file, settings.settings())
            .expect("the file is imported");

        ImportAnswer::Imported {
            settings,
            saved,
            file: PathBuf::from("/home/user/otty-settings.json"),
        }
    }

    /// Issue 09 of spec 2026-11-27-plugins-on-trust: an import gives the
    /// launches to quick launch, the pinned modes to the mode switcher and
    /// the settings to the dialog and the window, and tells the user, with
    /// the shell that stayed.
    #[test]
    fn an_import_gives_each_feature_its_part() {
        let mut app = app();
        open_settings(&mut app);
        let _ = deliver(&mut app, SettingsIntent::Import);
        let _ = deliver(&mut app, SettingsIntent::ImportConfirmed);

        let _task = imported(&mut app, imported_answer());

        let paths: Vec<Vec<String>> = app
            .quick_launch
            .launches()
            .into_iter()
            .map(|launch| launch.path().to_vec())
            .collect();
        assert_eq!(paths, [["Imported", "laptop"]]);
        assert_eq!(app.modes.pinned(), &[Mode::Plugins]);
        assert_eq!(app.theme().to_string(), BuiltinTheme::OttyLight.title());
        assert_eq!(
            app.settings.saved().terminal_shell(),
            test_settings().terminal_shell()
        );
        let shell_kept = SettingsNotice::ShellKept {
            shell: String::from("/opt/otty-test/missing-shell"),
            kept: test_settings().terminal_shell().to_string(),
        };
        assert_eq!(app.notifications.unseen_count(), 2);
        assert!(simulator(view(&app)).find(shell_kept.text()).is_ok());
    }

    /// A given-up import changes nothing; a failed one is told.
    #[test]
    fn a_failed_import_is_told_and_changes_nothing() {
        let mut app = app();
        open_settings(&mut app);
        let pinned = app.modes.pinned().to_vec();
        let problem = SettingsProblem::ImportFromNewerOtty(2);

        let _cancelled = imported(&mut app, ImportAnswer::Cancelled);
        let _failed = imported(&mut app, ImportAnswer::Failed(problem.clone()));

        assert_eq!(app.modes.pinned(), pinned.as_slice());
        assert_eq!(app.notifications.unseen_count(), 1);
        assert!(simulator(view(&app)).find(problem.text()).is_ok());
    }
}
