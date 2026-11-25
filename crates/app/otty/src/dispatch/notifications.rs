use std::time::Instant;

use iced::Task;
use otty_app_agents::AgentsIntent;
use otty_app_domain::mode::Mode;
use otty_app_domain::place::AppPlace;
use otty_app_domain::plugins::PluginsPlace;
use otty_app_modes::ModesIntent;
use otty_app_notifications::{
    Notifications, NotificationsCtx, NotificationsIntent, NotificationsOutcome,
};
use otty_app_terminal::TerminalIntent;

use super::{Delivery, deliver};
use crate::app::App;
use crate::message::AppEvent;

/// The notifications get the time read from the clock, and read what they
/// report.
impl Delivery for NotificationsIntent {
    type Component = Notifications;

    fn parts(app: &mut App) -> (&mut Notifications, NotificationsCtx) {
        let ctx = NotificationsCtx {
            now: Instant::now(),
        };

        (&mut app.notifications, ctx)
    }

    fn read(app: &mut App, outcome: NotificationsOutcome) -> Task<AppEvent> {
        match outcome {
            // The open list takes the keyboard from the terminal, so typed
            // keys do not reach the shell and Esc reaches the frame, which
            // closes it.
            NotificationsOutcome::ListOpened => super::take_keyboard(),
            // The terminal decides: in Terminal mode the active pane gets its
            // keys back; in Containers mode nothing takes them.
            NotificationsOutcome::ListClosed => {
                deliver(app, TerminalIntent::FocusActive)
            },
            // A press on a notification with a place shows it, wherever
            // the user was: the page of a plugin in Plugins mode, or the
            // profile or the account in Agents mode whose page shows the
            // need.
            NotificationsOutcome::OpenPlace(AppPlace::Plugin { plugin }) => {
                super::open_plugins_mode(app, PluginsPlace::Plugin(plugin))
            },
            NotificationsOutcome::OpenPlace(place) => {
                let shown = deliver(app, ModesIntent::Select(Mode::Agents));
                let opened = deliver(app, AgentsIntent::OpenPlace(place));

                Task::batch([shown, opened])
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced_test::simulator;
    use otty_app_domain::place::AppPlace;

    use super::*;
    use crate::dispatch;
    use crate::testing::task_outputs::{
        focuses_nothing, runs_widget_operation,
    };
    use crate::testing::window::{app, open_shell_tab};
    use crate::view::view;

    #[test]
    fn a_pushed_error_shows_in_the_window_as_a_toast() {
        let mut app = app();

        let _none = deliver(
            &mut app,
            NotificationsIntent::Push(String::from("disk full")),
        );

        let mut ui = simulator(view(&app));
        assert!(ui.find("disk full").is_ok());
        assert_eq!(app.notifications.unseen_count(), 1);
    }

    /// Issue 01 of spec 2026-11-25-agents-review: a press on the row of a
    /// notification that names a profile closes the list and shows Agents
    /// mode, wherever the user was; the feature opens the profile there.
    #[test]
    fn a_press_on_a_notification_with_a_place_shows_agents_mode() {
        let mut app = app();
        let _ = deliver(
            &mut app,
            NotificationsIntent::PushWithPlace {
                text: String::from("Plugin OpenAI asked to run a command"),
                place: AppPlace::AgentsProfile {
                    agent: String::from("codex"),
                    folder: PathBuf::from("/home/user/.codex"),
                },
            },
        );
        let _ = deliver(&mut app, NotificationsIntent::OpenList);
        let before = app.modes.active();

        // The first notification of a run has the id 0.
        let _ = deliver(&mut app, NotificationsIntent::Open(0));

        assert_ne!(before, Mode::Agents);
        assert_eq!(app.modes.active(), Mode::Agents);
        assert!(!app.notifications.is_list_open());
    }

    /// Issue 23 of spec 2026-11-25-agents-review: a press on a
    /// notification that names a plugin, such as one whose files changed
    /// outside OTTY, shows Plugins mode, wherever the user was; the mode
    /// selects the plugin there.
    #[test]
    fn a_press_on_a_notification_with_a_plugin_shows_plugins_mode() {
        let mut app = app();
        let _ = deliver(
            &mut app,
            NotificationsIntent::PushWithPlace {
                text: String::from(
                    "The files of plugin Example changed outside OTTY",
                ),
                place: AppPlace::Plugin {
                    plugin: String::from("example"),
                },
            },
        );
        let before = app.modes.active();

        let _ = deliver(&mut app, NotificationsIntent::Open(0));

        assert_ne!(before, Mode::Plugins);
        assert_eq!(app.modes.active(), Mode::Plugins);
    }

    /// Issue 01: a press on a notification with no place changes nothing.
    #[test]
    fn a_press_on_a_notification_without_a_place_stays() {
        let mut app = app();
        let _ = deliver(
            &mut app,
            NotificationsIntent::Push(String::from("disk full")),
        );
        let before = app.modes.active();

        let _ = deliver(&mut app, NotificationsIntent::Open(0));

        assert_eq!(app.modes.active(), before);
        assert_eq!(app.notifications.unseen_count(), 1);
    }

    /// The open list takes the keyboard from the terminal, as any menu
    /// does, so typed keys reach no shell and Esc reaches the frame.
    #[test]
    fn an_opened_list_takes_the_keyboard_focus() {
        let mut app = app();

        let task = deliver(&mut app, NotificationsIntent::OpenList);

        assert!(app.notifications.is_list_open());
        assert!(focuses_nothing(task));
    }

    /// Without a terminal tab no pane takes the keyboard after the list
    /// closes.
    #[test]
    fn a_closed_list_without_a_terminal_tab_moves_no_focus() {
        let mut app = app();
        let _open = deliver(&mut app, NotificationsIntent::OpenList);

        let task = deliver(&mut app, NotificationsIntent::CloseList);

        assert!(!app.notifications.is_list_open());
        assert_eq!(task.units(), 0);
    }

    /// In Terminal mode the active pane gets its keys back when the list
    /// closes; while the list is open, no pane takes them from it.
    #[test]
    fn closing_the_list_gives_the_pane_its_keys_in_terminal_mode() {
        let mut app = app();
        let _tab = open_shell_tab(&mut app);
        let _open = deliver(&mut app, NotificationsIntent::OpenList);
        let under_the_list = runs_widget_operation(dispatch::dispatch(
            &mut app,
            AppEvent::Terminal(TerminalIntent::FocusActive),
        ));

        let task = deliver(&mut app, NotificationsIntent::CloseList);

        assert!(!under_the_list);
        assert!(runs_widget_operation(task));
    }
}
