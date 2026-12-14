mod dialogs;
mod entry_icons;
mod read_data;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::tz::TimeZone;
use otty_agents::{
    Account, Agent, AgentEnv, AgentId, ApiPrices, OwnLogin, Profile, ProfileId,
    Project, ProjectSession, Registry,
};
use otty_app_domain::place::AppPlace;
use otty_app_domain::plugins::PluginNotes;
use otty_ui_kit::components::context_menu::MenuPlace;
use otty_ui_kit::components::tag_search::TagSchema;

pub(crate) use self::dialogs::Dialogs;
pub(crate) use self::entry_icons::EntryIcons;
use crate::accounts::Accounts;
use crate::agents_setup::AgentsSetup;
use crate::menus::{AgentsMenu, OpenMenu};
use crate::prices::ListPrices;
use crate::profiles::Profiles;
use crate::profiles::profile_state::ProfileState;
use crate::real_failures::ToldProblems;
use crate::saving::SavingLane;
use crate::sessions::project_search::ProjectSearch;
use crate::sessions::sessions_table::{self, SessionsTable, TableSession};
use crate::types::{AgentList, AgentReaders};
use crate::usage::UsageChoice;

/// The state of Agents mode: what was read (the profiles, the accounts,
/// the agents setup, the list prices and the time zone, in `read_data.rs`),
/// the writes of the agents setup,
/// what is selected, the open dialogs (in `dialogs.rs`), the menus and sections of the
/// screen, whether the hidden accounts and profiles are listed, what the
/// start of OTTY waits for, and the real failures already told.
pub(crate) struct AgentsState {
    agents: AgentList,
    registry: Arc<Registry>,
    entry_icons: EntryIcons,
    plugin_notes: PluginNotes,
    env: AgentEnv,
    plugins_folder: Option<PathBuf>,
    is_active: bool,
    is_refresh_pressed: bool,
    told: ToldProblems,
    are_plugins_loading: bool,
    profiles: Profiles,
    accounts: Accounts,
    saved: Option<AgentsSetup>,
    saving: SavingLane,
    prices: ListPrices,
    api_prices: Arc<ApiPrices>,
    time_zone: Option<TimeZone>,
    selection: Option<Selection>,
    table: SessionsTable,
    dialogs: Dialogs,
    fix_tabs: Vec<u64>,
    login_tabs: Vec<(u64, OwnLogin)>,
    keyring_given: Vec<String>,
    kept_new_session_profile: Option<Profile>,
    is_accounts_open: bool,
    is_profiles_open: bool,
    is_projects_open: bool,
    is_showing_hidden_accounts: bool,
    is_showing_hidden_profiles: bool,
    usage: UsageChoice,
    search: ProjectSearch,
    pointer: MenuPlace,
    has_local_pane: bool,
    local_folder: Option<PathBuf>,
    shell: String,
    menu: Option<OpenMenu>,
}

impl AgentsState {
    /// The agents OTTY knows.
    pub(crate) fn agents(&self) -> &AgentList {
        &self.agents
    }

    /// Whether the installed plugins are still loading at start, so no
    /// agent yet means nothing.
    pub(crate) fn are_plugins_loading(&self) -> bool {
        self.are_plugins_loading
    }

    /// The agents and providers OTTY knows right now: the names, icons,
    /// usage pages and hosts the mode shows.
    pub(crate) fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The icons of the agents and providers of the registry, made once
    /// when it came.
    pub(crate) fn entry_icons(&self) -> &EntryIcons {
        &self.entry_icons
    }

    /// What the mode knows of the installed plugins besides the registry:
    /// the parts that are off and the updates that wait.
    pub(crate) fn plugin_notes(&self) -> &PluginNotes {
        &self.plugin_notes
    }

    /// The parts of the environment the agents look at: the home folder
    /// for the folder proposed to a new profile.
    pub(crate) fn env(&self) -> &AgentEnv {
        &self.env
    }

    /// The folder of the installed plugins, which holds OTTY's own login
    /// folders: a profile folder inside one is refused. `None` when the
    /// binary gave none, and then no folder is refused for it.
    pub(crate) fn plugins_folder(&self) -> Option<&Path> {
        self.plugins_folder.as_deref()
    }

    /// The open dialogs and the order they lie in.
    pub(crate) fn dialogs(&self) -> &Dialogs {
        &self.dialogs
    }

    /// The ids of the plugins let read the system keyring now, in this
    /// run; empty before the first.
    pub(crate) fn keyring_given(&self) -> &[String] {
        &self.keyring_given
    }

    /// Whether the feature watches the tab `tab_id`: it fixes what a
    /// profile needs, or an own login logs in there.
    pub(crate) fn is_fix_tab(&self, tab_id: u64) -> bool {
        self.fix_tabs.contains(&tab_id)
            || self
                .login_tabs
                .iter()
                .any(|(watched, _)| *watched == tab_id)
    }

    /// Whether Agents mode is the active mode.
    pub(crate) fn is_active(&self) -> bool {
        self.is_active
    }

    /// The folder of the selected project, if one was selected.
    pub(crate) fn selected_folder(&self) -> Option<&Path> {
        match &self.selection {
            Some(Selection::Project(folder)) => Some(folder),
            _ => None,
        }
    }

    /// The sessions table: the search of each project, the sort and the
    /// selected session.
    pub(crate) fn table(&self) -> &SessionsTable {
        &self.table
    }

    /// Whether the tab in front of Terminal mode is a terminal tab on this
    /// computer with a focused pane, as the frame told with the latest
    /// intent.
    pub(crate) fn has_local_pane(&self) -> bool {
        self.has_local_pane
    }

    /// The folder of the focused pane of the tab in front on this
    /// computer, as the frame told with the latest intent: the New session
    /// dialog opens there.
    pub(crate) fn local_folder(&self) -> Option<&Path> {
        self.local_folder.as_deref()
    }

    /// The path of the user's shell, which a command shown or copied is
    /// quoted for; empty before the frame told it, and then POSIX quoting
    /// is used.
    pub(crate) fn shell(&self) -> &str {
        &self.shell
    }

    /// Whether the Accounts section of the left panel shows its rows.
    pub(crate) fn is_accounts_open(&self) -> bool {
        self.is_accounts_open
    }

    /// Whether the Profiles section of the left panel shows its rows.
    pub(crate) fn is_profiles_open(&self) -> bool {
        self.is_profiles_open
    }

    /// Whether the Projects section of the left panel shows its rows.
    pub(crate) fn is_projects_open(&self) -> bool {
        self.is_projects_open
    }

    /// Whether the hidden accounts are listed, marked hidden (All accounts
    /// "⋯" → Show hidden accounts).
    pub(crate) fn is_showing_hidden_accounts(&self) -> bool {
        self.is_showing_hidden_accounts
    }

    /// Whether the hidden profiles are listed, marked hidden (All profiles
    /// "⋯" → Show hidden profiles).
    pub(crate) fn is_showing_hidden_profiles(&self) -> bool {
        self.is_showing_hidden_profiles
    }

    /// What the usage block of every profile page shows.
    pub(crate) fn usage(&self) -> &UsageChoice {
        &self.usage
    }

    /// The search field of the projects and its choices.
    pub(crate) fn search(&self) -> &ProjectSearch {
        &self.search
    }

    /// The menu that is open, with where it opened.
    pub(crate) fn menu(&self) -> Option<&OpenMenu> {
        self.menu.as_ref()
    }

    /// The selected project, while it is in the list.
    pub(crate) fn selected_project(&self) -> Option<&Project> {
        self.profiles.project(self.selected_folder()?)
    }

    /// The folder of the selected project, while it is listed and exists:
    /// a session can be started or continued there.
    pub(crate) fn openable_selected_folder(&self) -> Option<&Path> {
        let folder = self.selected_project()?.folder();
        if self.profiles.is_missing(folder) {
            return None;
        }

        Some(folder)
    }

    /// Whether a new session can be started in the selected project: its
    /// folder exists and a profile can start.
    pub(crate) fn can_start_in_selected_project(&self) -> bool {
        self.openable_selected_folder().is_some()
            && !self.profiles.startable().is_empty()
    }

    /// Whether the session of `entry` can be continued in the selected
    /// project: its folder exists, its profile can start and its agent is
    /// known.
    pub(crate) fn can_continue(&self, entry: &ProjectSession) -> bool {
        self.openable_selected_folder().is_some()
            && self.profiles.can_start(entry.profile())
            && self.agent(entry.profile().agent()).is_some()
    }

    /// The selected profile, while it is shown.
    pub(crate) fn selected_profile(&self) -> Option<&ProfileState> {
        let Some(Selection::Profile(id)) = &self.selection else {
            return None;
        };

        self.profiles.by_id(id)
    }

    /// Whether All accounts is selected.
    pub(crate) fn is_all_accounts_selected(&self) -> bool {
        self.selection == Some(Selection::AllAccounts)
    }

    /// Whether All profiles is selected.
    pub(crate) fn is_all_profiles_selected(&self) -> bool {
        self.selection == Some(Selection::AllProfiles)
    }

    /// The selected hidden profile, while it is hidden.
    pub(crate) fn selected_hidden_profile(&self) -> Option<&Profile> {
        let Some(Selection::Profile(id)) = &self.selection else {
            return None;
        };

        self.profiles.hidden_by_id(id)
    }

    /// The selected account, hidden or not, while it is found in a shown
    /// profile.
    pub(crate) fn selected_account(&self) -> Option<&Account> {
        let Some(Selection::Account(selected)) = &self.selection else {
            return None;
        };

        self.accounts
            .all()
            .iter()
            .find(|account| account.is_same_account(selected))
    }

    /// The accounts the lists show: those not hidden, and the hidden ones
    /// too while they are shown, in the order of the profiles.
    pub(crate) fn listed_accounts(&self) -> Vec<&Account> {
        self.accounts
            .all()
            .iter()
            .filter(|account| {
                self.is_showing_hidden_accounts
                    || !self.is_account_hidden(account)
            })
            .collect()
    }

    /// The profiles the lists show: those not hidden, in their order, then
    /// the hidden ones while they are shown.
    pub(crate) fn listed_profiles(&self) -> Vec<ListedProfile<'_>> {
        let shown = self.profiles.shown().iter().map(ListedProfile::Shown);
        let hidden = match self.is_showing_hidden_profiles {
            true => self.profiles.hidden_profiles(),
            false => &[],
        };

        shown
            .chain(hidden.iter().map(ListedProfile::Hidden))
            .collect()
    }

    /// The profile a new session starts with: the one the user picked
    /// last in the New session dialog, as it is shown now, else the
    /// selected profile, else the first one; each only while it can
    /// start. `None` while no profile can start.
    pub(crate) fn new_session_profile(&self) -> Option<&Profile> {
        let can_start = |profile: &&Profile| self.profiles.can_start(profile);
        let kept = self
            .kept_new_session_profile
            .as_ref()
            .and_then(|kept| self.profiles.get(kept))
            .map(ProfileState::profile)
            .filter(can_start);
        let selected = self
            .selected_profile()
            .map(ProfileState::profile)
            .filter(can_start);

        kept.or(selected)
            .or_else(|| self.profiles.startable().first().copied())
    }

    /// The name of the agent with the id `id`, such as "Coder", from its
    /// registry entry; the id itself for an agent with no entry.
    pub(crate) fn agent_name<'a>(&'a self, id: &'a AgentId) -> &'a str {
        self.registry
            .agent(id)
            .map_or(id.as_str(), |entry| entry.name())
    }

    /// The sessions of the selected project as its table shows them: the
    /// ones its search lets through, in the order of the sort. Empty while
    /// no project is selected.
    pub(crate) fn shown_sessions(&self) -> Vec<TableSession<'_>> {
        let Some(project) = self.selected_project() else {
            return Vec::new();
        };

        let sessions = sessions_table::table_sessions(project);
        let search = self.table.search(project.folder());
        sessions_table::shown(sessions, search, self.table.sort())
    }

    /// What the search of the selected project's table looks in: its keys
    /// and every session. `None` while no project is selected.
    pub(crate) fn session_schema(&self) -> Option<TagSchema> {
        let project = self.selected_project()?;

        let sessions = sessions_table::table_sessions(project);
        Some(sessions_table::schema(sessions, self.table.sort()))
    }

    /// The agent with the id `id`.
    pub(crate) fn agent(&self, id: &AgentId) -> Option<&dyn Agent> {
        otty_agents::agent_of(&self.agents, id)
    }

    /// Whether the agent with the id `id` reads the statistics of a session
    /// and of a project (spec Decision 14): every agent OTTY knows does.
    pub(crate) fn has_stats(&self, id: &AgentId) -> bool {
        self.agent(id).is_some()
    }

    /// The state of Agents mode before anything was read, with the agents
    /// OTTY knows, the registry that names them and their providers, and
    /// the environment they look at.
    pub(crate) fn new(
        agents: AgentList,
        registry: Arc<Registry>,
        env: AgentEnv,
    ) -> Self {
        let api_prices =
            Arc::new(ApiPrices::new(Default::default(), Arc::clone(&registry)));

        Self {
            agents,
            entry_icons: EntryIcons::of_registry(&registry),
            registry,
            plugin_notes: PluginNotes::default(),
            env,
            plugins_folder: None,
            is_active: false,
            is_refresh_pressed: false,
            told: ToldProblems::default(),
            are_plugins_loading: false,
            profiles: Profiles::default(),
            accounts: Accounts::default(),
            saved: None,
            saving: SavingLane::default(),
            prices: ListPrices::default(),
            api_prices,
            time_zone: None,
            selection: None,
            table: SessionsTable::default(),
            dialogs: Dialogs::default(),
            fix_tabs: Vec::new(),
            login_tabs: Vec::new(),
            keyring_given: Vec::new(),
            kept_new_session_profile: None,
            is_accounts_open: true,
            is_profiles_open: true,
            is_projects_open: true,
            is_showing_hidden_accounts: false,
            is_showing_hidden_profiles: false,
            usage: UsageChoice::default(),
            search: ProjectSearch::default(),
            pointer: MenuPlace::default(),
            has_local_pane: false,
            local_folder: None,
            shell: String::new(),
            menu: None,
        }
    }

    /// The same state, with the folder of the installed plugins
    /// `plugins_folder`, which holds OTTY's own login folders.
    pub(crate) fn with_plugins_folder(
        mut self,
        plugins_folder: PathBuf,
    ) -> Self {
        self.plugins_folder = Some(plugins_folder);
        self
    }

    /// The open dialogs, to open, change or close them.
    pub(crate) fn dialogs_mut(&mut self) -> &mut Dialogs {
        &mut self.dialogs
    }

    /// The installed plugins load in the background from now on.
    pub(crate) fn plugins_loading(&mut self) {
        self.are_plugins_loading = true;
    }

    /// Read with `readers` from now on, as when the installed plugins
    /// change. What was read stays until it is read again.
    pub(crate) fn replace_readers(&mut self, readers: AgentReaders) {
        self.are_plugins_loading = false;
        self.agents = readers.agents;
        self.registry = readers.registry;
        self.entry_icons = EntryIcons::of_registry(&self.registry);
        self.env = readers.env;
        self.renew_api_prices();
    }

    /// Open the page of `place` a notification leads to: the profile or
    /// the account, while it is listed. One no longer listed, or a place
    /// of another mode, changes nothing.
    pub(crate) fn open_place(&mut self, place: &AppPlace) {
        match place {
            AppPlace::AgentsProfile { profile } => {
                let id = ProfileId::new(profile.as_str());
                let profile = self
                    .profiles
                    .by_id(&id)
                    .map(|shown| shown.profile().clone());
                if let Some(profile) = profile {
                    self.select_profile(&profile);
                }
            },
            AppPlace::AgentsAccount { plugin, account } => {
                let found = self.accounts.all().iter().find(|listed| {
                    listed.plugin() == plugin && listed.key().id() == account
                });
                if let Some(found) = found.cloned() {
                    self.select_account(found);
                }
            },
            _ => {},
        }
    }

    /// Take what the mode knows of the installed plugins besides the
    /// registry: the parts that are off and the updates that wait.
    pub(crate) fn set_plugin_notes(&mut self, notes: PluginNotes) {
        self.plugin_notes = notes;
    }

    /// The user pressed Refresh: the reads the profiles read asks for
    /// next are the user's own (review of PR #140, point 4).
    pub(crate) fn press_refresh(&mut self) {
        self.is_refresh_pressed = true;
    }

    /// Whether the user pressed Refresh since the reads were last asked
    /// for; it is forgotten.
    pub(crate) fn take_refresh_pressed(&mut self) -> bool {
        std::mem::take(&mut self.is_refresh_pressed)
    }

    /// Make Agents mode active or not. Leaving it closes the open menu.
    pub(crate) fn set_active(&mut self, is_active: bool) {
        self.is_active = is_active;
        if !is_active {
            self.menu = None;
        }
    }

    /// The sessions table, to change it.
    pub(crate) fn table_mut(&mut self) -> &mut SessionsTable {
        &mut self.table
    }

    /// Open the Accounts section, or close it.
    pub(crate) fn toggle_accounts_section(&mut self) {
        self.is_accounts_open = !self.is_accounts_open;
    }

    /// Open the Profiles section, or close it.
    pub(crate) fn toggle_profiles_section(&mut self) {
        self.is_profiles_open = !self.is_profiles_open;
    }

    /// Open the Projects section, or close it.
    pub(crate) fn toggle_projects_section(&mut self) {
        self.is_projects_open = !self.is_projects_open;
    }

    /// The choices of the usage block on screen, to change them: those of
    /// the statistics popup while it is open, else those of the profile
    /// pages.
    pub(crate) fn shown_usage_mut(&mut self) -> &mut UsageChoice {
        match self.dialogs.stats_mut() {
            Some(dialog) => dialog.usage_mut(),
            None => &mut self.usage,
        }
    }

    /// The search field of the projects, to change it.
    pub(crate) fn search_mut(&mut self) -> &mut ProjectSearch {
        &mut self.search
    }

    /// List the hidden accounts, marked hidden, or take them out of the
    /// lists.
    pub(crate) fn show_hidden_accounts(&mut self, is_showing: bool) {
        self.is_showing_hidden_accounts = is_showing;
    }

    /// List the hidden profiles, marked hidden, or take them out of the
    /// lists.
    pub(crate) fn show_hidden_profiles(&mut self, is_showing: bool) {
        self.is_showing_hidden_profiles = is_showing;
    }

    /// Take where the pointer is and how big the main area is, as the frame
    /// told with the latest intent; the next menu opens there.
    pub(crate) fn set_pointer(&mut self, pointer: MenuPlace) {
        self.pointer = pointer;
    }

    /// Take whether the tab in front of Terminal mode is a terminal tab on
    /// this computer with a focused pane, as the frame told with the latest
    /// intent; Continue in a split splits that pane.
    pub(crate) fn set_has_local_pane(&mut self, has_local_pane: bool) {
        self.has_local_pane = has_local_pane;
    }

    /// Take the folder of the focused pane of the tab in front on this
    /// computer, as the frame told with the latest intent; it is copied
    /// only when it changed.
    pub(crate) fn set_local_folder(&mut self, folder: Option<&Path>) {
        if self.local_folder.as_deref() != folder {
            self.local_folder = folder.map(Path::to_path_buf);
        }
    }

    /// Take the path of the user's shell, as the frame told with the
    /// latest intent; it is copied only when it changed.
    pub(crate) fn set_shell(&mut self, shell: &str) {
        if self.shell != shell {
            self.shell = shell.to_string();
        }
    }

    /// Open `menu` at the pointer, in place of the menu that was open. The
    /// same menu, open already, closes: its trigger was pressed again.
    pub(crate) fn open_menu(&mut self, menu: AgentsMenu) {
        if self.menu.as_ref().is_some_and(|open| open.menu() == &menu) {
            self.menu = None;
            return;
        }

        self.menu = Some(OpenMenu::new(menu, self.pointer));
    }

    /// Close the open menu; `false` when none was open.
    pub(crate) fn close_menu(&mut self) -> bool {
        self.menu.take().is_some()
    }

    /// The real failures already told, to tell the new ones.
    pub(crate) fn told_mut(&mut self) -> &mut ToldProblems {
        &mut self.told
    }

    /// Select All accounts.
    pub(crate) fn select_all_accounts(&mut self) {
        self.selection = Some(Selection::AllAccounts);
    }

    /// Select All profiles.
    pub(crate) fn select_all_profiles(&mut self) {
        self.selection = Some(Selection::AllProfiles);
    }

    /// Select the account `account`.
    pub(crate) fn select_account(&mut self, account: Account) {
        self.selection = Some(Selection::Account(account));
    }

    /// Select the profile `profile`.
    pub(crate) fn select_profile(&mut self, profile: &Profile) {
        self.usage.forget_rows();
        self.select_profile_id(profile.id().clone());
    }

    /// Forget the selected profile, account or project when the latest read
    /// no longer has it, so the first profile can take its place.
    pub(crate) fn forget_selection_that_left(&mut self) {
        let is_gone = match &self.selection {
            Some(Selection::Profile { .. }) => {
                self.selected_profile().is_none()
                    && self.selected_hidden_profile().is_none()
            },
            Some(Selection::Project(_)) => self.selected_project().is_none(),
            Some(Selection::Account(_)) => self.selected_account().is_none(),
            _ => false,
        };

        if is_gone {
            self.selection = None;
        }
    }

    /// Select the first profile of the list while nothing is selected, so
    /// the mode opens on its page (spec Decision 10). A selection the
    /// user made stays.
    pub(crate) fn select_first_profile_if_none(&mut self) {
        if self.selection.is_some() {
            return;
        }
        let Some(first) = self.profiles.shown().first() else {
            return;
        };

        self.selection = Some(Selection::Profile(first.profile().id().clone()));
    }

    /// Select the profile `id`, which may be read only later.
    pub(crate) fn select_profile_id(&mut self, id: ProfileId) {
        self.selection = Some(Selection::Profile(id));
    }

    /// The tab `tab_id` fixes what a profile needs: once it closes, the
    /// profiles are read again.
    pub(crate) fn watch_fix_tab(&mut self, tab_id: u64) {
        self.fix_tabs.push(tab_id);
    }

    /// Forget the tab `tab_id`, which closed; whether it was a tab that
    /// fixes what a profile needs.
    pub(crate) fn forget_fix_tab(&mut self, tab_id: u64) -> bool {
        let count = self.fix_tabs.len();
        self.fix_tabs.retain(|watched| *watched != tab_id);

        self.fix_tabs.len() != count
    }

    /// The tab `tab_id` runs the login of `login`: once it closes, OTTY
    /// asks for the accounts in its folder.
    pub(crate) fn watch_login_tab(&mut self, tab_id: u64, login: OwnLogin) {
        self.login_tabs.push((tab_id, login));
    }

    /// Forget the tab `tab_id`, which closed, and return the own login
    /// that logged in there, if it was a login tab.
    pub(crate) fn forget_login_tab(&mut self, tab_id: u64) -> Option<OwnLogin> {
        let position = self
            .login_tabs
            .iter()
            .position(|(watched, _)| *watched == tab_id)?;

        Some(self.login_tabs.remove(position).1)
    }

    /// Remember that the plugins `plugins`, by their ids, are let read the
    /// system keyring, in place of the plugins let before.
    pub(crate) fn give_keyring(&mut self, plugins: Vec<String>) {
        self.keyring_given = plugins;
    }

    /// Keep `profile` as the one the New session dialog proposes next.
    pub(crate) fn keep_new_session_profile(&mut self, profile: Profile) {
        self.kept_new_session_profile = Some(profile);
    }

    /// Select the project of `folder`.
    pub(crate) fn select_project(&mut self, folder: PathBuf) {
        self.selection = Some(Selection::Project(folder));
    }
}

/// A profile of the lists: one OTTY reads, or one the user hid, of which
/// nothing is read.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ListedProfile<'a> {
    /// A profile not hidden, with what was read of it.
    Shown(&'a ProfileState),
    /// A profile the user hid.
    Hidden(&'a Profile),
}

/// What the main area shows: a project, a profile, an account, or All
/// accounts or All profiles.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Selection {
    /// Every account.
    AllAccounts,
    /// Every profile.
    AllProfiles,
    /// This account, found again by its provider and identity after the
    /// profiles are read again.
    Account(Account),
    /// The project in this folder.
    Project(PathBuf),
    /// The profile of this id, which finds it again after the profiles are
    /// read again, under a new name or in a new folder too.
    Profile(ProfileId),
}
