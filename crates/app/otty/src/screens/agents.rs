//! The screen of Agents mode. The agents feature fills it: the accounts,
//! the profiles and the projects in the left panel, the sessions table of
//! the selected project, the page of the selected profile or account, or a
//! card in the main area, the left side of the status bar, and the profile
//! dialog, the remove dialog, the statistics dialog, the New session dialog
//! and its menus as the mode overlays. The mode has no right panel (spec
//! Decision 6): the frame hides it.

use iced::widget::{Space, mouse_area};
use iced::{Element, Length};
use otty_app_slots::{MainArea, OverlayKind, Overlays, StatusBar as _};
use otty_app_theme::theme::ThemeProps;

use super::{bar_with_sessions, over_main_area, overlay_layer};
use crate::app::App;
use crate::frame::sidebar::SidebarIntent;
use crate::message::AppEvent;

/// Left panel of Agents mode under the switcher: the profiles and the
/// projects.
pub(crate) fn left_panel<'a>(
    app: &'a App,
    theme: ThemeProps<'a>,
) -> Element<'a, AppEvent> {
    app.agents.left_panel(theme).map(AppEvent::Agents)
}

/// Main area of Agents mode: the sessions table of the selected project,
/// the page of a profile or an account, or a card while there is neither.
pub(crate) fn main<'a>(
    app: &'a App,
    theme: ThemeProps<'a>,
) -> Element<'a, AppEvent> {
    app.agents
        .main_area(theme)
        .into_element(theme)
        .map(AppEvent::Agents)
}

/// Right panel of Agents mode: empty. The frame hides the panel in this
/// mode, so it is drawn only if it is ever shown.
pub(crate) fn right_panel<'a>() -> Element<'a, AppEvent> {
    Space::new().width(Length::Fill).height(Length::Fill).into()
}

/// Status bar of Agents mode: the counts of the projects and their sessions
/// on the left, from the agents feature; on the right the sessions button,
/// which switches to Terminal mode, and the OTTY version, as in Containers
/// mode.
pub(crate) fn status_bar<'a>(
    app: &'a App,
    theme: ThemeProps<'a>,
) -> Element<'a, AppEvent> {
    bar_with_sessions(theme.theme.ui(), app.tabs.len(), || {
        app.agents
            .status_bar()
            .into_iter()
            .map(|item| item.map(AppEvent::Agents))
            .collect()
    })
}

/// Return whether the profile dialog, the remove dialog, the statistics
/// dialog, the New session dialog or a menu of Agents mode is open.
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) fn has_overlay(app: &App) -> bool {
    crate::guards::agents_overlay(app).is_some()
}

/// Overlays of Agents mode: the profile dialog, the remove dialog, the
/// statistics dialog, the New session dialog or a menu, whichever is on
/// top. A dialog lies over the whole window; a menu opens at the pointer in
/// the main area, where the pointer is measured.
pub(crate) fn overlays<'a>(
    app: &'a App,
    theme: ThemeProps<'a>,
) -> Vec<Element<'a, AppEvent>> {
    let Some(overlay) = app.agents.overlay(theme) else {
        return Vec::new();
    };

    let kind = overlay.kind();
    let content = overlay_layer(overlay, AppEvent::Agents);
    if kind == OverlayKind::Dialog {
        return vec![content];
    }

    // The menu layer covers the main area, so it reports where the pointer
    // is in place of the main area: the next menu opens at the right spot.
    let layer = mouse_area(over_main_area(content)).on_move(|position| {
        AppEvent::Sidebar(SidebarIntent::WorkspaceCursorMoved { position })
    });

    vec![layer.into()]
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced_test::simulator;
    use otty_app_agents::{AgentsCtx, AgentsIntent};
    use otty_app_domain::mode::Mode;
    use otty_app_i18n::{self as i18n, Key};
    use otty_app_modes::ModesIntent;
    use otty_app_slots::Component;
    use otty_app_theme::theme::AppTheme;

    use super::*;
    use crate::dispatch;
    use crate::testing::agents::{codex_profile, show_codex_with_a_session};
    use crate::testing::running::RunningApp;
    use crate::testing::window::app;
    use crate::view::view;

    /// An app in Agents mode with one Codex session in `/work/otty`.
    fn agents_app() -> App {
        let mut app = app();
        show_codex_with_a_session(&mut app);

        app
    }

    #[test]
    fn before_the_profiles_are_read_the_main_area_shows_a_spinner() {
        let mut app = app();
        let _ = dispatch::dispatch(
            &mut app,
            AppEvent::Modes(ModesIntent::Select(Mode::Agents)),
        );
        let mut ui = simulator(view(&app));

        ui.find(iced::widget::Id::new(otty_app_agents::LOADING_SPINNER_ID))
            .expect("the loading spinner should show");
    }

    /// The first read opens the dashboard of the first profile; a project
    /// of the left panel can still be selected.
    #[test]
    fn agents_mode_opens_on_the_first_profile_and_selects_a_project() {
        let app = agents_app();
        let mut ui = simulator(view(&app));

        ui.find("Codex").expect("the profile should show");
        ui.find(crate::testing::agents::not_logged_in_line().as_str())
            .expect("the dashboard of the profile should show");
        assert!(ui.find(i18n::t(Key::AgentsStartTitle)).is_err());
        ui.click("otty").expect("the project should show");

        let events: Vec<AppEvent> = ui.into_messages().collect();
        assert!(events.iter().any(|event| matches!(
            event,
            AppEvent::Agents(AgentsIntent::SelectProject(folder))
                if folder == &PathBuf::from("/work/otty")
        )));
    }

    /// The sessions table of the selected project fills the main area;
    /// a right press on a row opens its menu over the main area, and its
    /// items take the press.
    #[test]
    fn a_selected_project_shows_its_sessions_table_and_the_row_menu() {
        let mut app = agents_app();
        let _ = app.agents.reduce(
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
            AgentsCtx::default(),
        );
        let mut ui = simulator(view(&app));
        ui.find("Fix the tabs").expect("the session should show");
        ui.find(i18n::t(Key::AgentsColumnTitle))
            .expect("the table should show");
        drop(ui);

        let _ = app
            .agents
            .reduce(AgentsIntent::OpenSessionMenu(0), AgentsCtx::default());
        let mut ui = simulator(view(&app));

        assert!(has_overlay(&app));
        ui.click(i18n::t(Key::AgentsCopySessionId))
            .expect("the menu should show");
        let events: Vec<AppEvent> =
            ui.into_messages().map(AppEvent::unmarked).collect();
        assert!(events.iter().any(|event| matches!(
            event,
            AppEvent::Agents(AgentsIntent::SessionMenu(
                otty_app_agents::SessionAction::CopySessionId
            ))
        )));
    }

    #[test]
    fn the_bar_shows_the_counts_the_sessions_button_and_the_version() {
        let app = agents_app();
        let theme = AppTheme::default();
        let mut ui = simulator(status_bar(&app, ThemeProps::new(&theme)));

        for label in [
            i18n::t(Key::AgentsStatusOneProject).to_string(),
            i18n::t(Key::AgentsStatusOneSession).to_string(),
            i18n::status_sessions(0),
            format!("OTTY {}", env!("CARGO_PKG_VERSION")),
        ] {
            ui.find(label.as_str())
                .expect("status bar item should be visible");
        }
    }

    /// Where each status bar text is in a bar `width` wide, or `None` for
    /// one that is left out.
    fn status_texts_at(width: f32) -> Vec<Option<iced::Rectangle>> {
        let app = agents_app();
        let theme = AppTheme::default();
        let bar =
            iced::widget::container(status_bar(&app, ThemeProps::new(&theme)))
                .width(width);
        let mut ui = simulator(bar);

        [
            i18n::t(Key::AgentsStatusOneProject).to_string(),
            i18n::t(Key::AgentsStatusOneSession).to_string(),
            i18n::status_sessions(0),
            format!("OTTY {}", env!("CARGO_PKG_VERSION")),
        ]
        .iter()
        .map(|label| ui.find(label.as_str()).ok().map(|text| text.bounds()))
        .collect()
    }

    #[test]
    fn in_a_narrow_bar_the_left_side_gives_way_before_the_right_side() {
        let wide = status_texts_at(1000.0);
        let width = 200.0;

        let narrow = status_texts_at(width);

        assert!(wide.iter().all(Option::is_some), "{wide:?}");
        assert!(narrow[1].is_none(), "the last left text goes first");
        let sessions = narrow[2].expect("the sessions button stays");
        let version = narrow[3].expect("the version stays");
        assert!(version.x + version.width <= width, "{version:?}");
        assert!(
            (sessions.width - wide[2].expect("shown").width).abs() < 0.5,
            "the sessions button keeps its size: {sessions:?}"
        );
        if let Some(projects) = narrow[0] {
            assert!(projects.x + projects.width <= sessions.x, "{projects:?}");
        }
    }

    /// The whole window of `app`, `width` by `height`.
    fn window_of(
        app: &App,
        width: f32,
        height: f32,
    ) -> iced_test::Simulator<'_, AppEvent> {
        iced_test::Simulator::with_size(
            iced::Settings::default(),
            iced::Size::new(width, height),
            view(app),
        )
    }

    fn profile_page_app() -> App {
        let mut app = agents_app();
        let _ = app.agents.reduce(
            AgentsIntent::SelectProfile(codex_profile()),
            AgentsCtx::default(),
        );

        app
    }

    /// Where the title of the needs of a profile that is not logged in,
    /// the line of its need, its Log in and the Profile info title are in a
    /// window `width` by `height`.
    fn profile_page_parts(width: f32, height: f32) -> [iced::Rectangle; 4] {
        let app = profile_page_app();
        let mut ui = window_of(&app, width, height);

        [
            i18n::t(Key::AgentsNeedsFromYou).to_string(),
            crate::testing::agents::not_logged_in_line(),
            i18n::filled(Key::TplAgentsNeedRun, &[("command", "codex login")]),
            i18n::t(Key::AgentsProfileInfo).to_string(),
        ]
        .map(|label| {
            ui.find(label.as_str())
                .expect("the part of the profile page should show")
                .bounds()
        })
    }

    #[test]
    fn in_a_wide_window_the_profile_page_has_one_column() {
        let [needs, hint, log_in, info] = profile_page_parts(1280.0, 800.0);

        // The title of the needs comes after the dot of its warning card,
        // so the line of the need marks the left edge of the column.
        assert!((info.x - hint.x).abs() < 1.0, "{info:?} {hint:?}");
        assert!(hint.y > needs.y, "{hint:?} under {needs:?}");
        assert!(info.y > log_in.y, "{info:?} under {log_in:?}");
        assert!(info.y > hint.y, "{info:?} under {hint:?}");
    }

    #[test]
    fn in_the_smallest_window_the_profile_page_has_one_column_and_log_in() {
        let (width, height) = (crate::app::MIN_WINDOW_WIDTH, 600.0);

        let [needs, hint, log_in, info] = profile_page_parts(width, height);

        assert!((info.x - hint.x).abs() < 1.0, "{info:?} {hint:?}");
        assert!(info.y > needs.y, "{info:?} under {needs:?}");
        assert!(log_in.x + log_in.width <= width, "{log_in:?} in reach");
    }

    /// The least window leaves the main area about 670 wide: the minimum
    /// widths of the sessions table fit, so it does not scroll sideways
    /// there (it does in a main area of 592, when the panel is wider).
    #[test]
    fn in_the_smallest_window_the_sessions_table_shows_every_column() {
        let mut app = agents_app();
        let _ = app.agents.reduce(
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
            AgentsCtx::default(),
        );
        let width = crate::app::MIN_WINDOW_WIDTH;
        let mut ui = window_of(&app, width, 600.0);

        let title = ui
            .find(i18n::t(Key::AgentsColumnTitle))
            .expect("the table should show")
            .bounds();
        let updated = ui
            .find(i18n::t(Key::AgentsColumnUpdated))
            .expect("the last column should show")
            .bounds();

        assert!(title.x > 0.0, "{title:?}");
        assert!(updated.x + updated.width <= width, "{updated:?}");
    }

    /// Spec 2026-11-19, Decision 6: a press on By project of the usage
    /// block goes through the frame to the feature, and the projects show
    /// in place of the models.
    #[test]
    fn pressing_by_project_in_the_window_shows_the_projects() {
        let mut app = profile_page_app();
        let tokens = otty_agents::ModelTokens::new(
            Some("claude-sonnet-4-5"),
            otty_agents::TokenCount::new(9_000, 0, 1_000),
            2,
        );
        let today = otty_agents::DaySpend::new(
            jiff::civil::date(2026, 11, 16),
            vec![tokens.clone()],
        )
        .with_parts(vec![otty_agents::ProjectModelTokens::new(
            Some(PathBuf::from("/work/otty")),
            tokens,
        )]);
        let spend = otty_agents::Spend::new(vec![today], Vec::new());
        let _ = app.agents.reduce(
            AgentsIntent::SpendLoaded(otty_app_agents::LoadedSpend {
                profile: codex_profile(),
                spend: otty_app_agents::SpendCount::Counted(spend),
                counted_at: std::time::SystemTime::now(),
            }),
            AgentsCtx::default(),
        );
        let mut ui = window_of(&app, 1280.0, 1400.0);
        ui.find("claude-sonnet-4-5").expect("By model shows first");
        ui.click(i18n::t(Key::AgentsTopByProject))
            .expect("the tab should show");
        let events: Vec<AppEvent> = ui.into_messages().collect();

        for event in events {
            let _ = crate::update::update_input(&mut app, event);
        }

        let mut ui = window_of(&app, 1280.0, 1400.0);
        ui.find(i18n::t(Key::AgentsColumnProject))
            .expect("the projects table should show");
        assert!(ui.find("claude-sonnet-4-5").is_err());
    }

    #[test]
    fn the_profile_dialog_is_drawn_over_the_window_and_takes_the_click() {
        let mut app = agents_app();
        let _ = app
            .agents
            .reduce(AgentsIntent::OpenAddProfile, AgentsCtx::default());
        let mut ui = simulator(view(&app));

        assert!(has_overlay(&app));
        ui.click(i18n::t(Key::ButtonCancel))
            .expect("the dialog should show");

        let events: Vec<AppEvent> = ui.into_messages().collect();
        assert!(events.iter().any(|event| matches!(
            event,
            AppEvent::Agents(AgentsIntent::Dialog(
                otty_app_agents::ProfileDialogIntent::Cancelled
            ))
        )));
    }

    /// A menu of the left panel lies in the main area at the pointer, its
    /// items take the press, and the layer reports the pointer.
    #[test]
    fn the_funnel_menu_lies_over_the_main_area_and_takes_the_press() {
        let mut app = agents_app();
        let ctx = AgentsCtx {
            cursor: iced::Point::new(60.0, 120.0),
            screen_size: iced::Size::new(1024.0, 700.0),
            has_local_pane: false,
            local_folder: None,
            shell: String::new(),
        };
        let _ = app
            .agents
            .reduce(AgentsIntent::ToggleProjectSearch, ctx.clone());
        let _ = app.agents.reduce(AgentsIntent::OpenFilterMenu, ctx);
        let mut ui = simulator(view(&app));

        assert!(has_overlay(&app));
        ui.click(i18n::t(Key::AgentsFilterSortByName))
            .expect("the menu should show");

        let events: Vec<AppEvent> =
            ui.into_messages().map(AppEvent::unmarked).collect();
        assert!(events.iter().any(|event| matches!(
            event,
            AppEvent::Agents(AgentsIntent::ProjectFilter(
                otty_app_agents::ProjectFilterChange::SortByName(true)
            ))
        )));
    }

    /// Owner, issue 35: Show statistics of the session menu goes through
    /// the frame to the feature, the dialog shows its spinner over the
    /// window while the read runs, and Esc closes it.
    #[test]
    fn show_statistics_in_the_window_opens_the_dialog_and_esc_closes_it() {
        let mut app = agents_app();
        let _ = app.agents.reduce(
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
            AgentsCtx::default(),
        );
        let _ = app
            .agents
            .reduce(AgentsIntent::OpenSessionMenu(0), AgentsCtx::default());
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.click(i18n::t(Key::AgentsShowStatistics))
            .expect("the item should show");
        let events: Vec<AppEvent> = ui.into_messages().collect();

        for event in events {
            let _ = crate::update::update_input(&mut app, event);
        }
        let opened = app.agents.top_overlay()
            == Some(otty_app_agents::AgentsOverlay::StatsDialog);
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.find(i18n::t(Key::AgentsStatsReading))
            .expect("the spinner note should show");
        ui.find("Fix the tabs").expect("the dialog is titled");
        drop(ui);
        let _ = crate::update::update_input(
            &mut app,
            AppEvent::Keyboard(crate::testing::keyboard::escape_press()),
        );

        assert!(opened);
        assert_eq!(app.agents.top_overlay(), None);
    }

    /// Owner, issue 18: the statistics popup of a session closes on a press
    /// on the dimmed area around it, through the window and the input
    /// checks, as the other dialogs do. A press on the popup keeps it.
    #[test]
    fn the_statistics_popup_closes_on_a_press_on_the_dimmed_area() {
        let mut app = agents_app();
        for intent in [
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
            AgentsIntent::OpenSessionMenu(0),
        ] {
            let _ = app.agents.reduce(intent, AgentsCtx::default());
        }
        let mut running = RunningApp::new(app);
        let stats = otty_app_agents::AgentsOverlay::StatsDialog;

        running.click_text(i18n::t(Key::AgentsShowStatistics));
        let opened = running.app().agents.top_overlay();
        running.click_text(i18n::t(Key::AgentsStatsReading));
        let kept = running.app().agents.top_overlay();
        running.move_to(iced::Point::new(40.0, 400.0));
        running.click(iced::mouse::Button::Left);

        assert_eq!(opened, Some(stats));
        assert_eq!(kept, Some(stats), "a press on the popup keeps it");
        assert_eq!(running.app().agents.top_overlay(), None);
    }

    /// Owner, issue 35: the statistics button of the project title row
    /// goes through the frame to the feature and opens the dialog.
    #[test]
    fn the_project_statistics_button_in_the_window_opens_the_dialog() {
        let mut app = agents_app();
        let _ = app.agents.reduce(
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
            AgentsCtx::default(),
        );
        let mut ui = window_of(&app, 1280.0, 800.0);
        let button = ui
            .find(iced::widget::Id::new(
                otty_app_agents::PROJECT_STATS_BUTTON_ID,
            ))
            .expect("the button should show")
            .bounds();
        ui.point_at(button.center());
        let _ = ui.simulate(iced_test::simulator::click());
        let events: Vec<AppEvent> = ui.into_messages().collect();

        for event in events {
            let _ = crate::update::update_input(&mut app, event);
        }

        assert_eq!(
            app.agents.top_overlay(),
            Some(otty_app_agents::AgentsOverlay::StatsDialog)
        );
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.find(i18n::t(Key::AgentsStatsReading))
            .expect("the dialog should show its spinner");
    }

    #[test]
    fn the_right_panel_of_agents_mode_is_empty() {
        let mut ui = simulator(right_panel());

        assert!(ui.find(i18n::t(Key::AgentsContinue)).is_err());
    }

    /// Press the widget with the id `id` in a window 1280 by 800 of `app`
    /// and let every message it sends through the input checks.
    fn press_widget(app: &mut App, id: &'static str) {
        let mut ui = window_of(app, 1280.0, 800.0);
        let button = ui
            .find(iced::widget::Id::new(id))
            .expect("the widget should show")
            .bounds();
        ui.point_at(button.center());
        let _ = ui.simulate(iced_test::simulator::click());
        let events: Vec<AppEvent> = ui.into_messages().collect();

        for event in events {
            let _ = crate::update::update_input(app, event);
        }
    }

    /// Owner, issue 36: the plus of the Projects section, pressed in the
    /// window, opens the New session dialog on the home folder (no terminal
    /// tab is open); once the folder is found, Start in the window opens
    /// the agent tab in it. The terminals are mocks: no agent starts.
    #[test]
    fn the_plus_opens_the_dialog_and_start_opens_the_agent_tab_there() {
        let (mut app, _terminals) =
            crate::testing::window::app_with_scripted_terminals();
        crate::testing::agents::show_codex(&mut app);
        let home = app.agents.env().home().to_path_buf();

        press_widget(&mut app, otty_app_agents::NEW_SESSION_BUTTON_ID);
        let opened = app.agents.top_overlay()
            == Some(otty_app_agents::AgentsOverlay::NewSessionDialog);
        let mut running = RunningApp::new(app);
        running.deliver(AppEvent::Agents(AgentsIntent::FolderLookedUp(
            otty_app_agents::LoadedFolder {
                query: otty_app_agents::FolderQuery {
                    asker: otty_app_agents::FolderAsker::NewSessionDialog,
                    folder: home.clone(),
                    list_in: home.clone(),
                    prefix: String::new(),
                },
                is_folder: true,
                suggestions: Vec::new(),
            },
        )));
        running.click_text(i18n::t(Key::AgentsStart));
        // The command is asked off the UI thread, and so is the session its
        // answer asks for; the built session opens the tab.
        let answer = crate::testing::agents::launched_in_tab(
            running.app(),
            crate::testing::agents::codex_profile(),
            None,
            "Codex",
            home.clone(),
        );
        running.deliver(answer);
        let waits_for_session = running.app().tabs.is_empty();
        running.deliver(crate::testing::agents::session_built_in_tab(
            "Codex",
            home.clone(),
        ));

        let app = running.app();
        assert!(opened);
        assert!(waits_for_session);
        assert_eq!(app.agents.top_overlay(), None);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs.active_tab_title(), Some("Codex"));
        assert_eq!(app.modes.active(), Mode::Terminal);
        assert_eq!(app.terminal.focused_local_folder(), Some(home));
    }

    /// Owner, issue 38: typing `~/.c` in the config folder field of the
    /// profile dialog goes through the window and the input checks to the
    /// dialog; the answer of the look-up shows the hidden config folders
    /// under the field. The answer is made up: nothing is read.
    #[test]
    fn typing_in_the_profile_dialog_folder_shows_its_suggestions() {
        let mut app = agents_app();
        let home = app.agents.env().home().to_path_buf();
        for intent in [
            AgentsIntent::OpenAddProfile,
            AgentsIntent::Dialog(
                otty_app_agents::ProfileDialogIntent::FolderChoicePicked(
                    otty_app_agents::FolderChoice::Typed,
                ),
            ),
        ] {
            let _ = app.agents.reduce(intent, AgentsCtx::default());
        }
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.click(otty_app_agents::PROFILE_CONFIG_FOLDER)
            .expect("the config folder field should show");
        let _ = ui.typewrite("~/.c");
        let events: Vec<AppEvent> = ui.into_messages().collect();

        for event in events {
            let _ = crate::update::update_input(&mut app, event);
        }
        let _ = crate::update::update_internal(
            &mut app,
            AppEvent::Agents(AgentsIntent::FolderLookedUp(
                otty_app_agents::LoadedFolder {
                    query: otty_app_agents::FolderQuery {
                        asker: otty_app_agents::FolderAsker::ProfileDialog,
                        folder: home.join(".c"),
                        list_in: home.clone(),
                        prefix: String::from(".c"),
                    },
                    is_folder: false,
                    suggestions: vec![home.join(".claude-work")],
                },
            )),
        );

        assert_eq!(
            app.agents.top_overlay(),
            Some(otty_app_agents::AgentsOverlay::ProfileDialog)
        );
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.find("~/.claude-work/")
            .expect("the suggestion should show under the field");
    }

    /// Typing in the folder field of the dialog goes through the window:
    /// the dialog takes its own answers. It opens on `~`, the home folder.
    #[test]
    fn typing_in_the_dialog_field_reaches_the_dialog() {
        let mut app = agents_app();
        press_widget(&mut app, otty_app_agents::NEW_SESSION_BUTTON_ID);
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.click(otty_app_agents::NEW_SESSION_FOLDER)
            .expect("the folder field should show");
        let _ = ui.typewrite("/x");
        let events: Vec<AppEvent> = ui.into_messages().collect();

        for event in events {
            let _ = crate::update::update_input(&mut app, event);
        }

        assert_eq!(
            app.agents.top_overlay(),
            Some(otty_app_agents::AgentsOverlay::NewSessionDialog)
        );
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.find("~/x").expect("the typed text is in the field");
    }

    /// Owner, issue 39: in the New session dialog, through the whole window
    /// and the input checks, type a path, press ↓ and Enter: the field
    /// holds the picked folder with a slash. The answer is made up: nothing
    /// is read.
    #[test]
    fn down_and_enter_in_the_dialog_field_pick_the_first_folder() {
        let mut app = agents_app();
        let home = app.agents.env().home().to_path_buf();
        press_widget(&mut app, otty_app_agents::NEW_SESSION_BUTTON_ID);
        let in_field = |app: &mut App,
                        act: &dyn Fn(
            &mut iced_test::Simulator<'_, AppEvent>,
        )| {
            let mut ui = window_of(app, 1280.0, 800.0);
            ui.click(otty_app_agents::NEW_SESSION_FOLDER)
                .expect("the folder field should show");
            act(&mut ui);
            let events: Vec<AppEvent> = ui.into_messages().collect();
            for event in events {
                let _ = crate::update::update_input(app, event);
            }
        };

        in_field(&mut app, &|ui| {
            let _ = ui.typewrite("/pro");
        });
        let _ = crate::update::update_internal(
            &mut app,
            AppEvent::Agents(AgentsIntent::FolderLookedUp(
                otty_app_agents::LoadedFolder {
                    query: otty_app_agents::FolderQuery {
                        asker: otty_app_agents::FolderAsker::NewSessionDialog,
                        folder: home.join("pro"),
                        list_in: home.clone(),
                        prefix: String::from("pro"),
                    },
                    is_folder: false,
                    suggestions: vec![
                        home.join("projects"),
                        home.join("promo"),
                    ],
                },
            )),
        );
        in_field(&mut app, &|ui| {
            ui.tap_key(iced::keyboard::key::Named::ArrowDown);
        });
        in_field(&mut app, &|ui| {
            ui.tap_key(iced::keyboard::key::Named::Enter);
        });

        assert_eq!(
            app.agents.top_overlay(),
            Some(otty_app_agents::AgentsOverlay::NewSessionDialog)
        );
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.find("~/projects/")
            .expect("the picked folder is in the field");
        assert!(ui.find("~/promo/").is_err(), "the list of ~/pro closed");
    }

    /// Press Tab with `modifiers` held, then type `letter`, in `ui`.
    fn tab_and_type(
        ui: &mut iced_test::Simulator<'_, AppEvent>,
        modifiers: iced::keyboard::Modifiers,
        letter: &str,
    ) {
        let _ = ui.simulate(crate::testing::keyboard::tab_tap(modifiers));
        let _ = ui.typewrite(letter);
    }

    /// Owner, issue 43: in the profile dialog, through the whole window and
    /// the input checks, Tab walks from the name to the config folder and
    /// back to the name, and Shift+Tab walks back; every letter reaches the
    /// field the keyboard is in.
    #[test]
    fn tab_walks_the_fields_of_the_profile_dialog() {
        use otty_app_agents::ProfileDialogIntent;

        let mut app = agents_app();
        for intent in [
            AgentsIntent::OpenAddProfile,
            AgentsIntent::Dialog(ProfileDialogIntent::FolderChoicePicked(
                otty_app_agents::FolderChoice::Typed,
            )),
        ] {
            let _ = app.agents.reduce(intent, AgentsCtx::default());
        }
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.click(iced::widget::Id::new("agents_profile_name"))
            .expect("the name field should show");
        let none = iced::keyboard::Modifiers::empty();
        tab_and_type(&mut ui, none, "a");
        tab_and_type(&mut ui, none, "b");
        tab_and_type(&mut ui, iced::keyboard::Modifiers::SHIFT, "c");
        let events: Vec<AppEvent> = ui.into_messages().collect();

        let typed: Vec<&str> = events
            .iter()
            .filter_map(|event| match event {
                AppEvent::Agents(AgentsIntent::Dialog(
                    ProfileDialogIntent::NameChanged(_),
                )) => Some("name"),
                AppEvent::Agents(AgentsIntent::Dialog(
                    ProfileDialogIntent::Folder(
                        otty_app_agents::FolderFieldIntent::Changed(_),
                    ),
                )) => Some("folder"),
                _ => None,
            })
            .collect();
        assert_eq!(typed, ["folder", "name", "folder"]);
        for event in events {
            let _ = crate::update::update_input(&mut app, event);
        }
        assert_eq!(
            app.agents.top_overlay(),
            Some(otty_app_agents::AgentsOverlay::ProfileDialog)
        );
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.find("b").expect("the name holds what was typed in it");
    }

    /// Owner, issue 43: in the New session dialog, through the whole window
    /// and the input checks, Tab gives the keyboard to the dialog's one
    /// field and keeps it there: the search field of the projects, which
    /// comes first in the window, behind the dialog, never gets it.
    #[test]
    fn tab_in_the_new_session_dialog_never_leaves_it() {
        let mut app = agents_app();
        let _ = app
            .agents
            .reduce(AgentsIntent::ToggleProjectSearch, AgentsCtx::default());
        press_widget(&mut app, otty_app_agents::NEW_SESSION_BUTTON_ID);
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.find(otty_app_agents::PROJECT_SEARCH)
            .expect("the projects search shows behind the dialog");
        let none = iced::keyboard::Modifiers::empty();
        tab_and_type(&mut ui, none, "x");
        tab_and_type(&mut ui, iced::keyboard::Modifiers::SHIFT, "y");
        let events: Vec<AppEvent> = ui.into_messages().collect();

        assert!(
            events.iter().all(|event| matches!(
                event,
                AppEvent::Agents(AgentsIntent::NewSessionDialog(_))
            )),
            "{events:?}"
        );
        for event in events {
            let _ = crate::update::update_input(&mut app, event);
        }
        let mut ui = window_of(&app, 1280.0, 800.0);
        ui.find("~xy")
            .expect("both letters are in the folder field");
    }
}
