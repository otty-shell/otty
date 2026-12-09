use std::path::{Path, PathBuf};
use std::time::SystemTime;

use iced::Task;
use iced::widget::{operation, pane_grid};
use otty_agents::{AgentCommand, OwnLogin};
use otty_app_agents::{Agents, AgentsCtx, AgentsIntent, AgentsOutcome};
use otty_app_agents_io as agents_io;
use otty_app_domain::exit_behavior::ExitBehavior;
use otty_app_domain::mode::Mode;
use otty_app_explorer::ExplorerIntent;
use otty_app_modes::ModesIntent;
use otty_app_notifications::NotificationsIntent;
use otty_app_tabs::TabsIntent;
use otty_app_terminal::TerminalIntent;
use otty_ui_term::settings::SessionKind;

use super::{Delivery, deliver, terminal};
use crate::app::App;
use crate::frame::sidebar::SidebarIntent;
use crate::message::AppEvent;

/// Where the session of an agent's command opens once it is built.
#[derive(Debug, Clone)]
pub(crate) enum AgentPlace {
    /// A command tab titled `title`, such as a session of the agent.
    Tab { title: String },
    /// The tab of a need, such as the install of the agent's program: the
    /// feature is told which tab it is, and reads the profiles again once
    /// it closes (see `dispatch/tabs.rs`).
    FixTab { title: String },
    /// The login tab of OTTY's own login `login`: the feature is told which
    /// tab it is, and asks for the accounts of the login once it closes.
    LoginTab { title: String, login: OwnLogin },
    /// A new pane named `title` on the right of the focused pane of the
    /// tab in front.
    Split { title: String },
}

/// The session of an agent's command, built off the UI thread, and where
/// it opens.
#[derive(Clone)]
pub(crate) struct AgentSession {
    place: AgentPlace,
    session: SessionKind,
}

#[cfg(test)]
impl AgentSession {
    /// `session`, built to open at `place`, as it comes back.
    pub(crate) fn new(place: AgentPlace, session: SessionKind) -> Self {
        Self { place, session }
    }
}

impl std::fmt::Debug for AgentSession {
    /// Names where it opens and the program, never a variable: the
    /// session holds the environment of the user's login shell, which may
    /// hold a secret, such as a key exported in `~/.zshrc`.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let program = match &self.session {
            SessionKind::Local(options) => options.program().as_str(),
            _ => "",
        };

        formatter
            .debug_struct("AgentSession")
            .field("place", &self.place)
            .field("program", &program)
            .finish()
    }
}

/// The agents feature, behind Agents mode, reads what it reports.
///
/// The active mode reaches the feature as [`AgentsIntent::ModeChanged`]
/// (see `dispatch/modes.rs`), and the start of OTTY as
/// [`AgentsIntent::LoadInBackground`] (see `startup.rs`). A real failure the
/// feature reports as [`AgentsOutcome::Failed`] or
/// [`AgentsOutcome::FailedWithPlace`] becomes a notification.
impl Delivery for AgentsIntent {
    type Component = Agents;

    /// The feature reads where the pointer is and how big the main area
    /// is, where its menus open; whether the tab in front of Terminal mode
    /// has a pane on this computer, which Continue in a split splits; the
    /// folder of that pane, where the New session dialog opens; the user's
    /// shell, which the commands it shows are written for; and a new random
    /// id for a profile the user adds.
    fn parts(app: &mut App) -> (&mut Agents, AgentsCtx<'_>) {
        let ctx = AgentsCtx {
            cursor: app.sidebar.cursor(),
            screen_size: app.screen_size,
            has_local_pane: app.terminal.has_local_pane_in_front(),
            local_folder: app.terminal.focused_local_folder(),
            shell: app.shell_session.program(),
            now: SystemTime::now(),
            new_profile_id: agents_io::new_profile_id(),
        };

        (&mut app.agents, ctx)
    }

    fn read(app: &mut App, outcome: AgentsOutcome) -> Task<AppEvent> {
        match outcome {
            AgentsOutcome::LoadProfiles => agents_io::load_profiles(
                app.agents.known_agents(),
                &app.plugin_providers,
                &app.store,
                &app.plugins_folder,
                &app.login_env,
            )
            .map(AppEvent::Agents),
            // OTTY's own logins live in the folder of their plugin,
            // `<plugin>/accounts/<id>/` (spec
            // 2026-11-23-accounts-apart-from-profiles, issue 13).
            AgentsOutcome::PrepareOwnLogin {
                plugin,
                provider,
                agent,
            } => agents_io::prepare_own_login(
                &app.plugin_providers,
                &app.plugins_folder,
                plugin,
                provider,
                agent,
            )
            .map(AppEvent::Agents),
            AgentsOutcome::MakeOwnLoginFolder(login) => {
                agents_io::make_own_login_folder(&app.plugins_folder, login)
                    .map(AppEvent::Agents)
            },
            AgentsOutcome::CheckOwnLogin(login) => agents_io::check_own_login(
                &app.plugin_providers,
                &app.plugins_folder,
                login,
            )
            .map(AppEvent::Agents),
            AgentsOutcome::RemoveOwnLoginFolder {
                login,
                profile_folders,
            } => agents_io::remove_own_login_folder(
                &app.plugins_folder,
                login,
                profile_folders,
            )
            .map(AppEvent::Agents),
            AgentsOutcome::PrepareLogInAgain(login) => agents_io::log_in_again(
                &app.plugin_providers,
                &app.plugins_folder,
                login,
            )
            .map(AppEvent::Agents),
            // The login tab opens like the tab of a need, once its session
            // is built (see `open_agent_session`).
            AgentsOutcome::OpenLoginTab {
                login,
                title,
                folder,
                command,
            } => build_agent_session(
                app,
                AgentPlace::LoginTab { title, login },
                &folder,
                &command,
            ),
            AgentsOutcome::LoadVersion(agent) => agents_io::load_version(
                app.agents.known_agents(),
                agent,
                &app.login_env,
            )
            .map(AppEvent::Agents),
            // The plugins the user allowed may read the entries their parts
            // declare from now on; every other plugin is refused.
            AgentsOutcome::AllowPluginKeyring(plugins) => {
                app.plugin_io.process.set_keyring_plugins(plugins);
                Task::none()
            },
            AgentsOutcome::LoadSessions(profile) => {
                agents_io::load_sessions(app.agents.known_agents(), profile)
                    .map(AppEvent::Agents)
            },
            // The list prices the agent part prices the tokens at.
            AgentsOutcome::LoadSpend(profile) => agents_io::load_spend(
                app.agents.known_agents(),
                profile,
                app.agents.api_prices(),
            )
            .map(AppEvent::Agents),
            AgentsOutcome::LoadBill {
                organization,
                given,
            } => agents_io::load_bill(
                &app.plugin_providers,
                organization,
                given,
                &app.login_env,
            )
            .map(AppEvent::Agents),
            // The list prices the provider part prices the sessions of a
            // key at.
            AgentsOutcome::LoadAccountUsage {
                account,
                given,
                may_start_programs,
            } => agents_io::load_account_usage(
                &app.plugin_providers,
                account,
                given,
                may_start_programs,
                app.agents.api_prices(),
                &app.login_env,
            )
            .map(AppEvent::Agents),
            AgentsOutcome::LoadPrices { fetch_again } => {
                agents_io::load_prices(&app.store, fetch_again)
                    .map(AppEvent::Agents)
            },
            AgentsOutcome::LoadSessionStats { profile, session } => {
                agents_io::load_session_stats(
                    app.agents.known_agents(),
                    profile,
                    session,
                    app.agents.api_prices(),
                )
                .map(AppEvent::Agents)
            },
            AgentsOutcome::LoadProjectStats { folder, profiles } => {
                agents_io::load_project_stats(
                    app.agents.known_agents(),
                    folder,
                    profiles,
                    app.agents.api_prices(),
                )
                .map(AppEvent::Agents)
            },
            // A session tab, the tab of a need and a split open once the
            // session of their command is built (see `open_agent_session`).
            AgentsOutcome::OpenTab {
                title,
                folder,
                command,
            } => build_agent_session(
                app,
                AgentPlace::Tab { title },
                &folder,
                &command,
            ),
            AgentsOutcome::OpenFixTab {
                title,
                folder,
                command,
            } => build_agent_session(
                app,
                AgentPlace::FixTab { title },
                &folder,
                &command,
            ),
            AgentsOutcome::OpenSplit {
                title,
                folder,
                command,
            } => build_agent_session(
                app,
                AgentPlace::Split { title },
                &folder,
                &command,
            ),
            // A shell tab like New terminal, whose shell starts in the
            // folder, as Open in terminal of Files does.
            AgentsOutcome::OpenFolder(folder) => deliver(
                app,
                TabsIntent::OpenTerminalTab {
                    folder: Some(folder),
                },
            ),
            AgentsOutcome::CopyCommand(command) => {
                agents_io::copy_command(app.shell_session.program(), &command)
                    .map(AppEvent::Agents)
            },
            // The agent's part runs in the plugin process: its command is
            // asked off the UI thread, and the answer opens the tab.
            AgentsOutcome::Launch(ask) => {
                agents_io::launch(app.agents.known_agents(), ask)
                    .map(AppEvent::Agents)
            },
            AgentsOutcome::CopyText(text) => iced::clipboard::write(text),
            AgentsOutcome::OpenPage(page) => {
                agents_io::open_page(page).map(AppEvent::Agents)
            },
            // Terminal mode with the Files panel shown at the folder, as a
            // terminal that went there would show it; no tab opens.
            AgentsOutcome::ShowInFiles(folder) => Task::batch([
                deliver(app, ModesIntent::Select(Mode::Terminal)),
                deliver(app, SidebarIntent::RevealRight),
                deliver(app, ExplorerIntent::SyncRoot { cwd: folder }),
            ]),
            AgentsOutcome::SaveProfiles { saved, create_dirs } => {
                agents_io::save_profiles(&app.store, saved, create_dirs)
                    .map(AppEvent::Agents)
            },
            AgentsOutcome::LookUpFolder(query) => {
                agents_io::look_up_folder(query).map(AppEvent::Agents)
            },
            AgentsOutcome::FocusNewSessionFolder => {
                operation::focus(otty_app_agents::NEW_SESSION_FOLDER)
            },
            AgentsOutcome::Failed(text) => {
                deliver(app, NotificationsIntent::Push(text))
            },
            // An account whose numbers were not found: the press opens
            // its page.
            AgentsOutcome::FailedWithPlace { text, place } => {
                deliver(app, NotificationsIntent::PushWithPlace { text, place })
            },
            AgentsOutcome::FocusProjectSearch => {
                operation::focus(otty_app_agents::PROJECT_SEARCH)
            },
            AgentsOutcome::FocusRenameField => {
                operation::focus(otty_app_agents::RENAME_FIELD)
            },
            AgentsOutcome::MenuOpened => super::take_keyboard(),
            AgentsOutcome::OpenPlugins(place) => {
                super::open_plugins_mode(app, place)
            },
        }
    }
}

/// Show Agents mode, then open the New session dialog over it on `folder`
/// (the home folder without one). A command and Files both start a session
/// in a folder this way.
pub(super) fn new_session_in(
    app: &mut App,
    folder: Option<PathBuf>,
) -> Task<AppEvent> {
    super::show_mode_then(
        app,
        Mode::Agents,
        AgentsIntent::OpenNewSessionDialog(folder),
    )
}

/// Open the built session of an agent's command where Agents mode asked.
/// A tab stays open when the agent fails, so its error can be read, and
/// shows Terminal mode, as every opened tab does. For a split Terminal
/// mode shows first, so the panes take its grid size; then the new pane
/// opens on the right of the focused one.
pub(crate) fn open_agent_session(
    app: &mut App,
    built: AgentSession,
) -> Task<AppEvent> {
    let session = built.session;

    match built.place {
        AgentPlace::Tab { title } => {
            deliver(app, command_tab(app, title, session))
        },
        AgentPlace::FixTab { title } => {
            let opened = deliver(app, command_tab(app, title, session));
            let watched = match app.tabs.active_tab_id() {
                Some(tab_id) => {
                    deliver(app, AgentsIntent::FixTabOpened(tab_id))
                },
                None => Task::none(),
            };
            Task::batch([opened, watched])
        },
        AgentPlace::LoginTab { title, login } => {
            let opened = deliver(app, command_tab(app, title, session));
            let watched = match app.tabs.active_tab_id() {
                Some(tab_id) => {
                    deliver(app, AgentsIntent::LoginTabOpened { tab_id, login })
                },
                None => Task::none(),
            };
            Task::batch([opened, watched])
        },
        AgentPlace::Split { title } => {
            let settings = terminal::base_settings(app).with_session(session);

            super::show_mode_then(
                app,
                Mode::Terminal,
                TerminalIntent::SplitFocusedPaneWith {
                    axis: pane_grid::Axis::Vertical,
                    settings: Box::new(settings),
                    title,
                },
            )
        },
    }
}

/// Build, off the UI thread, the session that runs the agent `command` in
/// `folder` (the project folder, or the home folder for a login): the
/// program starts directly with the copy of the login shell's environment
/// for that folder, so an agent installed by a version manager is found
/// when OTTY was started from the desktop (spec Decision 3). The session
/// comes back as [`AppEvent::AgentSessionBuilt`] and opens at `place`.
fn build_agent_session(
    app: &App,
    place: AgentPlace,
    folder: &Path,
    command: &AgentCommand,
) -> Task<AppEvent> {
    let session = otty_app_shell::command_session(
        &app.login_env,
        folder,
        command.program(),
        command.args(),
        command.env(),
    );

    session.map(move |session| {
        AppEvent::AgentSessionBuilt(Box::new(AgentSession {
            place: place.clone(),
            session,
        }))
    })
}

/// The command tab on this computer titled `title` whose terminal runs
/// `session`. The tab stays open when its program fails, so the error can
/// be read.
fn command_tab(app: &App, title: String, session: SessionKind) -> TabsIntent {
    terminal::local_command_tab(
        app,
        title,
        session,
        ExitBehavior::CloseOnSuccess,
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced_test::simulator;
    use otty_app_domain::mode::Mode;
    use otty_app_modes::ModesIntent;
    use otty_app_testing::task::task_outputs;
    use otty_ui_term::settings::LocalSessionOptions;

    use super::*;
    use crate::testing::agents::{
        PROJECT, SESSION_TITLE, show_codex_with_a_session,
    };
    use crate::testing::keyboard::enter_press;
    use crate::testing::window::{app, app_with_scripted_terminals};

    fn codex_command() -> AgentCommand {
        AgentCommand::new("codex")
            .with_arg("resume")
            .with_arg("a1")
            .with_env("CODEX_HOME", "/home/user/.codex-work")
    }

    /// Show Agents mode with one Codex session and select it in the
    /// sessions table of its project.
    fn select_the_session(app: &mut App) {
        show_codex_with_a_session(app);

        for intent in [
            AgentsIntent::SelectProject(PathBuf::from(PROJECT)),
            AgentsIntent::SelectSession(0),
        ] {
            let _ = deliver(app, intent);
        }
    }

    #[test]
    fn agents_mode_reads_the_profiles_when_it_opens() {
        let mut app = app();

        let task = deliver(&mut app, ModesIntent::Select(Mode::Agents));

        assert!(app.agents.is_active());
        assert_eq!(task.units(), 1);
    }

    #[test]
    fn the_sessions_of_a_profile_are_read_in_the_background() {
        let mut app = app();
        let profile = otty_agents::Profile::default_for(
            otty_agents::AgentId::new("codex"),
            "Codex",
            PathBuf::from("/no/such/.codex"),
        );

        let task =
            AgentsIntent::read(&mut app, AgentsOutcome::LoadSessions(profile));

        assert_eq!(task.units(), 1);
    }

    /// At the start of OTTY, with Terminal mode on screen, Agents mode
    /// starts reading the profiles and Containers mode looking for the
    /// engines; neither mode shows.
    #[test]
    fn the_first_reads_start_with_no_mode_on_screen() {
        use otty_app_containers::ContainersIntent;

        let mut app = app();

        let agents = deliver(&mut app, AgentsIntent::LoadInBackground);
        let containers = deliver(&mut app, ContainersIntent::LoadInBackground);

        assert_eq!(agents.units(), 1);
        assert_eq!(containers.units(), 1);
        assert_eq!(app.modes.active(), Mode::Terminal);
        assert!(!app.agents.is_active());
        assert!(!app.containers.is_active());
    }

    #[test]
    fn the_tokens_of_a_profile_are_counted_in_the_background() {
        let mut app = app();
        let profile = otty_agents::Profile::default_for(
            otty_agents::AgentId::new("stranger"),
            "Stranger",
            PathBuf::from("/no/such/.stranger"),
        );

        let task =
            AgentsIntent::read(&mut app, AgentsOutcome::LoadSpend(profile));

        assert_eq!(task.units(), 1);
    }

    #[test]
    fn the_bill_of_an_organization_is_read_in_the_background() {
        let mut app = app();
        let given = otty_agents::GivenKey::new(
            "admin",
            otty_agents::KeyRef::EnvVar(String::from("OTTY_TEST_NO_SUCH_KEY")),
        );
        let organization = otty_agents::Account::new(
            "anthropic",
            otty_agents::ProviderId::new("anthropic"),
            "org:made-up-org",
            "Made-up org",
            otty_agents::AccountKind::Organization,
            vec![otty_agents::FoundIn::profile(
                otty_agents::AgentId::new("stranger"),
                PathBuf::from("/no/such/.stranger"),
            )],
        );

        let task = AgentsIntent::read(
            &mut app,
            AgentsOutcome::LoadBill {
                organization,
                given: vec![given],
            },
        );

        assert_eq!(task.units(), 1);
    }

    /// The usage of an account is read by its part in the background;
    /// nothing is read here, the account is made up.
    #[test]
    fn the_usage_of_an_account_are_read_in_the_background() {
        let mut app = app();
        let account = otty_agents::Account::new(
            "tealcloud",
            otty_agents::ProviderId::new("tealcloud"),
            "key:made-up",
            "key ••••made",
            otty_agents::AccountKind::Key,
            vec![otty_agents::FoundIn::profile(
                otty_agents::AgentId::new("stranger"),
                PathBuf::from("/no/such/.stranger"),
            )],
        );

        let task = AgentsIntent::read(
            &mut app,
            // The list prices the provider part prices the sessions of a
            // key at.
            AgentsOutcome::LoadAccountUsage {
                account,
                given: Vec::new(),
                may_start_programs: false,
            },
        );

        assert_eq!(task.units(), 1);
    }

    /// Issue 09 of spec 2026-11-23-accounts-apart-from-profiles: Log in
    /// again asks the part for its login command in the background; no
    /// plugin is installed here, so nothing is asked of an agent.
    #[test]
    fn log_in_again_asks_for_the_login_command_in_the_background() {
        let mut app = app();
        let login = otty_agents::OwnLogin::new(
            "6f0c1e2a",
            "openai",
            otty_agents::ProviderId::new("openai"),
            otty_agents::AgentId::new("codex"),
        );

        let task = AgentsIntent::read(
            &mut app,
            AgentsOutcome::PrepareLogInAgain(login),
        );

        assert_eq!(task.units(), 1);
    }

    /// The statistics of a session and of a project are read in the
    /// background; nothing is read here, the profiles are made up.
    #[test]
    fn the_statistics_are_read_in_the_background() {
        let mut app = app();
        let profile = otty_agents::Profile::default_for(
            otty_agents::AgentId::new("stranger"),
            "Stranger",
            PathBuf::from("/no/such/.stranger"),
        );

        let session = AgentsIntent::read(
            &mut app,
            AgentsOutcome::LoadSessionStats {
                profile: profile.clone(),
                session: otty_agents::SessionId::new("s1"),
            },
        );
        let project = AgentsIntent::read(
            &mut app,
            AgentsOutcome::LoadProjectStats {
                folder: PathBuf::from("/work/otty"),
                profiles: vec![profile],
            },
        );

        assert_eq!(session.units(), 1);
        assert_eq!(project.units(), 1);
    }

    /// The folder typed in the New session dialog is looked up in the
    /// background; nothing is read here, the folder is made up.
    #[test]
    fn the_typed_folder_is_looked_up_in_the_background() {
        let mut app = app();

        let task = AgentsIntent::read(
            &mut app,
            AgentsOutcome::LookUpFolder(otty_app_agents::FolderQuery {
                asker: otty_app_agents::FolderAsker::NewSessionDialog,
                folder: PathBuf::from("/no/such/folder"),
                list_in: PathBuf::from("/no/such"),
                prefix: String::from("folder"),
            }),
        );

        assert_eq!(task.units(), 1);
    }

    /// The feature is told the folder of the focused tab on this computer,
    /// where the New session dialog opens. The terminals are mocks.
    #[test]
    fn the_feature_is_told_the_folder_of_the_focused_local_tab() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        let before = AgentsIntent::parts(&mut app)
            .1
            .local_folder
            .map(Path::to_path_buf);
        let _ = deliver(
            &mut app,
            TabsIntent::OpenTerminalTab {
                folder: Some(PathBuf::from("/work/otty")),
            },
        );

        let told = AgentsIntent::parts(&mut app).1.local_folder;

        assert_eq!(before, None);
        assert_eq!(told, Some(Path::new("/work/otty")));
    }

    /// The session of an agent's command, as it comes back built, that
    /// opens at `place` and starts the made-up agent in `folder`.
    fn built(place: AgentPlace, folder: &str) -> AgentSession {
        let options = LocalSessionOptions::default()
            .with_program("/usr/bin/codex")
            .with_args(vec![String::from("resume"), String::from("a1")])
            .with_working_directory(PathBuf::from(folder));

        AgentSession::new(place, SessionKind::from_local_options(options))
    }

    /// Issue 06 of spec 2026-11-27-plugins-on-trust: the session of the
    /// agent is built off the UI thread, since it may ask the user's shell
    /// for its environment; no tab opens before it comes back.
    #[test]
    fn an_agent_tab_waits_for_its_session_built_off_the_ui_thread() {
        let (mut app, _terminals) = app_with_scripted_terminals();

        let task = AgentsIntent::read(
            &mut app,
            AgentsOutcome::OpenTab {
                title: String::from("Fix the tabs"),
                folder: PathBuf::from("/work/otty"),
                command: codex_command(),
            },
        );

        assert_eq!(task.units(), 1);
        assert_eq!(app.tabs.len(), 0);
    }

    /// The built session opens as a command tab that stays open when the
    /// agent fails, and Terminal mode shows it. The terminals are mocks,
    /// so no agent starts.
    #[test]
    fn a_built_session_opens_one_tab_in_terminal_mode() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        let _ = deliver(&mut app, ModesIntent::Select(Mode::Agents));

        let _ = open_agent_session(
            &mut app,
            built(
                AgentPlace::Tab {
                    title: String::from("Fix the tabs"),
                },
                "/work/otty",
            ),
        );

        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs.active_tab_title(), Some("Fix the tabs"));
        assert_eq!(app.modes.active(), Mode::Terminal);
        assert!(!app.agents.is_active());
    }

    /// Issue 32: the tab of a need, such as the install of the agent's
    /// program, opens as a session tab does, and the feature is told which
    /// tab it is: once it closes, the profiles are read again. The
    /// terminals are mocks: nothing is installed.
    #[test]
    fn the_tab_of_a_need_opens_and_its_closing_reaches_agents_mode() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        let _ = deliver(&mut app, ModesIntent::Select(Mode::Agents));

        let _ = open_agent_session(
            &mut app,
            built(
                AgentPlace::FixTab {
                    title: String::from("OpenCode"),
                },
                "/home/user",
            ),
        );
        let tab_id = app.tabs.active_tab_id().expect("the install tab");
        let watched = app.agents.is_watching_tab(tab_id);
        let _ = deliver(&mut app, TabsIntent::CloseTab { tab_id });

        assert!(watched);
        assert_eq!(app.tabs.len(), 0);
        assert!(!app.agents.is_watching_tab(tab_id));
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 6: the login
    /// tab of OTTY's own login opens as the tab of a need does, the
    /// feature watches it, and once it closes the feature no longer does.
    /// The terminals are mocks: no agent logs in.
    #[test]
    fn the_login_tab_of_an_own_login_is_watched_until_it_closes() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        let _ = deliver(&mut app, ModesIntent::Select(Mode::Agents));
        let login = otty_agents::OwnLogin::new(
            "6f0c1e2a",
            "openai",
            otty_agents::ProviderId::new("openai"),
            otty_agents::AgentId::new("codex"),
        );

        let _ = open_agent_session(
            &mut app,
            built(
                AgentPlace::LoginTab {
                    title: String::from("Log in with Codex"),
                    login,
                },
                "/home/user",
            ),
        );
        let tab_id = app.tabs.active_tab_id().expect("the login tab");
        let watched = app.agents.is_watching_tab(tab_id);
        let _ = deliver(&mut app, TabsIntent::CloseTab { tab_id });

        assert!(watched);
        assert_eq!(app.modes.active(), Mode::Terminal);
        assert!(!app.agents.is_watching_tab(tab_id));
    }

    /// Continue in a split splits the focused pane of the shell tab in
    /// front and shows Terminal mode; the feature is told that the pane is
    /// there. The terminals are mocks: no agent starts.
    #[test]
    fn continue_in_a_split_splits_the_pane_in_front_and_shows_terminal_mode() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        let before = AgentsIntent::parts(&mut app).1.has_local_pane;
        crate::testing::window::open_terminal_tab(&mut app);
        let _ = deliver(&mut app, ModesIntent::Select(Mode::Agents));
        let told = AgentsIntent::parts(&mut app).1.has_local_pane;

        let asked = AgentsIntent::read(
            &mut app,
            AgentsOutcome::OpenSplit {
                title: String::from("Fix the tabs"),
                folder: PathBuf::from("/work/otty"),
                command: codex_command(),
            },
        );
        let _ = open_agent_session(
            &mut app,
            built(
                AgentPlace::Split {
                    title: String::from("Fix the tabs"),
                },
                "/work/otty",
            ),
        );

        assert!(!before);
        assert!(told);
        assert_eq!(asked.units(), 1);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.terminal.pane_count(), Some(2));
        assert_eq!(app.modes.active(), Mode::Terminal);
        assert_eq!(app.tabs.active_tab_title(), Some("Fix the tabs"));
    }

    /// The agent never reports its folder, as a shell does, so Files and
    /// the status bar show the project folder the tab was started in, also
    /// after another tab was in front.
    #[test]
    fn a_continued_session_shows_its_project_folder_in_files() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        let _ = deliver(&mut app, ModesIntent::Select(Mode::Agents));
        let _ = open_agent_session(
            &mut app,
            built(
                AgentPlace::Tab {
                    title: String::from("Fix the tabs"),
                },
                "/work/otty",
            ),
        );
        let agent_tab = app.tabs.active_tab_id().expect("the agent tab");
        let shell_tab = crate::testing::window::open_shell_tab(&mut app);
        let _ =
            deliver(&mut app, TabsIntent::ActivateTab { tab_id: shell_tab });

        let _ =
            deliver(&mut app, TabsIntent::ActivateTab { tab_id: agent_tab });

        assert_eq!(
            app.explorer.watched_folders(),
            vec![PathBuf::from("/work/otty")]
        );
        assert_eq!(app.terminal.focused_folder_path(), Some("/work/otty"));
    }

    /// Open folder in terminal opens a shell tab, not the agent, and
    /// Terminal mode shows it.
    #[test]
    fn the_folder_opens_in_a_shell_tab() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        let _ = deliver(&mut app, ModesIntent::Select(Mode::Agents));

        let _ = AgentsIntent::read(
            &mut app,
            AgentsOutcome::OpenFolder(PathBuf::from("/work/otty")),
        );

        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs.active_tab_title(), Some(app.shell_session.name()));
        assert_eq!(app.modes.active(), Mode::Terminal);
    }

    /// Spec 2026-11-19, Decision 7: Open folder of a profile shows its
    /// folder in the Files panel of Terminal mode; nothing starts in it.
    #[test]
    fn open_folder_of_a_profile_shows_it_in_files() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        let _ = deliver(&mut app, ModesIntent::Select(Mode::Agents));
        let theme = app.theme_manager.current().clone();

        let _ = AgentsIntent::read(
            &mut app,
            AgentsOutcome::ShowInFiles(PathBuf::from("/home/user/.codex")),
        );
        let mut files = simulator(crate::screens::terminal::right_panel(
            &app,
            otty_app_theme::theme::ThemeProps::new(&theme),
        ));

        assert_eq!(app.modes.active(), Mode::Terminal);
        assert!(app.sidebar.vm().is_right_open);
        assert_eq!(app.tabs.len(), 0, "no tab opens");
        files.find(".codex").expect("Files shows the folder");
    }

    #[test]
    fn the_resume_command_and_the_id_go_to_the_clipboard() {
        let mut app = app();

        let command = AgentsIntent::read(
            &mut app,
            AgentsOutcome::CopyCommand(codex_command()),
        );
        let id = AgentsIntent::read(
            &mut app,
            AgentsOutcome::CopyText(String::from("a1")),
        );

        assert_eq!(command.units(), 1);
        assert_eq!(id.units(), 1);
    }

    /// Enter that no widget took continues the selected session of the
    /// sessions table in a command tab. The terminals are mocks: no agent
    /// starts, and the login shell of the test app is not there, so its
    /// session is built with OTTY's own environment.
    #[test]
    fn enter_continues_the_selected_session_in_a_tab() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        select_the_session(&mut app);

        let _ = crate::dispatch::dispatch(
            &mut app,
            AppEvent::Keyboard(enter_press()),
        );
        // The command is asked off the UI thread; its answer asks for the
        // session, built off the UI thread too, which opens the tab.
        let asked_only = app.tabs.is_empty();
        let answer = crate::testing::agents::launched_in_tab(
            &app,
            crate::testing::agents::codex_profile(),
            Some("c1"),
            SESSION_TITLE,
            PathBuf::from(crate::testing::agents::PROJECT),
        );
        let building = crate::dispatch::dispatch(&mut app, answer);
        let waits_for_session = app.tabs.is_empty();
        for event in task_outputs(building) {
            if matches!(event, AppEvent::AgentSessionBuilt(_)) {
                let _ = crate::dispatch::dispatch(&mut app, event);
            }
        }

        assert!(asked_only);
        assert!(waits_for_session);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs.active_tab_title(), Some(SESSION_TITLE));
        assert_eq!(app.modes.active(), Mode::Terminal);
    }

    /// Enter that no widget took in Terminal or Containers mode never
    /// reaches Agents mode, even with a session selected there. The
    /// terminals are mocks: no agent starts.
    #[test]
    fn enter_in_another_mode_does_not_reach_agents_mode() {
        let (mut app, _terminals) = app_with_scripted_terminals();
        select_the_session(&mut app);

        for mode in [Mode::Terminal, Mode::Containers] {
            let _ = deliver(&mut app, ModesIntent::Select(mode));
            let _ = crate::dispatch::dispatch(
                &mut app,
                AppEvent::Keyboard(enter_press()),
            );
        }

        assert_eq!(app.tabs.len(), 0);
        assert_eq!(app.modes.active(), Mode::Containers);
    }

    #[test]
    fn the_save_runs_in_the_background() {
        let mut app = app();

        let save = AgentsIntent::read(
            &mut app,
            AgentsOutcome::SaveProfiles {
                saved: otty_app_agents::AgentsSetup::default(),
                create_dirs: Vec::new(),
            },
        );

        assert_eq!(save.units(), 1);
    }

    #[test]
    fn a_problem_of_the_feature_shows_a_toast() {
        let mut app = app();

        let _ = AgentsIntent::read(
            &mut app,
            AgentsOutcome::Failed(String::from(
                "Could not read the agent profiles",
            )),
        );

        assert_eq!(app.notifications.unseen_count(), 1);
        let mut ui = simulator(crate::view::view(&app));
        assert!(ui.find("Could not read the agent profiles").is_ok());
    }

    /// Owner, 2026-12-02: the toast of an account whose numbers were not
    /// found opens Agents mode on its page when pressed.
    #[test]
    fn a_problem_with_a_place_shows_a_toast_that_opens_it() {
        let mut app = app();
        let text = "Numbers not found for you@example.com";

        let _ = AgentsIntent::read(
            &mut app,
            AgentsOutcome::FailedWithPlace {
                text: String::from(text),
                place: otty_app_domain::place::AppPlace::AgentsAccount {
                    plugin: String::from("openai"),
                    account: String::from("chatgpt:made-up"),
                },
            },
        );
        let shown = simulator(crate::view::view(&app)).find(text).is_ok();
        // The first notification of a run has the id 0.
        let _ = deliver(&mut app, NotificationsIntent::Open(0));

        assert!(shown);
        assert_eq!(app.modes.active(), Mode::Agents);
    }

    /// The search field takes the keyboard when it opens, and a menu of the
    /// left panel takes it from the field.
    #[test]
    fn the_search_field_and_the_menus_move_the_keyboard_focus() {
        use crate::testing::task_outputs::{focuses_nothing, focuses_widget};

        let mut app = app();
        let _ = deliver(&mut app, ModesIntent::Select(Mode::Agents));

        let search = deliver(&mut app, AgentsIntent::ToggleProjectSearch);
        let menu = deliver(&mut app, AgentsIntent::OpenFilterMenu);

        assert!(focuses_widget(search, &otty_app_agents::PROJECT_SEARCH));
        assert!(focuses_nothing(menu));
        assert_eq!(
            app.agents.top_overlay(),
            Some(otty_app_agents::AgentsOverlay::Menu)
        );
    }
}
