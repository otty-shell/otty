//! Agents mode of the OTTY app: the profiles of the coding agents, the
//! projects their sessions ran in and, apart from them, the accounts of
//! providers, in the left panel; the sessions table of the selected project with
//! Continue, its row menu and New session, the page of a profile and
//! the All accounts and All profiles pages, in the main area; and the counts in the left side of the status bar (spec
//! Decisions 2, 3 and 6). Each account shows its limits or its money, and
//! each profile the tokens it spent and their money at API prices. Nothing links
//! a profile to an account: a profile page has no accounts, and an account
//! page no profiles (spec 2026-11-23-accounts-apart-from-profiles,
//! Decisions 1 and 3). The `+` of the Accounts section opens Add account,
//! which makes OTTY's own login with an agent's official login command in
//! a terminal tab it watches, and asks the provider part for the account
//! once the tab closes (Decision 6). The menu of such an account has Log
//! in again, which runs that login again in the same folder, and Remove,
//! which asks first and deletes only OTTY's own folder.
//!
//! What the mode shows is read when OTTY starts, with the mode away: the
//! profiles first, then the sessions, the list prices of the money at API
//! prices, the usage of the accounts and the bills together, the tokens
//! once the first read of the prices answered, and never with
//! the agent's program running, as is or in a hidden terminal. Until the
//! first read of the profiles ends the main area shows a spinner; then the
//! first profile is selected, unless the user selected something. On
//! screen, Refresh reads everything again and the accounts are read every
//! five minutes; opening the mode reads again only what is older than that
//! (spec Decision 10). What was read stays on screen until a new answer
//! takes its place, so a later read never brings the spinner back. A real failure, such as an `agents.json` that can
//! not be read, is reported once as [`AgentsOutcome::Failed`] until it goes
//! away.
//!
//! The feature reads no file and starts no program itself: it has the data
//! types of `otty-agents` and the agents the plugin parts serve, whose
//! commands it builds. It reports the reads it needs as an [`AgentsOutcome`];
//! `otty-app-agents-io` runs them and gives the answer back as an
//! [`AgentsIntent`]. Continue and New session report
//! [`AgentsOutcome::OpenTab`], and the binary opens the terminal tab;
//! Continue in a split reports [`AgentsOutcome::OpenSplit`] while Terminal
//! mode has a pane on this computer to split. Show statistics of a session
//! and the statistics button of a project open a dialog and report
//! [`AgentsOutcome::LoadSessionStats`] or
//! [`AgentsOutcome::LoadProjectStats`]; the dialog shows a spinner until
//! the answer comes. The New session dialog starts a session in any folder
//! (spec Decision 15): it opens on [`AgentsIntent::OpenNewSessionDialog`],
//! asks for the typed folder with [`AgentsOutcome::LookUpFolder`] and
//! reports [`AgentsOutcome::OpenTab`] on Start. The config folder field of
//! the profile dialog asks for its folders the same way (spec Decision
//! 17).
//!
//! # Layout
//!
//! The code is grouped by what it is about. The accounts, the profiles and
//! the sessions (with the projects made of them) each have a folder with
//! their own state, what their buttons do and their dialogs; the accounts
//! are apart from the profiles, as the mode shows them. A dialog that
//! serves more than one of them, such as Rename, sits at the top. Every
//! dialog has a folder of its own and splits the same way: what the user
//! does in it, what it holds, how it changes, what it shows and how it is
//! drawn; a dialog that holds nothing of its own has no state part. The
//! state of the whole mode keeps what was read next to what is on screen.
//! The pages and panels of the screen have their view models and views
//! apart, and the top holds what every part shares: the intents and
//! outcomes, the reducer that sends each intent on, which reads start when,
//! and the real failures.
//!
//! # Example
//!
//! Entering Agents mode reads the profiles; each profile has its sessions
//! read, the list prices are read for the money of its tokens, and its
//! tokens are counted once the prices answered.
//!
//! ```
//! use std::path::PathBuf;
//! use std::sync::Arc;
//!
//! use otty_agents::{
//!     AgentEnv, AgentId, FoundAccounts, Profile, ProfileStatus,
//! };
//! use otty_app_agents::{
//!     Agents, AgentsCtx, AgentsIntent, AgentsOutcome, LoadedPrices,
//!     LoadedProfile, LoadedProfiles, SavedProfiles,
//! };
//! use otty_app_slots::Component;
//!
//! let mut agents = Agents::new(
//!     Arc::from(Vec::new()),
//!     Arc::new(otty_agents::Registry::default()),
//!     AgentEnv::new(PathBuf::from("/home/user")),
//! );
//!
//! let entered = agents.reduce(AgentsIntent::Enter, AgentsCtx::default());
//! assert_eq!(entered, vec![AgentsOutcome::LoadProfiles]);
//!
//! // The binary read the profiles and gives the answer back.
//! let coder = Profile::default_for(
//!     AgentId::new("coder"),
//!     "Coder",
//!     PathBuf::from("/home/user/.coder"),
//! );
//! let loaded = agents.reduce(
//!     AgentsIntent::ProfilesLoaded(LoadedProfiles {
//!         profiles: vec![LoadedProfile {
//!             profile: coder.clone(),
//!             status: ProfileStatus::NotLoggedIn(None),
//!             version: Some(String::from("1.4.2")),
//!         }],
//!         hidden_profiles: Vec::new(),
//!         accounts: FoundAccounts::default(),
//!         saved: Some(SavedProfiles::default()),
//!         problem: None,
//!         time_zone: None,
//!         read_at: std::time::SystemTime::UNIX_EPOCH,
//!     }),
//!     AgentsCtx::default(),
//! );
//! assert_eq!(
//!     loaded,
//!     vec![
//!         AgentsOutcome::LoadSessions(coder.clone()),
//!         AgentsOutcome::LoadPrices { fetch_again: false },
//!     ]
//! );
//!
//! // No price source answered, say offline on a first run: the tokens
//! // are counted anyway, and again once prices arrive.
//! let priced = agents.reduce(
//!     AgentsIntent::PricesLoaded(LoadedPrices {
//!         prices: Err(Vec::new()),
//!         read_at: std::time::SystemTime::UNIX_EPOCH,
//!     }),
//!     AgentsCtx::default(),
//! );
//! assert_eq!(priced, vec![AgentsOutcome::LoadSpend(coder)]);
//! ```

mod accounts;
mod ctx;
mod event;
mod failure_text;
mod file_errors;
mod folder_field;
mod found_report;
mod freshness;
mod hiding;
mod keyring_dialog;
mod last_good;
mod menu_actions;
mod menus;
mod model;
mod need;
mod prices;
mod profiles;
mod reads;
mod real_failures;
mod reducer;
mod remove_dialog;
mod removed_plugin;
mod rename_dialog;
mod save_status;
mod saved_profiles;
mod sessions;
mod state;
#[cfg(test)]
mod testing;
mod types;
mod usage;
mod view;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

pub use accounts::add_account_dialog::AddAccountIntent;
pub use accounts::key_dialog::KeyDialogIntent;
pub use accounts::key_dialog::key_place_field::KeyPlaceChoice;
use accounts::naming::own_account_name;
use accounts::{add_account_dialog, key_dialog};
pub use ctx::AgentsCtx;
pub use event::{
    AccountAction, AgentsIntent, AgentsOutcome, ProfileAction, SessionAction,
};
pub use file_errors::{OwnFolderError, SaveError, SavedFileError};
pub use folder_field::FolderFieldIntent;
use iced::widget::Id;
use iced::{Element, Subscription};
use model::{
    LeftPanelViewModel, MainAreaViewModel, MenuViewModel, StatusBarViewModel,
};
pub use need::NeedAction;
use otty_agents::{AgentEnv, ApiPrices, Registry};
use otty_app_slots::{
    Component, MainArea, MainContent, Overlay, Overlays, StatusBar,
};
use otty_app_theme::theme::ThemeProps;
use otty_ui_kit::components::context_menu::MenuPlace;
use otty_ui_kit::components::status_bar::StatusItem;
use profiles::profile_dialog;
pub use profiles::profile_dialog::{FolderChoice, ProfileDialogIntent};
pub use rename_dialog::RenameIntent;
pub use saved_profiles::{HiddenProfile, SavedAccount, SavedProfiles};
pub use sessions::launch::{LaunchAsk, LaunchThen};
pub use sessions::new_session_dialog::NewSessionDialogIntent;
pub use sessions::project_filter::ProjectFilterChange;
use sessions::{new_session_dialog, stats_dialog};
use state::AgentsState;
pub use types::{
    AgentList, AgentReaders, CheckedOwnLogin, FolderAsker, FolderQuery,
    LoadedAccountUsage, LoadedBill, LoadedFolder, LoadedPrices, LoadedProfile,
    LoadedProfiles, LoadedProjectStats, LoadedSessionStats, LoadedSessions,
    LoadedSpend, LoadedVersion, PreparedOwnLogin, ProjectStatsFailure,
    SessionsRead, SpendCount,
};
pub use usage::{UsagePeriod, UsageTab};
use view::{left_panel, main_area, menus as menu_view, status_bar};

/// The id of the search field of the projects in the left panel; the
/// binary moves the keyboard focus to it on
/// [`AgentsOutcome::FocusProjectSearch`].
pub const PROJECT_SEARCH: Id = Id::new("agents_project_search");

/// The id of the name field of the Rename dialog; the binary moves the
/// keyboard focus to it on [`AgentsOutcome::FocusRenameField`].
pub const RENAME_FIELD: Id = rename_dialog::NAME_FIELD_ID;

/// The id of the folder field of the New session dialog; the binary moves
/// the keyboard focus to it on [`AgentsOutcome::FocusNewSessionFolder`].
pub const NEW_SESSION_FOLDER: Id = Id::new("agents_new_session_folder");

/// The id of the spinner shown while the profiles are read for the first
/// time; the tests of the binary look for it. Only with the `test-ids`
/// feature, which the test build of the binary turns on.
#[cfg(feature = "test-ids")]
pub const LOADING_SPINNER_ID: &str = view::main_area::LOADING_SPINNER_ID;

/// The id of the box around the button that opens the statistics of the
/// project; the tests of the binary press it by it. Only with the
/// `test-ids` feature.
#[cfg(feature = "test-ids")]
pub const PROJECT_STATS_BUTTON_ID: &str =
    view::project::PROJECT_STATS_BUTTON_ID;

/// The id of the config folder field of the profile dialog; the tests of
/// the binary type in it by it. Only with the `test-ids` feature.
#[cfg(feature = "test-ids")]
pub const PROFILE_CONFIG_FOLDER: Id = profile_dialog::CONFIG_FOLDER_ID;

/// The id of the box around the plus of the Projects section that opens
/// the New session dialog; the tests of the binary press it by it. Only
/// with the `test-ids` feature.
#[cfg(feature = "test-ids")]
pub const NEW_SESSION_BUTTON_ID: &str = view::NEW_SESSION_BUTTON_ID;

/// The agents feature: the profiles of the agents the plugin parts serve,
/// their sessions grouped into projects, and what is selected (spec
/// Decision 6).
///
/// # Example
///
/// ```
/// use std::path::PathBuf;
/// use std::sync::Arc;
///
/// use otty_agents::{AgentEnv, Registry};
/// use otty_app_agents::Agents;
///
/// let agents = Agents::new(
///     Arc::from(Vec::new()),
///     Arc::new(Registry::default()),
///     AgentEnv::new(PathBuf::from("/home/user")),
/// );
///
/// assert!(!agents.is_active());
/// assert!(agents.known_agents().is_empty());
/// ```
pub struct Agents {
    state: AgentsState,
}

impl Agents {
    /// Return whether Agents mode is the active mode.
    pub fn is_active(&self) -> bool {
        self.state.is_active()
    }

    /// Return whether the tab `tab_id` fixes what a profile needs, such as
    /// the install of an agent's program, or runs the login of OTTY's own
    /// login: once it closes, the profiles are read again, or the provider
    /// part is asked about the own login's folder.
    pub fn is_watching_tab(&self, tab_id: u64) -> bool {
        self.state.is_fix_tab(tab_id)
    }

    /// Return the agents OTTY knows. The binary gives them to the reads of
    /// `otty-app-agents-io`, so every read uses the same agents.
    pub fn known_agents(&self) -> &AgentList {
        self.state.agents()
    }

    /// Return the list prices the agent parts price the tokens at in a
    /// read of the tokens or of the statistics
    /// ([`AgentsOutcome::LoadSpend`], [`AgentsOutcome::LoadSessionStats`],
    /// [`AgentsOutcome::LoadProjectStats`]): the money of a profile comes
    /// from its agent part (spec 2026-11-23-accounts-apart-from-profiles,
    /// Decision 3). The same value until the prices change, and the
    /// feature then counts the tokens again.
    pub fn api_prices(&self) -> &Arc<ApiPrices> {
        self.state.api_prices()
    }

    /// Return what the agents look at in the environment: the home folder
    /// and the config folder variable of each agent. The binary gives it
    /// to the read of the profiles, and a login tab opens in its home
    /// folder, so the feature is its one owner.
    pub fn env(&self) -> &AgentEnv {
        self.state.env()
    }

    /// Return the open overlay of Agents mode on top: the profile dialog
    /// lies over the Add account dialog, that over the key dialog, that over the Rename dialog, that over the remove dialog, that over
    /// the keyring dialog, that over the statistics dialog, that over the New session dialog, that over
    /// the Found by OTTY report, and all over a menu. The overlay drawn is
    /// this one, and the binary gives it the user's input first.
    pub fn top_overlay(&self) -> Option<AgentsOverlay> {
        if self.state.dialog().is_some() {
            return Some(AgentsOverlay::ProfileDialog);
        }
        if self.state.add_account().is_some() {
            return Some(AgentsOverlay::AddAccountDialog);
        }
        if self.state.key_dialog().is_some() {
            return Some(AgentsOverlay::KeyDialog);
        }
        if self.state.rename().is_some() {
            return Some(AgentsOverlay::RenameDialog);
        }
        if self.state.removal().is_some() {
            return Some(AgentsOverlay::RemoveDialog);
        }
        if self.state.is_keyring_dialog_open() {
            return Some(AgentsOverlay::KeyringDialog);
        }
        if self.state.stats().is_some() {
            return Some(AgentsOverlay::StatsDialog);
        }
        if self.state.new_session().is_some() {
            return Some(AgentsOverlay::NewSessionDialog);
        }
        if self.state.is_found_report_open() {
            return Some(AgentsOverlay::FoundReport);
        }
        if self.state.menu().is_some() {
            return Some(AgentsOverlay::Menu);
        }

        None
    }

    /// Create the feature with the agents OTTY knows, the registry that
    /// names them and their providers (spec 2026-11-19-agent-plugins,
    /// "Links in the interface"), and the environment they look at, before
    /// anything was read. The home folder of `env` gives the folder
    /// proposed to a new profile.
    pub fn new(
        agents: AgentList,
        registry: Arc<Registry>,
        env: AgentEnv,
    ) -> Self {
        Self {
            state: AgentsState::new(agents, registry, env),
        }
    }

    /// The same feature, told the folder of the installed plugins
    /// `plugins_folder`, which holds OTTY's own login folders
    /// (`<plugin>/accounts/<id>/`): the profile dialog refuses a folder
    /// inside one, since Remove of an own login deletes it. Without it no
    /// folder is refused for that.
    pub fn with_plugins_folder(self, plugins_folder: PathBuf) -> Self {
        Self {
            state: self.state.with_plugins_folder(plugins_folder),
        }
    }

    /// Return how many of OTTY's own logins `agents.json` keeps for each
    /// plugin, by plugin id: the Remove dialog of Plugins mode says how
    /// many go with a plugin. None before `agents.json` is read.
    pub fn own_logins_by_plugin(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        let Some(saved) = self.state.saved() else {
            return counts;
        };

        for login in saved.own_logins() {
            *counts.entry(login.plugin().to_string()).or_insert(0) += 1;
        }
        counts
    }

    /// The left panel of Agents mode: the Accounts section, the Profiles
    /// section and the Projects section, sharing the panel height (spec
    /// 2026-11-19, Decision 1).
    ///
    /// It is a method of its own and not [`otty_app_slots::LeftPanel`]: that
    /// trait draws one of the stacked sections of Terminal mode, whose open
    /// state and header menus the frame keeps. Agents mode keeps both
    /// sections, their open state and their menus itself, and fills the
    /// whole left panel, like the engine tree of Containers mode.
    pub fn left_panel<'a>(
        &'a self,
        theme: ThemeProps<'a>,
    ) -> Element<'a, AgentsIntent> {
        left_panel::view(left_panel::LeftPanelProps {
            vm: LeftPanelViewModel::from_state(&self.state, SystemTime::now()),
            theme,
        })
    }
}

impl Component for Agents {
    type Intent = AgentsIntent;
    type Outcome = AgentsOutcome;
    type Ctx<'a> = AgentsCtx;

    /// Reduce an intent into state changes and outcomes. The pointer of
    /// `ctx` is kept as the place the next menu opens at, whether Terminal
    /// mode has a pane to continue a session in a split, the folder of
    /// that pane, where the New session dialog opens, and the user's shell,
    /// which the commands shown are written for.
    fn reduce(
        &mut self,
        intent: AgentsIntent,
        ctx: AgentsCtx,
    ) -> Vec<AgentsOutcome> {
        self.state
            .set_pointer(MenuPlace::new(ctx.cursor, ctx.screen_size));
        self.state.set_has_local_pane(ctx.has_local_pane);
        self.state.set_local_folder(ctx.local_folder);
        self.state.set_shell(ctx.shell);

        reducer::reduce(&mut self.state, intent)
    }

    /// The timer of the accounts while Agents mode is active, none while it
    /// is away; the reads themselves are I/O, so `otty-app-agents-io` runs
    /// them.
    fn subscription(&self) -> Subscription<AgentsIntent> {
        if !self.state.is_active() {
            return Subscription::none();
        }

        iced::time::every(freshness::READ_PERIOD)
            .map(|_| AgentsIntent::LimitsTick)
    }
}

impl MainArea for Agents {
    type Screen = AgentsScreen;

    /// A screen: the page of the selected project, whose sessions table
    /// scrolls down on its own, the page of a profile, the page of an
    /// account, the All accounts or All profiles page, or a card; the ages
    /// count up to the current time. Every screen keeps the minimum width
    /// and scrolls sideways below it (issue 38).
    fn main_area<'a>(
        &'a self,
        theme: ThemeProps<'a>,
    ) -> MainContent<'a, AgentsIntent, AgentsScreen> {
        let vm = MainAreaViewModel::from_state(&self.state, SystemTime::now());
        let id = match &vm {
            MainAreaViewModel::NoAgentPart => AgentsScreen::NoAgentPart,
            MainAreaViewModel::Loading => AgentsScreen::Loading,
            MainAreaViewModel::NoAgent => AgentsScreen::NoAgent,
            MainAreaViewModel::Start => AgentsScreen::Start,
            MainAreaViewModel::Project(project) => {
                AgentsScreen::Project(project.info.path.clone())
            },
            MainAreaViewModel::Profile(page) => {
                AgentsScreen::Profile(page.name.clone())
            },
            MainAreaViewModel::Account(page) => AgentsScreen::Account(
                own_account_name(self.state.registry(), &page.account),
            ),
            MainAreaViewModel::AllAccounts(_) => AgentsScreen::AllAccounts,
            MainAreaViewModel::AllProfiles(_) => AgentsScreen::AllProfiles,
        };
        let has_table = matches!(vm, MainAreaViewModel::Project(_));

        let content = main_area::view(vm, theme.theme.ui());
        if has_table {
            return MainContent::TableScreen { id, content };
        }

        MainContent::Screen { id, content }
    }
}

impl Overlays for Agents {
    /// The overlay on top ([`Agents::top_overlay`]): a dialog lies over
    /// the whole window, and a menu at the pointer in the main area.
    fn overlay<'a>(
        &'a self,
        theme: ThemeProps<'a>,
    ) -> Option<Overlay<'a, AgentsIntent>> {
        match self.top_overlay()? {
            AgentsOverlay::ProfileDialog => {
                let vm = profile_dialog::ProfileDialogViewModel::from_state(
                    &self.state,
                )?;
                let dialog =
                    profile_dialog::view(profile_dialog::ProfileDialogProps {
                        vm,
                        theme,
                    });

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::AddAccountDialog => {
                let vm =
                    add_account_dialog::AddAccountDialogViewModel::from_state(
                        &self.state,
                    )?;
                let dialog = add_account_dialog::view(
                    add_account_dialog::AddAccountDialogProps { vm, theme },
                );

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::KeyDialog => {
                let vm =
                    key_dialog::KeyDialogViewModel::from_state(&self.state)?;
                let dialog =
                    key_dialog::view(key_dialog::KeyDialogProps { vm, theme });

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::RenameDialog => {
                let vm = rename_dialog::RenameDialogViewModel::from_state(
                    &self.state,
                )?;
                let dialog =
                    rename_dialog::view(rename_dialog::RenameDialogProps {
                        vm,
                        theme,
                    });

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::RemoveDialog => {
                let vm = remove_dialog::RemoveDialogViewModel::from_state(
                    &self.state,
                )?;
                let dialog =
                    remove_dialog::view(remove_dialog::RemoveDialogProps {
                        vm,
                        theme,
                    });

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::KeyringDialog => {
                let vm = keyring_dialog::KeyringDialogViewModel::from_state(
                    &self.state,
                )?;
                let dialog =
                    keyring_dialog::view(keyring_dialog::KeyringDialogProps {
                        vm,
                        theme,
                    });

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::StatsDialog => {
                let vm = stats_dialog::StatsDialogViewModel::from_state(
                    &self.state,
                    SystemTime::now(),
                )?;
                let dialog =
                    stats_dialog::view(stats_dialog::StatsDialogProps {
                        vm,
                        theme,
                    });

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::NewSessionDialog => {
                let vm =
                    new_session_dialog::NewSessionDialogViewModel::from_state(
                        &self.state,
                    )?;
                let dialog = new_session_dialog::view(
                    new_session_dialog::NewSessionDialogProps { vm, theme },
                );

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::FoundReport => {
                let vm = found_report::FoundReportViewModel::from_state(
                    &self.state,
                )?;
                let dialog =
                    found_report::view(found_report::FoundReportProps {
                        vm,
                        theme,
                    });

                Some(Overlay::dialog(dialog))
            },
            AgentsOverlay::Menu => {
                let vm = MenuViewModel::from_state(&self.state)?;
                let menu = menu_view::view(menu_view::MenuProps { vm, theme });

                Some(Overlay::menu(menu))
            },
        }
    }
}

impl StatusBar for Agents {
    /// The counts of the projects and their sessions, or that the profiles
    /// are read.
    fn status_bar(&self) -> Vec<StatusItem<AgentsIntent>> {
        status_bar::items(&StatusBarViewModel::from_state(&self.state))
    }
}

/// An overlay of Agents mode: a dialog or a menu that lies over the window
/// and takes the user's input first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentsOverlay {
    /// The dialog that adds or edits a profile.
    ProfileDialog,
    /// The dialog that adds an account by OTTY's own login.
    AddAccountDialog,
    /// The dialog of a key a plugin part asks for.
    KeyDialog,
    /// The dialog that names an account or a profile.
    RenameDialog,
    /// The dialog that asks before a profile is removed.
    RemoveDialog,
    /// The dialog that asks to allow the read of the system keyring.
    KeyringDialog,
    /// The statistics dialog of a session or a project.
    StatsDialog,
    /// The New session dialog.
    NewSessionDialog,
    /// The Found by OTTY report of the first start.
    FoundReport,
    /// A menu: the funnel menu of the projects, the profiles of New
    /// session, the menu of a session, of a profile or of an account, or
    /// the "⋯" of All accounts or All profiles.
    Menu,
}

/// Which screen fills the main area of Agents mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentsScreen {
    /// The card that says no agent part of a plugin is on.
    NoAgentPart,
    /// The card while the profiles are read for the first time.
    Loading,
    /// The card that says no agent was found.
    NoAgent,
    /// The card that says what the mode is for.
    Start,
    /// The page of the project in this folder, the home folder written as
    /// `~`.
    Project(String),
    /// The page of the profile with this name.
    Profile(String),
    /// The page of the account with this name: its provider and its
    /// login, such as "OpenAI (you@example.com)".
    Account(String),
    /// Every account and what the accounts need from the user.
    AllAccounts,
    /// Every profile and what the profiles need from the user.
    AllProfiles,
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced_test::simulator;
    use otty_app_i18n::{self as i18n, Key};
    use otty_app_theme::theme::AppTheme;

    use super::*;
    use crate::saved_profiles::SavedProfiles;
    use crate::testing::{
        agents, claude, connected, env, profiles_loaded, profiles_loaded_from,
        session, sessions_loaded,
    };

    fn agents_with_a_project() -> Agents {
        let mut feature =
            Agents::new(agents(), crate::testing::registry(), env());
        for intent in [
            AgentsIntent::Enter,
            profiles_loaded_from(
                &[(claude(), connected())],
                SavedProfiles::default().with_found_report_shown(),
            ),
            sessions_loaded(&claude(), vec![session("c1", "/work/otty", 1)]),
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
        ] {
            let _ = feature.reduce(intent, AgentsCtx::default());
        }

        feature
    }

    /// Issue 13 of spec 2026-11-23-accounts-apart-from-profiles: Plugins
    /// mode is told how many own logins each plugin made, from
    /// `agents.json`, none before it is read.
    #[test]
    fn the_own_logins_are_counted_by_plugin() {
        let login = |id: &str, plugin: &str| {
            otty_agents::OwnLogin::new(
                id,
                plugin,
                otty_agents::ProviderId::new(plugin),
                otty_agents::AgentId::new("coder"),
            )
        };
        let saved = SavedProfiles::default()
            .with_own_login(login("a1", "openai"))
            .with_own_login(login("b2", "anthropic"))
            .with_own_login(login("c3", "openai"));
        let mut feature =
            Agents::new(agents(), crate::testing::registry(), env());
        let unread = feature.own_logins_by_plugin();

        for intent in [
            AgentsIntent::Enter,
            profiles_loaded_from(&[(claude(), connected())], saved),
        ] {
            let _ = feature.reduce(intent, AgentsCtx::default());
        }

        assert!(unread.is_empty());
        assert_eq!(
            feature.own_logins_by_plugin(),
            BTreeMap::from([
                (String::from("anthropic"), 1),
                (String::from("openai"), 2),
            ])
        );
    }

    #[test]
    fn the_feature_is_active_only_in_agents_mode() {
        let mut feature =
            Agents::new(agents(), crate::testing::registry(), env());

        let _ = feature.reduce(AgentsIntent::Enter, AgentsCtx::default());
        assert!(feature.is_active());
        let _ = feature.reduce(AgentsIntent::Leave, AgentsCtx::default());
        assert!(!feature.is_active());
    }

    #[test]
    fn the_limits_timer_runs_only_in_agents_mode() {
        let mut feature =
            Agents::new(agents(), crate::testing::registry(), env());
        let before = feature.subscription().units();

        let _ = feature.reduce(AgentsIntent::Enter, AgentsCtx::default());
        let active = feature.subscription().units();
        let _ = feature.reduce(AgentsIntent::Leave, AgentsCtx::default());

        assert_eq!(before, 0);
        assert_eq!(active, 1);
        assert_eq!(feature.subscription().units(), 0);
    }

    /// Issue 38: the page of a project is a screen as every other page:
    /// it keeps the minimum width and scrolls sideways below it, while its
    /// sessions table, with a fixed header over rows that scroll, scrolls
    /// down on its own.
    #[test]
    fn the_page_of_a_project_is_a_screen_whose_table_scrolls_on_its_own() {
        let feature = agents_with_a_project();
        let theme = AppTheme::default();

        let content = feature.main_area(ThemeProps::new(&theme));

        let MainContent::TableScreen { id, content } = content else {
            panic!("the project page is a screen with a table");
        };
        assert_eq!(id, AgentsScreen::Project(String::from("/work/otty")));
        let mut ui = simulator(content);
        ui.find("Title of c1").expect("the session should show");
    }

    /// Issue 38: in a main area narrower than a screen's minimum the
    /// project page keeps the minimum width, as every other screen does:
    /// its title row ends at the same place as in the smallest main area.
    #[test]
    fn in_a_narrow_main_area_the_project_page_keeps_the_minimum_width() {
        let feature = agents_with_a_project();
        let theme = AppTheme::default();
        let updated_x = |width: f32| {
            let content = feature
                .main_area(ThemeProps::new(&theme))
                .into_element(ThemeProps::new(&theme));
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(width, 600.0),
                content,
            );
            ui.find(i18n::t(Key::AgentsColumnUpdated))
                .expect("the column shows")
                .bounds()
                .x
        };

        let smallest = updated_x(otty_ui_kit::size::SCREEN_MIN);
        let narrow = updated_x(320.0);

        assert!((narrow - smallest).abs() < 0.5, "{narrow} vs {smallest}");
    }

    /// Followup 01 of spec 2026-11-27-agents-review-followups: the feature
    /// runs no plugin; it asks for the command of the split, which the io
    /// crate answers off the UI thread.
    #[test]
    fn continue_in_a_split_splits_the_pane_the_ctx_tells_of() {
        let mut feature = agents_with_a_project();
        let with_pane = AgentsCtx {
            has_local_pane: true,
            ..AgentsCtx::default()
        };
        let _ =
            feature.reduce(AgentsIntent::OpenSessionMenu(0), with_pane.clone());

        let outcomes = feature.reduce(
            AgentsIntent::SessionMenu(SessionAction::ContinueInSplit),
            with_pane,
        );

        assert!(matches!(
            outcomes.as_slice(),
            [AgentsOutcome::Launch(LaunchAsk {
                then: LaunchThen::Split { folder },
                ..
            })] if folder == &PathBuf::from("/work/otty")
        ));
    }

    #[test]
    fn the_profile_dialog_and_the_remove_dialog_are_dialogs_over_the_window() {
        let mut feature = agents_with_a_project();
        let theme = AppTheme::default();
        let closed = feature.overlay(ThemeProps::new(&theme)).is_none();

        let _ =
            feature.reduce(AgentsIntent::OpenAddProfile, AgentsCtx::default());
        let add = feature
            .overlay(ThemeProps::new(&theme))
            .map(|open| open.kind());
        let on_top = feature.top_overlay();
        let _ = feature.reduce(
            AgentsIntent::Dialog(ProfileDialogIntent::Cancelled),
            AgentsCtx::default(),
        );
        let _ = feature.reduce(
            AgentsIntent::RemoveProfile(claude()),
            AgentsCtx::default(),
        );

        assert!(closed);
        assert_eq!(add, Some(otty_app_slots::OverlayKind::Dialog));
        assert_eq!(on_top, Some(AgentsOverlay::ProfileDialog));
        assert_eq!(feature.top_overlay(), None, "a default profile stays");
    }

    /// A dialog lies over a menu, and the profile dialog over the New
    /// session dialog: the one on top is drawn and takes the input.
    #[test]
    fn the_top_overlay_is_the_dialog_over_the_menu() {
        let mut feature = agents_with_a_project();
        let none = feature.top_overlay();

        let _ =
            feature.reduce(AgentsIntent::OpenFilterMenu, AgentsCtx::default());
        let menu = feature.top_overlay();
        let _ = feature.reduce(
            AgentsIntent::OpenNewSessionDialog(None),
            AgentsCtx::default(),
        );
        let new_session = feature.top_overlay();
        let _ =
            feature.reduce(AgentsIntent::OpenAddProfile, AgentsCtx::default());
        let profile = feature.top_overlay();

        assert_eq!(none, None);
        assert_eq!(menu, Some(AgentsOverlay::Menu));
        assert_eq!(new_session, Some(AgentsOverlay::NewSessionDialog));
        assert_eq!(profile, Some(AgentsOverlay::ProfileDialog));
    }

    /// Owner, issue 36: with no folder given, the New session dialog opens
    /// on the folder of the focused terminal tab, which the ctx tells of.
    #[test]
    fn the_new_session_dialog_opens_on_the_folder_the_ctx_tells_of() {
        let mut feature = agents_with_a_project();
        let theme = AppTheme::default();
        let ctx = AgentsCtx {
            local_folder: Some(PathBuf::from("/work/otty")),
            ..AgentsCtx::default()
        };

        let outcomes =
            feature.reduce(AgentsIntent::OpenNewSessionDialog(None), ctx);

        assert_eq!(
            feature.top_overlay(),
            Some(AgentsOverlay::NewSessionDialog)
        );
        assert_eq!(
            feature.state.new_session().map(|dialog| dialog.text()),
            Some("/work/otty")
        );
        assert!(outcomes.contains(&AgentsOutcome::FocusNewSessionFolder));
        let overlay = feature
            .overlay(ThemeProps::new(&theme))
            .expect("the dialog is open");
        assert_eq!(overlay.kind(), otty_app_slots::OverlayKind::Dialog);
        let mut ui = simulator(overlay.into_content());
        ui.find(i18n::t(Key::AgentsFieldFolder))
            .expect("the folder field should show");
    }

    /// Spec Decision 2: the first start shows Found by OTTY over the
    /// mode, a dialog under the other dialogs.
    #[test]
    fn the_first_start_shows_the_found_report_as_a_dialog() {
        let mut feature =
            Agents::new(agents(), crate::testing::registry(), env());
        let theme = AppTheme::default();
        let _ = feature.reduce(AgentsIntent::Enter, AgentsCtx::default());
        let _ = feature.reduce(
            profiles_loaded(&[(claude(), connected())]),
            AgentsCtx::default(),
        );

        let on_top = feature.top_overlay();
        {
            let overlay = feature
                .overlay(ThemeProps::new(&theme))
                .expect("the report is open");
            assert_eq!(overlay.kind(), otty_app_slots::OverlayKind::Dialog);
            let mut ui = simulator(overlay.into_content());
            ui.find(i18n::t(Key::AgentsFoundTitle))
                .expect("the title should show");
        }
        let _ =
            feature.reduce(AgentsIntent::OpenAddProfile, AgentsCtx::default());

        assert_eq!(on_top, Some(AgentsOverlay::FoundReport));
        assert_eq!(feature.top_overlay(), Some(AgentsOverlay::ProfileDialog));
    }

    #[test]
    fn the_add_dialog_shows_its_fields() {
        let mut feature = agents_with_a_project();
        let theme = AppTheme::default();
        let _ =
            feature.reduce(AgentsIntent::OpenAddProfile, AgentsCtx::default());

        let overlay = feature
            .overlay(ThemeProps::new(&theme))
            .expect("the dialog is open");
        let mut ui = simulator(overlay.into_content());

        ui.find(i18n::t(Key::AgentsAddProfile))
            .expect("the title should show");
        ui.find(i18n::t(Key::AgentsFolderCreate))
            .expect("the folder choices should show");
        ui.find(i18n::t(Key::AgentsCreateFolderHint))
            .expect("the hint of a new folder should show");
    }

    #[test]
    fn a_selected_profile_fills_the_main_area() {
        let mut feature = agents_with_a_project();
        let _ = feature.reduce(
            AgentsIntent::SelectProfile(claude()),
            AgentsCtx::default(),
        );
        let theme = AppTheme::default();

        let content = feature.main_area(ThemeProps::new(&theme));

        assert!(matches!(
            content,
            MainContent::Screen { id: AgentsScreen::Profile(name), .. }
                if name == "Claude Code"
        ));
    }

    #[test]
    fn before_the_first_read_the_main_area_is_the_loading_card() {
        let feature = Agents::new(agents(), crate::testing::registry(), env());
        let theme = AppTheme::default();

        let content = feature.main_area(ThemeProps::new(&theme));

        assert!(matches!(
            content,
            MainContent::Screen {
                id: AgentsScreen::Loading,
                ..
            }
        ));
    }

    #[test]
    fn the_left_panel_and_the_status_bar_show_the_project() {
        let feature = agents_with_a_project();
        let theme = AppTheme::default();

        let mut ui = simulator(feature.left_panel(ThemeProps::new(&theme)));
        ui.find("otty").expect("the project should show");
        ui.find("Claude Code").expect("the profile should show");

        let items = feature.status_bar();
        assert_eq!(items.len(), 2);
        let mut bar =
            otty_ui_kit::components::status_bar::StatusBar::new(theme.ui());
        for item in items {
            bar = bar.left(item);
        }
        let mut ui = simulator(bar);
        ui.find(i18n::t(Key::AgentsStatusOneProject))
            .expect("the project count should show");
    }

    #[test]
    fn an_open_menu_is_a_menu_overlay_at_the_pointer() {
        let mut feature = agents_with_a_project();
        let theme = AppTheme::default();
        let ctx = AgentsCtx {
            cursor: iced::Point::new(100.0, 200.0),
            screen_size: iced::Size::new(1000.0, 700.0),
            has_local_pane: false,
            local_folder: None,
            shell: String::new(),
        };
        let _ = feature.reduce(AgentsIntent::ToggleProjectSearch, ctx.clone());

        let opened = feature.reduce(AgentsIntent::OpenFilterMenu, ctx);

        assert_eq!(opened, vec![AgentsOutcome::MenuOpened]);
        assert_eq!(feature.top_overlay(), Some(AgentsOverlay::Menu));
        let overlay = feature
            .overlay(ThemeProps::new(&theme))
            .expect("the menu is open");
        assert_eq!(overlay.kind(), otty_app_slots::OverlayKind::Menu);
        let mut ui = simulator(overlay.into_content());
        ui.find(i18n::t(Key::AgentsFilterAllAgents))
            .expect("the menu should list the agents");
    }
}
