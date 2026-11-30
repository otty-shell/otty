use std::path::PathBuf;

use otty_agents::{
    Account, AgentCommand, AgentId, GivenKey, LaunchError, OwnLogin, Profile,
    ProviderId, SessionId,
};
use otty_app_domain::mode::Mode;
use otty_app_domain::place::AppPlace;
use otty_app_domain::plugins::{PluginNotes, PluginsPlace};
use otty_app_domain::web_page::{PageOpenError, WebPage};
use otty_ui_kit::components::tag_search::TagSearchAction;

use crate::accounts::add_account_dialog::AddAccountIntent;
use crate::accounts::key_dialog::KeyDialogIntent;
use crate::file_errors::{OwnFolderError, SaveError};
use crate::need::NeedAction;
use crate::profiles::profile_dialog::ProfileDialogIntent;
use crate::rename_dialog::RenameIntent;
use crate::saved_profiles::SavedProfiles;
use crate::sessions::launch::LaunchAsk;
use crate::sessions::new_session_dialog::NewSessionDialogIntent;
use crate::sessions::project_filter::ProjectFilterChange;
use crate::types::{
    AgentReaders, CheckedOwnLogin, FolderQuery, LoadedAccountUsage, LoadedBill,
    LoadedFolder, LoadedPrices, LoadedProfiles, LoadedProjectStats,
    LoadedSessionStats, LoadedSessions, LoadedSpend, LoadedVersion,
    PreparedOwnLogin,
};
use crate::usage::{UsagePeriod, UsageTab};

/// What the agents feature is asked to do: a press in its views, or the
/// answer of a read the binary ran for it.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentsIntent {
    /// The active mode changed: Agents mode enters, any other mode leaves
    /// it.
    ModeChanged(Mode),
    /// The agent answered [`AgentsOutcome::Launch`]: the command, or why
    /// nothing starts.
    Launched {
        /// What was asked.
        ask: LaunchAsk,
        /// The command, or why nothing starts.
        launched: Result<AgentCommand, LaunchError>,
    },
    /// OTTY started: read what Agents mode shows while the mode is not on
    /// screen, the profiles first, then the other kinds together (spec
    /// Decision 10).
    LoadInBackground,
    /// Agents mode became active: read again what is older than the period
    /// of its timer, or the profiles and everything else when they are.
    Enter,
    /// Another mode became active.
    Leave,
    /// Read the profiles and their sessions again (the Refresh button).
    Refresh,
    /// The installed plugins changed: read with these agents and this
    /// registry from now on, and read the profiles again.
    ReadersChanged(AgentReaders),
    /// OTTY started and loads the installed plugins in the background:
    /// until [`AgentsIntent::ReadersChanged`] the mode shows that it looks
    /// for agents, not that there are none.
    PluginsLoading,
    /// What the mode shows of the installed plugins changed: the parts
    /// that are off and the updates that wait.
    PluginNotesChanged(PluginNotes),
    /// "Read by" of a page was pressed: open Plugins mode at this
    /// plugin.
    OpenPlugin(String),
    /// Manage plugins… of the card with no agent part was pressed: open
    /// Plugins mode with nothing selected.
    OpenPluginsPage,
    /// The profiles were read.
    ProfilesLoaded(LoadedProfiles),
    /// The read of the profiles stopped before it answered: the profiles
    /// shown stay and the user is told why.
    ProfilesReadStopped,
    /// The sessions of one profile were read.
    SessionsLoaded(LoadedSessions),
    /// The program of an agent told its version.
    VersionLoaded(LoadedVersion),
    /// Allow of the keyring dialog was pressed: the plugin parts may read
    /// the entries of the system keyring they declare from now on.
    AllowKeyring,
    /// Not now of the keyring dialog, or Esc, was pressed: nothing is read.
    KeyringNotNow,
    /// The tokens one profile spent were counted.
    SpendLoaded(LoadedSpend),
    /// The bill of one organization was read.
    BillLoaded(LoadedBill),
    /// The list prices of the money at API prices were read.
    PricesLoaded(LoadedPrices),
    /// The usage of one account was read: its money left, the limit
    /// of its key or the limits of its subscription.
    AccountUsageLoaded(LoadedAccountUsage),
    /// Five minutes passed while Agents mode is on screen: read the
    /// usage of the accounts and the bills of the organizations again.
    LimitsTick,
    /// A project of the left panel was pressed: show its sessions.
    SelectProject(PathBuf),
    /// The user did something in the search over the sessions table of the
    /// selected project.
    SessionSearch(TagSearchAction),
    /// The title of the column at this position of the sessions table was
    /// pressed.
    SortSessions(usize),
    /// The session at this position of the shown (searched and sorted)
    /// sessions table was pressed: select it.
    SelectSession(usize),
    /// The session at this position of the shown sessions table was
    /// double-pressed: select it and continue it in a terminal tab.
    OpenSession(usize),
    /// Enter was pressed and no widget took it: continue the selected
    /// session of the project on screen in a terminal tab.
    ContinueSelected,
    /// The session at this position of the shown sessions table was
    /// right-pressed, or its "⋯" was pressed: select it and open its menu
    /// at the pointer.
    OpenSessionMenu(usize),
    /// An item of the menu of a session was pressed.
    SessionMenu(SessionAction),
    /// The profile link of the session at this position of the shown
    /// sessions table was pressed: open the page of its profile.
    OpenSessionProfile(usize),
    /// The button of the title row that opens the project folder in a
    /// terminal tab was pressed.
    OpenProjectFolder,
    /// The button of the title row that opens the statistics of the
    /// selected project was pressed.
    ShowProjectStats,
    /// The statistics of one session were read.
    SessionStatsLoaded(LoadedSessionStats),
    /// The statistics of one project were read.
    ProjectStatsLoaded(LoadedProjectStats),
    /// Close of the statistics dialog, its cross or Esc was pressed.
    CloseStats,
    /// The plus of New session was pressed: start a session in the
    /// selected project with the only profile that can, or open the list
    /// of the profiles at the pointer when several can.
    NewSession,
    /// A profile was chosen for the new session.
    NewSessionWith(Profile),
    /// The "+" of the Projects section, New agent session in this folder
    /// of the command palette or New agent session here of Files was
    /// pressed: open the New session dialog in this folder; with none, in
    /// the folder of the focused terminal tab on this computer
    /// ([`AgentsCtx::local_folder`](crate::AgentsCtx)), else the home
    /// folder.
    OpenNewSessionDialog(Option<PathBuf>),
    /// The New session dialog was used.
    NewSessionDialog(NewSessionDialogIntent),
    /// The folder typed in a folder field with suggestions was looked up:
    /// the New session dialog or the profile dialog, as its query names.
    FolderLookedUp(LoadedFolder),
    /// A profile of the left panel or of the All profiles table was
    /// pressed: show its page.
    SelectProfile(Profile),
    /// All accounts of the left panel was pressed: show every account and
    /// what the accounts need from the user.
    SelectAllAccounts,
    /// All profiles of the left panel was pressed: show every profile and
    /// what the profiles need from the user.
    SelectAllProfiles,
    /// An account of the left panel or of the All accounts table was
    /// pressed: show its page.
    SelectAccount(Account),
    /// A notification with a place was pressed: show the page of that
    /// profile or account, while it is listed (issue 01 of spec
    /// 2026-11-25-agents-review).
    OpenPlace(AppPlace),
    /// Log in of a profile was pressed, in its menu or in its need: the
    /// agent logs in in a terminal tab.
    LogIn(Profile),
    /// The "⋯" of a profile's page was pressed, or its row in the left
    /// panel or in the All profiles table right-pressed: open its menu at
    /// the pointer (spec 2026-11-19, Decision 7). What is shown stays.
    OpenProfileMenu(Profile),
    /// An item of the menu of a profile was pressed: it acts on the
    /// profile of the open menu.
    ProfileMenu(ProfileAction),
    /// The "⋯" of an account's page was pressed, or its row in the left
    /// panel or in the All accounts table right-pressed: open its menu at
    /// the pointer. What is shown stays.
    OpenAccountMenu(Account),
    /// An item of the menu of an account was pressed: it acts on the
    /// account of the open menu.
    AccountMenu(AccountAction),
    /// The "⋯" of the All accounts page was pressed: open its menu, Show
    /// hidden accounts and Show Found by OTTY, at the pointer.
    OpenAllAccountsMenu,
    /// The "⋯" of the All profiles page was pressed: open its menu, Show
    /// hidden profiles, at the pointer.
    OpenAllProfilesMenu,
    /// Show hidden accounts (`true`) or Hide hidden accounts (`false`):
    /// the hidden accounts join the lists, marked hidden, or leave them.
    ShowHiddenAccounts(bool),
    /// Show hidden profiles (`true`) or Hide hidden profiles (`false`).
    ShowHiddenProfiles(bool),
    /// Show Found by OTTY of the All accounts menu: open the report again.
    ShowFoundReport,
    /// The Rename dialog of an account or a profile was used.
    Rename(RenameIntent),
    /// The browser was asked to open a page; the error is why it could
    /// not be started.
    PageOpened(Result<(), PageOpenError>),
    /// Remove of an added profile was pressed: ask first.
    RemoveProfile(Profile),
    /// The removal was confirmed.
    RemoveConfirmed,
    /// The removal was cancelled.
    RemoveCancelled,
    /// The `+` of the Profiles section was pressed: open the profile
    /// dialog to add one.
    OpenAddProfile,
    /// The dialog of a key a plugin part asks for was used.
    KeyDialog(KeyDialogIntent),
    /// The `+` of the Accounts section was pressed: open the Add account
    /// dialog (spec 2026-11-23-accounts-apart-from-profiles, Decision 6).
    OpenAddAccount,
    /// The Add account dialog was used.
    AddAccount(AddAccountIntent),
    /// The provider part picked in Add account gave the login command of
    /// a new own login, or why it could not.
    OwnLoginPrepared(PreparedOwnLogin),
    /// The folder of `login` was made, or why it could not be.
    OwnLoginFolderMade {
        /// The own login whose folder was asked for.
        login: OwnLogin,
        /// Whether the folder was made.
        made: Result<(), OwnFolderError>,
    },
    /// The tab of [`AgentsOutcome::OpenLoginTab`] opened as the tab
    /// `tab_id`: once it closes, OTTY asks for the accounts of `login`.
    LoginTabOpened {
        /// The id of the tab.
        tab_id: u64,
        /// The own login that logs in there.
        login: OwnLogin,
    },
    /// The provider part was asked for the accounts in the folder of an
    /// own login whose tab closed.
    OwnLoginChecked(CheckedOwnLogin),
    /// The folder of an own login with no account was removed, or why it
    /// could not be.
    OwnLoginFolderRemoved(Result<(), OwnFolderError>),
    /// Log in again of the header of an account's page was pressed: run
    /// the login of its own login again in the same folder (issue 09 of
    /// spec 2026-11-23-accounts-apart-from-profiles).
    LogInAgain(Account),
    /// The provider part of an own login gave the agent's login command
    /// for its folder for Log in again, or why it could not.
    LogInAgainPrepared(PreparedOwnLogin),
    /// The plugin with this id was removed in Plugins mode, and its own
    /// login folders with it: everything the saved profiles keep for it
    /// leaves, its accounts with the keys the user gave them, its own
    /// logins and its keyring allowance, and it may not read the keyring
    /// any more (issue 13 of spec 2026-11-23-accounts-apart-from-profiles;
    /// issue 07 of spec 2026-11-25-agents-review).
    PluginRemoved(String),
    /// Edit of a profile's menu was pressed: open the profile dialog with
    /// it.
    EditProfile(Profile),
    /// The profile dialog was used.
    Dialog(ProfileDialogIntent),
    /// The saved profiles were written, or why it was not.
    ProfilesSaved(Result<(), SaveError>),
    /// Done, the cross or Esc of the Found by OTTY report: close it and
    /// remember in the saved profiles that it was shown.
    CloseFoundReport,
    /// The button of a need in the Found by OTTY report was pressed: close
    /// the report and do what the need asks.
    FoundReportNeed(NeedAction),
    /// The button of a need on the All accounts or All profiles page was
    /// pressed: do what the need asks.
    FixNeed(NeedAction),
    /// The tab of [`AgentsOutcome::OpenFixTab`] opened as the tab with this
    /// id: once it closes, the profiles are read again.
    FixTabOpened(u64),
    /// The tab with this id closed.
    TabClosed(u64),
    /// The title of the Accounts section of the left panel was pressed:
    /// open or close the section.
    ToggleAccountsSection,
    /// The title of the Profiles section of the left panel was pressed:
    /// open or close the section.
    ToggleProfilesSection,
    /// The title of the Projects section of the left panel was pressed:
    /// open or close the section.
    ToggleProjectsSection,
    /// The period drop-down of the usage block was pressed: open its menu
    /// at the pointer, or in a statistics popup its list under it. The
    /// usage intents act on the block of the popup while one is open.
    OpenPeriodMenu,
    /// A period of its menu was picked: the usage block looks back over it.
    PickPeriod(UsagePeriod),
    /// A tab of the usage block was pressed: its table lists the projects,
    /// the profiles or the models.
    ShowUsageTab(UsageTab),
    /// A row of the table of the usage block was pressed, by its key (the
    /// folder on By project, else its name): light its part of every bar,
    /// or stop when it was lit.
    PickUsageRow(String),
    /// The pointer moved over a row of the table of the usage block, by
    /// its key, or off the rows: light that row's part of every bar.
    HoverUsageRow(Option<String>),
    /// The search button of the Projects section was pressed: open the
    /// search field under the header, or close it.
    ToggleProjectSearch,
    /// The text of the search field changed.
    ProjectSearchChanged(String),
    /// Esc in the search field or its cross: clear the text, or close the
    /// field when it has none.
    ProjectSearchCleared,
    /// Enter in the search field: select the first project the filtered
    /// list shows, whose folder this is; `None` when the list shows none.
    ProjectSearchSubmitted(Option<PathBuf>),
    /// The funnel next to the search field was pressed: open its menu at
    /// the pointer.
    OpenFilterMenu,
    /// A choice of the funnel menu, or the cross of a chip.
    ProjectFilter(ProjectFilterChange),
    /// The chevron of New session was pressed: open the list of the
    /// profiles a session can start with, at the pointer.
    OpenNewSessionMenu,
    /// A press away from the open menu, or Esc: close it.
    CloseMenu,
}

impl AgentsIntent {
    /// Whether the intent opens a menu of the mode: a "⋯" of a session, a
    /// profile, an account, All accounts or All profiles, the period
    /// drop-down, the funnel of the projects or the chevron of New session.
    /// Under another open menu one press on it closes that menu and opens
    /// this one.
    ///
    /// # Examples
    ///
    /// ```
    /// use otty_app_agents::AgentsIntent;
    ///
    /// assert!(AgentsIntent::OpenFilterMenu.opens_menu());
    /// assert!(!AgentsIntent::CloseMenu.opens_menu());
    /// ```
    pub fn opens_menu(&self) -> bool {
        matches!(
            self,
            AgentsIntent::OpenSessionMenu(_)
                | AgentsIntent::OpenProfileMenu(_)
                | AgentsIntent::OpenAccountMenu(_)
                | AgentsIntent::OpenAllAccountsMenu
                | AgentsIntent::OpenAllProfilesMenu
                | AgentsIntent::OpenPeriodMenu
                | AgentsIntent::OpenFilterMenu
                | AgentsIntent::OpenNewSessionMenu
        )
    }
}

/// What the agents feature reports to the binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentsOutcome {
    /// Read the saved profiles, find the profiles and check each one; answer
    /// [`AgentsIntent::ProfilesLoaded`], or
    /// [`AgentsIntent::ProfilesReadStopped`] when the read stops before it
    /// answers.
    LoadProfiles,
    /// Read the sessions of this profile; answer
    /// [`AgentsIntent::SessionsLoaded`].
    LoadSessions(Profile),
    /// Ask the program of this agent for its version (`--version`), for
    /// its profiles whose session files name none. Only while Agents mode
    /// is on screen, once per agent in a run. Answer
    /// [`AgentsIntent::VersionLoaded`].
    LoadVersion(AgentId),
    /// Let the parts of the plugins with these ids read the entries of the
    /// system keyring they declare, which the user allowed, in place of
    /// the plugins let before; every other plugin is refused. The system
    /// may ask the user to unlock the keyring, so more plugins are let only
    /// once Agents mode is on screen; a removed plugin is taken off at
    /// once. No answer: the next profiles read finds the keys there.
    AllowPluginKeyring(Vec<String>),
    /// Count the tokens this profile spent; answer
    /// [`AgentsIntent::SpendLoaded`].
    LoadSpend(Profile),
    /// Read the bill of `organization` through the provider part that
    /// found it, in the folders it was found in, with the keys the user
    /// gave for it; answer [`AgentsIntent::BillLoaded`].
    LoadBill {
        /// The organization, whose provider part reads the bill.
        organization: Account,
        /// The keys the user gave for it, each under its slot.
        given: Vec<GivenKey>,
    },
    /// Read the usage of `account` through the provider part that
    /// found it, in the folders it was found in: the money of a key or an
    /// organization, or the limits of a subscription, which the part may
    /// read by starting the agent's program, as is or in a hidden
    /// terminal, while Agents mode is on screen. Answer
    /// [`AgentsIntent::AccountUsageLoaded`].
    LoadAccountUsage {
        /// The account to read.
        account: Account,
        /// The keys the user gave for it, each under its slot.
        given: Vec<GivenKey>,
        /// Whether its provider part may start the agent's program, while
        /// Agents mode is on screen.
        may_start_programs: bool,
    },
    /// Read the list prices of the money at API prices: the LiteLLM price
    /// table, fetched at most once a day, or its kept prices. With
    /// `fetch_again` the table is fetched even within the day, because the
    /// latest fetch failed. Answer [`AgentsIntent::PricesLoaded`].
    LoadPrices {
        /// Fetch the table even when the kept prices are less than a day
        /// old.
        fetch_again: bool,
    },
    /// Read the statistics of the session `session` of `profile` from the
    /// agent's files; answer [`AgentsIntent::SessionStatsLoaded`].
    LoadSessionStats {
        /// The profile the session belongs to.
        profile: Profile,
        /// The session.
        session: SessionId,
    },
    /// Read the statistics of the project `folder` from the files of each
    /// of `profiles`, over the whole history; answer
    /// [`AgentsIntent::ProjectStatsLoaded`].
    LoadProjectStats {
        /// The project folder.
        folder: PathBuf,
        /// The profiles with sessions in the folder whose agent reads
        /// statistics, in their order.
        profiles: Vec<Profile>,
    },
    /// Open a terminal tab named `title` that runs `command` in `folder`,
    /// then show Terminal mode. New session of a project screen and Start
    /// of the New session dialog report it alike.
    OpenTab {
        /// The title of the tab: the session title or the profile name.
        title: String,
        /// The project folder the agent works in.
        folder: PathBuf,
        /// The program, arguments and variables that start the agent or
        /// log the profile in.
        command: AgentCommand,
    },
    /// Open a terminal tab named `title` that runs `command` in `folder`,
    /// then show Terminal mode, as [`AgentsOutcome::OpenTab`] does, for
    /// what a profile needs: the command of a need, such as a login or the
    /// install of the agent's program (issue 32), Log in of a profile and
    /// Log in again of OTTY's own login of an account.
    /// The app tells the id of the tab with [`AgentsIntent::FixTabOpened`],
    /// and the profiles are read again once it closes.
    OpenFixTab {
        /// The title of the tab: the profile or the account of the need.
        title: String,
        /// The folder the command runs in: the home folder.
        folder: PathBuf,
        /// The program, arguments and variables the need runs.
        command: AgentCommand,
    },
    /// Make a new own login of the provider part `provider` of the plugin
    /// `plugin`, logged in with its agent part `agent`: a fresh id, and
    /// the login command the part gives for its folder. Nothing is made
    /// on disk yet. Answer [`AgentsIntent::OwnLoginPrepared`].
    PrepareOwnLogin {
        /// The id of the plugin.
        plugin: String,
        /// The provider part, which offers "Log in with".
        provider: ProviderId,
        /// The agent part it logs in with.
        agent: AgentId,
    },
    /// Make the empty folder of this own login, `<data dir>/accounts/<id>`;
    /// answer [`AgentsIntent::OwnLoginFolderMade`].
    MakeOwnLoginFolder(OwnLogin),
    /// Open a terminal tab named `title` that runs the login command of
    /// `login` in `folder`, then show Terminal mode, as
    /// [`AgentsOutcome::OpenFixTab`] does. The app tells the id of the tab
    /// with [`AgentsIntent::LoginTabOpened`].
    OpenLoginTab {
        /// The own login that logs in there.
        login: OwnLogin,
        /// The title of the tab, such as "Log in with Codex".
        title: String,
        /// The folder the command runs in: the home folder.
        folder: PathBuf,
        /// The agent's login command, pointed at the own login's folder.
        command: AgentCommand,
    },
    /// Ask the provider part of this own login for the accounts in its
    /// folder alone; answer [`AgentsIntent::OwnLoginChecked`].
    CheckOwnLogin(OwnLogin),
    /// Remove the folder of this own login, where no login is or whose
    /// account the user removed; answer
    /// [`AgentsIntent::OwnLoginFolderRemoved`]. Only that folder goes,
    /// never a profile folder: it is kept when one of `profile_folders`,
    /// the folders of every profile OTTY knows, really leads into it
    /// (issue 09 of spec 2026-11-25-agents-review).
    RemoveOwnLoginFolder {
        /// The own login whose folder goes.
        login: OwnLogin,
        /// The config folders of the profiles, shown and added.
        profile_folders: Vec<PathBuf>,
    },
    /// Ask the provider part of this own login for the agent's login
    /// command pointed at its folder, for Log in again; answer
    /// [`AgentsIntent::LogInAgainPrepared`]. Nothing is made on disk.
    PrepareLogInAgain(OwnLogin),
    /// Split the focused pane of the terminal tab in front, run `command`
    /// in `folder` in the new pane, then show Terminal mode. The feature
    /// reports it only while that tab is a terminal tab on this computer
    /// ([`AgentsCtx::has_local_pane`](crate::AgentsCtx)).
    OpenSplit {
        /// The project folder the agent works in.
        folder: PathBuf,
        /// The program, arguments and variables that continue the session.
        command: AgentCommand,
    },
    /// Open a terminal tab with the user's shell in this folder, as Open in
    /// terminal of Files does, then show Terminal mode: the title row of the
    /// project screen asks for it.
    OpenFolder(PathBuf),
    /// Put the line that runs `command` in a shell on the clipboard: its
    /// variables, then the program and its arguments, each quoted.
    CopyCommand(AgentCommand),
    /// Ask the agent of a profile for the command that starts or continues
    /// a session, on a thread of its own, since its part runs in the plugin
    /// process; answer [`AgentsIntent::Launched`].
    Launch(LaunchAsk),
    /// Put this text on the clipboard.
    CopyText(String),
    /// Open this page in the user's browser, such as the usage page of an
    /// account at its provider; answer [`AgentsIntent::PageOpened`].
    OpenPage(WebPage),
    /// Show Terminal mode with the Files panel open at this folder, such
    /// as the config folder of a profile. Nothing is started in it.
    ShowInFiles(PathBuf),
    /// Create the folder `create_dir` when there is one, then write `saved`
    /// to the saved profiles; answer [`AgentsIntent::ProfilesSaved`]. A config
    /// folder is never deleted.
    SaveProfiles {
        /// The whole new content of the saved profiles.
        saved: SavedProfiles,
        /// The config folder of a new profile to create first.
        create_dir: Option<PathBuf>,
    },
    /// Check whether the folder typed in the New session dialog or the
    /// profile dialog is a folder and list the folders it may stand for;
    /// answer [`AgentsIntent::FolderLookedUp`].
    LookUpFolder(FolderQuery),
    /// Move the keyboard focus to the folder field of the New session
    /// dialog, whose id is
    /// [`NEW_SESSION_FOLDER`](crate::NEW_SESSION_FOLDER).
    FocusNewSessionFolder,
    /// Tell the user about an error; the text is ready to show.
    Failed(String),
    /// Tell the user about an error whose need shows at `place`, such as
    /// a command a plugin part asked to run that its manifest does not
    /// allow: a press on the notification opens that page (issue 01 of
    /// spec 2026-11-25-agents-review).
    FailedWithPlace {
        /// The text, ready to show.
        text: String,
        /// The page of the profile or the account that shows the need.
        place: AppPlace,
    },
    /// Move the keyboard focus to the search field of the projects, whose
    /// id is [`PROJECT_SEARCH`](crate::PROJECT_SEARCH).
    FocusProjectSearch,
    /// Move the keyboard focus to the name field of the Rename dialog,
    /// whose id is [`RENAME_FIELD`](crate::RENAME_FIELD).
    FocusRenameField,
    /// A menu opened. It takes the keyboard, so typed keys do not reach the
    /// search field under it and Esc reaches the frame, which closes it.
    MenuOpened,
    /// Open Plugins mode at this place: "Read by", or Review of a need.
    OpenPlugins(PluginsPlace),
}

/// An item of the menu of a session in the sessions table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    /// Continue the session in a new terminal tab.
    Continue,
    /// Continue the session in a new pane next to the focused pane of the
    /// terminal tab in front, or in a new tab when there is none.
    ContinueInSplit,
    /// Copy the command that continues the session.
    CopyResumeCommand,
    /// Copy the id of the session.
    CopySessionId,
    /// Open the statistics of the session in a dialog.
    ShowStatistics,
}

/// An item of the menu of an account (spec 2026-11-19, Decision 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountAction {
    /// Give the account a name of the user's own.
    Rename,
    /// Run the login of OTTY's own login of the account again, in its
    /// folder.
    LogInAgain,
    /// Ask, then remove OTTY's own login of the account: its folder and
    /// its entry in the saved profiles.
    Remove,
    /// Open the usage page of the account at its provider in the browser.
    OpenUsagePage,
    /// Stop reading the account and take it out of the lists.
    Hide,
    /// Read the hidden account again and bring it back to the lists.
    ShowAgain,
}

/// An item of the menu of a profile (spec 2026-11-19, Decision 7). Edit,
/// Log in and Remove send their own intents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileAction {
    /// Give the profile another name.
    Rename,
    /// Show the config folder of the profile in the Files panel.
    OpenFolder,
    /// Stop reading the profile and take it out of the lists.
    Hide,
    /// Read the hidden profile again and bring it back to the lists.
    ShowAgain,
}

#[cfg(test)]
mod tests {
    use otty_agents::{AccountKind, AgentId};

    use super::*;

    /// The "⋯" of each row and section, the drop-downs and the funnel open
    /// a menu; the items of a menu, its close and the openers of a dialog
    /// do not.
    #[test]
    fn only_the_triggers_of_a_menu_open_one() {
        let profile = Profile::added(
            AgentId::new("codex"),
            "Codex (Work)",
            PathBuf::from("/home/user/.codex-work"),
        );
        let account = Account::new(
            "openai",
            ProviderId::new("openai"),
            "you@example.com",
            "You",
            AccountKind::Subscription,
            Vec::new(),
        );
        let triggers = [
            AgentsIntent::OpenSessionMenu(0),
            AgentsIntent::OpenProfileMenu(profile.clone()),
            AgentsIntent::OpenAccountMenu(account),
            AgentsIntent::OpenAllAccountsMenu,
            AgentsIntent::OpenAllProfilesMenu,
            AgentsIntent::OpenPeriodMenu,
            AgentsIntent::OpenFilterMenu,
            AgentsIntent::OpenNewSessionMenu,
        ];
        let others = [
            AgentsIntent::CloseMenu,
            AgentsIntent::PickPeriod(UsagePeriod::Today),
            AgentsIntent::ProfileMenu(ProfileAction::Rename),
            AgentsIntent::OpenAddProfile,
            AgentsIntent::OpenNewSessionDialog(None),
            AgentsIntent::RemoveProfile(profile),
            AgentsIntent::Refresh,
        ];

        for intent in &triggers {
            assert!(intent.opens_menu(), "{intent:?}");
        }
        for intent in &others {
            assert!(!intent.opens_menu(), "{intent:?}");
        }
    }
}
