#[cfg(test)]
use std::ffi::OsStr;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use iced::{Element, Size, Subscription, Task, Theme};
use otty_agents::{AgentEnv, Registry};
use otty_app_agents::{AgentList, Agents, AgentsIntent};
use otty_app_agents_io::{LanguageReceivers, ProviderList};
use otty_app_containers::{Containers, ContainersIntent};
use otty_app_domain::mode::Mode;
use otty_app_explorer::Explorer;
use otty_app_i18n::{self as i18n, Key};
use otty_app_login_shell::{
    LoginEnvironment, find_on_path, this_binary, user_home,
};
use otty_app_modes::Modes;
use otty_app_notifications::{Notifications, NotificationsIntent};
use otty_app_palette::Palette;
use otty_app_plugin_host::PLUGIN_HOST_FLAG;
use otty_app_plugins::Plugins;
use otty_app_plugins_io::{PluginsWatch, SharedInstaller};
use otty_app_quick_launch::{QuickLaunchFile, QuickLaunches};
use otty_app_settings::{Settings, SettingsData};
use otty_app_shell::ShellSession;
use otty_app_slots::Component;
use otty_app_state::{OpenNotice, StateError, Store};
use otty_app_tabs::Tabs;
use otty_app_terminal::TerminalWorkspace;
use otty_app_theme::theme::ThemeManager;
use otty_plugin_process::{PluginProcess, ProcessCommand};

use crate::frame::sidebar::SidebarWidget;
use crate::frame::title_bar::TitleBar;
use crate::message::{AppEvent, Message};
use crate::{dispatch, language, layout, startup, subscription, update, view};

pub(crate) const MIN_WINDOW_WIDTH: f32 = 800.0;
pub(crate) const MIN_WINDOW_HEIGHT: f32 = 600.0;
/// The shell new terminals start by default on Unix when `SHELL` is unset.
const FALLBACK_SHELL: &str = "/bin/bash";
/// Shells probed on `PATH` on Windows when `SHELL` is unset.
const WINDOWS_SHELL_CANDIDATES: &[&str] = &["pwsh.exe", "powershell.exe"];
/// The last-resort shell on Windows when `SHELL`, PowerShell, and `COMSPEC`
/// are all unavailable.
const WINDOWS_FALLBACK_SHELL: &str = "cmd.exe";

/// Root state of the window: the frame widgets and what the frame read at
/// start. A feature gets its field here when its issue moves it in.
pub(crate) struct App {
    pub(crate) theme_manager: ThemeManager,
    /// The session new terminal tabs start.
    pub(crate) shell_session: ShellSession,
    /// The environment of the user's login shell, one copy for the home
    /// folder and one for each project folder, asked off the UI thread the
    /// first time a program needs it and kept for the run: the agents'
    /// programs are found on its `PATH` and start with it. A new shell in
    /// Settings starts a new one.
    pub(crate) login_env: Arc<LoginEnvironment>,
    /// The user's home folder, read from `HOME` at start. Terminal tabs
    /// get it when they open and write folders inside it as `~`.
    pub(crate) home: Option<PathBuf>,
    /// The folder older OTTY kept its files in (`~/.config/otty`). OTTY
    /// keeps nothing there any more: it is known only to remove the shell
    /// integration an older OTTY wrote there and to tell its folder from a
    /// `ZDOTDIR` the user set. It is found once at start.
    pub(crate) config_dir: PathBuf,
    /// Everything OTTY remembers, in `state.db` of its data folder: the
    /// settings, the launches, the pinned modes, the installed plugins,
    /// what Agents mode keeps and the list prices. It is opened once at
    /// start, before the first frame, and the io crates read and write it
    /// in the background.
    pub(crate) store: Arc<Store>,
    /// The folder of the OTTY shell integration in OTTY's data folder
    /// (`~/.local/share/otty/shell-integration`): the zsh and bash scripts
    /// new shell tabs and quick launches of a plain shell start with. Only
    /// OTTY writes there. It is found once at start.
    pub(crate) shell_integration_dir: PathBuf,
    /// The folder of the installed plugins in OTTY's data folder
    /// (`~/.local/share/otty/plugins`). It holds the folders of OTTY's own
    /// logins of Agents mode too, `<plugin>/accounts/<id>/`, so they go
    /// with their plugin. It is found once at start.
    pub(crate) plugins_folder: PathBuf,
    /// The system shell, read from `SHELL` at start: the default shell of
    /// the settings, used when the saved shell is missing or empty.
    pub(crate) default_shell: String,
    /// Size of the main area between the header and the status bar; the
    /// header menus are kept inside it. It follows the window size.
    pub(crate) screen_size: Size,
    pub(crate) title_bar: TitleBar,
    pub(crate) sidebar: SidebarWidget,
    pub(crate) modes: Modes,
    pub(crate) notifications: Notifications,
    pub(crate) explorer: Explorer,
    pub(crate) palette: Palette,
    /// The open tabs and the Sessions section of the left panel. This
    /// computer's host name is kept there.
    pub(crate) tabs: Tabs,
    /// The saved settings and the Settings dialog. New terminals read the
    /// saved editor and the equalize-panes switch from here, and the theme
    /// they start with from `theme_manager`.
    pub(crate) settings: Settings,
    /// The terminal tabs with their panes and live sessions.
    pub(crate) terminal: TerminalWorkspace,
    /// The saved launches with the Launches section, the launch editors and
    /// the SSH secret prompt.
    pub(crate) quick_launch: QuickLaunches,
    /// The engines of Containers mode with their lists.
    pub(crate) containers: Containers,
    /// The profiles of Agents mode with their projects and sessions, and
    /// the agents OTTY knows and what they look at in the environment,
    /// kept for the whole run.
    pub(crate) agents: Agents,
    /// The provider parts of the plugins that are on, which read the
    /// usage of the accounts of their providers.
    pub(crate) plugin_providers: ProviderList,
    /// The plugins that are on and export the language receiver: they are
    /// told when the user picks another language.
    pub(crate) language_receivers: LanguageReceivers,
    /// Plugins mode: the installed plugins and their parts, opened
    /// from Settings and from Agents mode.
    pub(crate) plugins: Plugins,
    /// The plugin process and the installed plugins, kept for the whole
    /// run.
    pub(crate) plugin_io: PluginIo,
    /// The loads of the installed plugins asked so far.
    pub(crate) plugin_loads: PluginLoads,
    /// The ids of the agents and providers every load of the plugins
    /// leaves out of the registry ([`hidden_entries`]), read once at start.
    pub(crate) hidden_entries: Vec<String>,
}

impl App {
    /// Read the home folder and OTTY's folders from the process environment
    /// and the system shell from `SHELL`, open the state database and read
    /// what the frame needs from it (the settings, the launches and the
    /// pinned modes), build the window state and return the startup work:
    /// the shell integration files, the host name and then the first tab.
    pub(crate) fn new() -> (Self, Task<Message>) {
        let env = FolderEnv::from_process();
        let home = user_home();
        let files_home = home_or_temp(home.as_deref());
        let path_env = std::env::var_os("PATH");
        let default_shell = resolve_default_shell(
            cfg!(windows),
            std::env::var("SHELL").ok().as_deref(),
            std::env::var("COMSPEC").ok().as_deref(),
            |program| find_on_path(path_env.as_deref(), &files_home, program),
        );
        let config_dir = env.config_dir(&files_home);
        let cache_dir = env.cache_dir(&files_home);
        let data_dir = env.data_dir(&files_home);

        let (store, open_error) = open_store(&data_dir);

        let (saved, settings_problem) =
            otty_app_settings_io::read_at_start(&store, &default_shell);
        // The language must be active before any text is built, the texts
        // of the problems too.
        language::apply(saved.language().fixed());
        let (launches, launches_problem) =
            otty_app_quick_launch_io::load_at_start(&store);
        let (pinned_modes, modes_problem) =
            otty_app_modes_io::load_at_start(&store);
        let shell = saved.terminal_shell().to_string();
        let problems = start_problems(
            state_problem(store.notice(), open_error.as_ref()),
            settings_problem.map(|problem| problem.text()),
            launches_problem.map(|problem| problem.text()),
            modes_problem.map(|problem| problem.text()),
        );

        // The installed plugins load in the background once the window is
        // open (owner, decision B of issue 01 of spec
        // 2026-11-27-plugins-on-trust): Agents mode shows that it looks for
        // agents until their parts join its readers.
        let plugin_io = PluginIo::in_folders(
            &config_dir,
            &cache_dir,
            &data_dir,
            &store,
            &shell,
        );
        // The plugins write their texts in the language of the interface,
        // which the plugin process gives them at every call.
        plugin_io
            .process
            .set_language(otty_app_i18n::current_locale().tag());
        let plugins =
            Plugins::new(plugin_io.installer.plugins(), files_home.clone());
        let mut app = Self::with_saved(
            saved,
            &pinned_modes,
            launches,
            home,
            default_shell,
            config_dir,
            data_dir,
            store,
            Arc::from(Vec::new()),
            Arc::new(Registry::default()),
            AgentEnv::new(files_home.clone()),
            TerminalWorkspace::new(),
            plugin_io,
        );
        let parts = plugins.parts_to_load();
        app.plugins = plugins;
        let _none = dispatch::deliver(&mut app, AgentsIntent::PluginsLoading);
        let loads =
            dispatch::load_parts(&mut app, parts).map(Message::Internal);
        let notes = app.plugins.notes();
        let _none = dispatch::deliver(
            &mut app,
            AgentsIntent::PluginNotesChanged(notes),
        );
        let told = app.tell_start_problems(problems);
        let first = startup::run(
            shell,
            app.shell_integration_dir.clone(),
            app.login_env.otty_zdotdirs().to_vec(),
            app.config_dir.clone(),
        )
        .map(Message::Internal);

        (app, Task::batch([told, first, loads]))
    }

    /// Build the window state from what was read at start: the saved
    /// settings (the theme, the shell new terminals start, ...), the pinned
    /// modes, the saved launches, the home folder, the system shell, the
    /// old config folder and the data folder, the open state database `store`
    /// they were read from, the agents OTTY knows, the registry that
    /// names the agents and their providers, and what the agents look at
    /// in the environment. It reads nothing from disk.
    ///
    /// `terminal` is the terminal feature, which carries how the terminal
    /// of a new pane is started: the app gives the one that starts real
    /// programs, a test may give one whose programs are mocks. `plugin_io`
    /// is the plugin process and the installed plugins; the
    /// Plugins mode starts with none listed.
    pub(crate) fn with_saved(
        saved: SettingsData,
        pinned_modes: &[Mode],
        launches: QuickLaunchFile,
        home: Option<PathBuf>,
        default_shell: String,
        config_dir: PathBuf,
        data_dir: PathBuf,
        store: Arc<Store>,
        agents: AgentList,
        registry: Arc<Registry>,
        agent_env: AgentEnv,
        terminal: TerminalWorkspace,
        plugin_io: PluginIo,
    ) -> Self {
        let mut theme_manager = ThemeManager::new();
        theme_manager.set_theme(saved.theme());
        let plugins_folder = otty_app_plugins_io::plugins_folder(&data_dir);
        let shell_integration_dir = shell_integration_dir(&data_dir);
        // The startup work writes the shell integration files and replaces
        // this session before the first tab can open.
        let shell_session =
            ShellSession::without_integration(saved.terminal_shell());
        let login_env = Arc::new(
            LoginEnvironment::new(
                saved.terminal_shell(),
                &this_binary(),
                agent_env.home(),
            )
            .with_otty_zdotdirs(otty_zdotdirs(&config_dir, &data_dir)),
        );

        // The window opens at its smallest size; its first resize event
        // brings the real one.
        let window_size = Size::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT);
        let screen_size = layout::screen_size_from_window(window_size);
        // The containers row menu is kept inside the window.
        let mut containers = Containers::new();
        let _none = containers.reduce(
            ContainersIntent::WindowResized(window_size),
            dispatch::containers_ctx(),
        );

        Self {
            theme_manager,
            shell_session,
            login_env,
            home,
            config_dir,
            store,
            shell_integration_dir,
            plugins_folder: plugins_folder.clone(),
            screen_size,
            title_bar: TitleBar::new(),
            sidebar: SidebarWidget::new(),
            modes: Modes::with_pinned(pinned_modes),
            notifications: Notifications::new(),
            explorer: Explorer::new(),
            palette: Palette::new(),
            tabs: Tabs::new(),
            settings: Settings::new(saved, default_shell.clone()),
            terminal,
            quick_launch: QuickLaunches::new(launches),
            default_shell,
            containers,
            plugins: Plugins::new(Vec::new(), agent_env.home().to_path_buf()),
            agents: Agents::new(agents, registry, agent_env)
                .with_plugins_folder(plugins_folder),
            plugin_providers: Arc::from(Vec::new()),
            language_receivers: Arc::from(Vec::new()),
            plugin_io,
            plugin_loads: PluginLoads::default(),
            hidden_entries: hidden_entries(),
        }
    }

    /// Tell the user about what could not be read at start (the state
    /// database, the settings, the launches, the pinned modes): it fell
    /// back to the defaults, and the next save writes over it. Each text,
    /// already in the user's language, shows as a toast.
    pub(crate) fn tell_start_problems(
        &mut self,
        problems: impl IntoIterator<Item = String>,
    ) -> Task<Message> {
        let told: Vec<Task<AppEvent>> = problems
            .into_iter()
            .map(|text| {
                dispatch::deliver(self, NotificationsIntent::Push(text))
            })
            .collect();

        Task::batch(told).map(Message::Internal)
    }

    /// Return the window title.
    pub(crate) fn title(&self) -> String {
        String::from("OTTY")
    }

    /// Return the current iced theme.
    pub(crate) fn theme(&self) -> Theme {
        self.theme_manager.iced_theme()
    }

    /// Return the active subscriptions. A key press is input, so it goes
    /// through the input checks.
    pub(crate) fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            subscription::subscription(self).map(Message::Internal),
            iced::keyboard::listen()
                .map(|event| Message::Input(AppEvent::Keyboard(event))),
        ])
    }

    /// Handle an incoming message. Everything it leads to is internal.
    pub(crate) fn update(&mut self, message: Message) -> Task<Message> {
        let task = match message {
            Message::Input(event) => update::update_input(self, event),
            Message::Internal(event) => update::update_internal(self, event),
        };

        task.map(Message::Internal)
    }

    /// Render the window. What the user does in it is input.
    pub(crate) fn view(&self) -> Element<'_, Message> {
        view::view(self).map(Message::Input)
    }
}

/// The loads of the installed plugins asked so far: they run in the
/// background and may answer in another order, and only the answer of the
/// latest is taken.
#[derive(Debug, Default)]
pub(crate) struct PluginLoads {
    latest: u64,
}

impl PluginLoads {
    /// The number of a new load, the latest from now on.
    pub(crate) fn next(&mut self) -> u64 {
        self.latest += 1;
        self.latest
    }

    /// Whether `load` is the latest load asked.
    pub(crate) fn is_latest(&self, load: u64) -> bool {
        load == self.latest
    }
}

/// The plugin process, which runs every plugin (issue 01 of spec
/// 2026-11-27-plugins-on-trust), and the installed plugins it checks and
/// compiles: Plugins mode changes them, and Agents mode reads with the
/// parts that are on. `watch` keeps the logs and the health of what runs,
/// which Plugins mode is shown as snapshots (issue 05 of spec
/// 2026-11-27-agents-review-followups).
pub(crate) struct PluginIo {
    pub(crate) process: PluginProcess,
    pub(crate) installer: SharedInstaller,
    pub(crate) watch: PluginsWatch,
}

impl PluginIo {
    /// The plugin process, this binary started with [`PLUGIN_HOST_FLAG`]
    /// when a plugin is first needed: its compiled plugins in `cache_dir`,
    /// starting the programs of plugins with the environment of the user's
    /// login shell `shell`, which it asks for on its own; the installed
    /// plugins in `data_dir`, recorded in `store`, and the icons of the
    /// catalog of the registry in `cache_dir`. `config_dir` is the
    /// folder an older OTTY gave as `ZDOTDIR`.
    pub(crate) fn in_folders(
        config_dir: &Path,
        cache_dir: &Path,
        data_dir: &Path,
        store: &Arc<Store>,
        shell: &str,
    ) -> Self {
        let binary = plugin_host_binary();
        let command =
            ProcessCommand::child(binary, vec![PLUGIN_HOST_FLAG.to_string()]);
        let setup = otty_app_agents_io::engine_setup(
            cache_dir,
            shell,
            &otty_zdotdirs(config_dir, data_dir),
        );
        let process = PluginProcess::new(command, setup);
        // The store keeps the records of the installed plugins.
        let records: Arc<Store> = Arc::clone(store);

        let installer = SharedInstaller::open(
            data_dir,
            cache_dir,
            records,
            process.clone(),
        );
        let watch = PluginsWatch::new(process.health());

        Self {
            process,
            installer,
            watch,
        }
    }
}

/// Environment variables used to resolve OTTY's config, cache, and data
/// folders.
struct FolderEnv {
    is_windows: bool,
    app_data: Option<OsString>,
    local_app_data: Option<OsString>,
    xdg_data_home: Option<OsString>,
}

impl FolderEnv {
    /// Read the folder variables from the current process environment.
    fn from_process() -> Self {
        Self {
            is_windows: cfg!(windows),
            app_data: std::env::var_os("APPDATA"),
            local_app_data: std::env::var_os("LOCALAPPDATA"),
            xdg_data_home: std::env::var_os("XDG_DATA_HOME"),
        }
    }

    /// Return OTTY's config folder: `%APPDATA%\otty` on Windows (or
    /// `<home>\AppData\Roaming\otty`), `.config/otty` in `home` elsewhere.
    fn config_dir(&self, home: &Path) -> PathBuf {
        if self.is_windows {
            let base = non_empty_path(&self.app_data)
                .unwrap_or_else(|| home.join("AppData").join("Roaming"));
            return base.join("otty");
        }

        home.join(".config").join("otty")
    }

    /// Return OTTY's cache folder: `%LOCALAPPDATA%\otty\cache` on Windows
    /// (or `<home>\AppData\Local\otty\cache`), `.cache/otty` in `home`
    /// elsewhere.
    fn cache_dir(&self, home: &Path) -> PathBuf {
        if self.is_windows {
            return self.local_app_data_dir(home).join("otty").join("cache");
        }

        home.join(".cache").join("otty")
    }

    /// Return OTTY's data folder (state database, installed plugins, shell
    /// integration): `%LOCALAPPDATA%\otty` (falling back to
    /// `<home>\AppData\Local\otty` so a launch missing `LOCALAPPDATA` keeps
    /// using the same database) on Windows; `otty` in `XDG_DATA_HOME` when
    /// it is absolute, else `.local/share/otty` in `home` elsewhere.
    fn data_dir(&self, home: &Path) -> PathBuf {
        if self.is_windows {
            return self.local_app_data_dir(home).join("otty");
        }

        let base = non_empty_path(&self.xdg_data_home)
            .filter(|folder| folder.is_absolute())
            .unwrap_or_else(|| home.join(".local").join("share"));

        base.join("otty")
    }

    /// Return `%LOCALAPPDATA%` when set and non-empty, else
    /// `<home>\AppData\Local`.
    fn local_app_data_dir(&self, home: &Path) -> PathBuf {
        non_empty_path(&self.local_app_data)
            .unwrap_or_else(|| home.join("AppData").join("Local"))
    }
}

#[cfg(test)]
impl FolderEnv {
    fn unix() -> Self {
        Self {
            is_windows: false,
            app_data: None,
            local_app_data: None,
            xdg_data_home: None,
        }
    }

    fn windows() -> Self {
        Self {
            is_windows: true,
            ..Self::unix()
        }
    }

    fn with_app_data(mut self, value: impl AsRef<OsStr>) -> Self {
        self.app_data = Some(value.as_ref().to_os_string());
        self
    }

    fn with_local_app_data(mut self, value: impl AsRef<OsStr>) -> Self {
        self.local_app_data = Some(value.as_ref().to_os_string());
        self
    }

    fn with_xdg_data_home(mut self, value: impl AsRef<OsStr>) -> Self {
        self.xdg_data_home = Some(value.as_ref().to_os_string());
        self
    }
}

/// The ids of the agents and providers left out of the registry: in a
/// debug build those `OTTY_HIDE_ENTRIES` lists, such as `example-cloud,coder`,
/// so the owner can see an agent or a provider no plugin serves; none in
/// a release build.
fn hidden_entries() -> Vec<String> {
    #[cfg(debug_assertions)]
    if let Ok(ids) = std::env::var("OTTY_HIDE_ENTRIES") {
        return entry_ids(&ids);
    }

    Vec::new()
}

/// Return the default shell for new terminals: `SHELL` when set and
/// non-empty; on Windows, `pwsh.exe` or `powershell.exe` on `PATH`, then
/// `COMSPEC`, then `cmd.exe`; elsewhere `/bin/bash`.
fn resolve_default_shell(
    is_windows: bool,
    shell_env: Option<&str>,
    comspec_env: Option<&str>,
    find_program: impl Fn(&str) -> Option<PathBuf>,
) -> String {
    if let Some(shell) = shell_env.filter(|value| !value.is_empty()) {
        return String::from(shell);
    }

    if !is_windows {
        return String::from(FALLBACK_SHELL);
    }

    for candidate in WINDOWS_SHELL_CANDIDATES {
        if let Some(path) = find_program(candidate)
            .and_then(|path| path.into_os_string().into_string().ok())
        {
            return path;
        }
    }

    if let Some(comspec) = comspec_env.filter(|value| !value.is_empty()) {
        return String::from(comspec);
    }

    String::from(WINDOWS_FALLBACK_SHELL)
}

/// Return `value` as a path when it is set and non-empty.
fn non_empty_path(value: &Option<OsString>) -> Option<PathBuf> {
    value.as_ref().filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Return the folder the app's own folders and the agents go by: the
/// user's `home`, or the system temp folder without one.
fn home_or_temp(home: Option<&Path>) -> PathBuf {
    home.map_or_else(std::env::temp_dir, Path::to_path_buf)
}

/// Return the folder of the OTTY shell integration: `shell-integration`
/// in OTTY's data folder `data_dir`.
fn shell_integration_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("shell-integration")
}

/// Return OTTY's own folders a `ZDOTDIR` may name, which are stale
/// outside the start of a zsh tab: the zsh folder of the shell
/// integration in `data_dir`, and the config folder `config_dir`, which
/// tabs of an older OTTY gave as `ZDOTDIR`.
fn otty_zdotdirs(config_dir: &Path, data_dir: &Path) -> Vec<PathBuf> {
    let integration = shell_integration_dir(data_dir);

    vec![
        otty_app_shell::zsh_integration_folder(&integration),
        config_dir.to_path_buf(),
    ]
}

/// The binary the plugin process is started from: on Linux this very
/// binary through `/proc/self/exe`, even when an update replaced the file
/// meanwhile; elsewhere the file it was started from, which an update may
/// have replaced, so the process checks OTTY's build.
fn plugin_host_binary() -> PathBuf {
    if cfg!(target_os = "linux") {
        return PathBuf::from("/proc/self/exe");
    }

    std::env::current_exe()
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_PKG_NAME")))
}

/// The ids of `ids`, split by commas.
#[cfg(debug_assertions)]
fn entry_ids(ids: &str) -> Vec<String> {
    ids.split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(String::from)
        .collect()
}

/// Open the state database in `data_dir`. One that can not be opened is
/// logged and replaced by an empty one in memory, so OTTY starts with the
/// defaults; the error is returned to tell the user.
fn open_store(data_dir: &Path) -> (Arc<Store>, Option<StateError>) {
    match Store::open(data_dir) {
        Ok(store) => (Arc::new(store), None),
        Err(error) => {
            log::warn!(
                "the state database in {} could not be opened: {error}",
                data_dir.display()
            );
            (Arc::new(Store::in_memory()), Some(error))
        },
    }
}

/// The text that tells the user about the open of the state database: it
/// could not be opened (`open_error`), or its `notice`, a database of a
/// newer OTTY or open in another one, which this one only reads, or a
/// damaged one moved aside, with the data back from the
/// copy of the last clean exit or new. `None` when all went well.
fn state_problem(
    notice: Option<&OpenNotice>,
    open_error: Option<&StateError>,
) -> Option<String> {
    if let Some(error) = open_error {
        let reason = format!("{error}");
        return Some(i18n::with_error(Key::TplStateOpenFailed, &reason));
    }

    match notice? {
        OpenNotice::MadeByNewerOtty { .. } => {
            Some(i18n::t(Key::StateMadeByNewerOtty).to_string())
        },
        OpenNotice::OpenInAnotherOtty => {
            Some(i18n::t(Key::StateOpenInAnotherOtty).to_string())
        },
        OpenNotice::MovedAside {
            broken,
            reason,
            restored: Some(made_at),
        } => {
            let path = broken.display().to_string();
            let elapsed = SystemTime::now()
                .duration_since(*made_at)
                .unwrap_or_default();
            let age = i18n::time_ago(elapsed);
            Some(i18n::filled(
                Key::TplStateRestoredFromBackup,
                &[("path", &path), ("age", &age), ("error", reason)],
            ))
        },
        OpenNotice::MovedAside { broken, reason, .. } => {
            let path = broken.display().to_string();
            Some(i18n::filled(
                Key::TplStateMovedAside,
                &[("path", &path), ("error", reason)],
            ))
        },
    }
}

/// Return the texts of what could not be read at start, in the order it is
/// read and told: the state database, the settings, the launches, then the
/// pinned modes.
fn start_problems(
    state: Option<String>,
    settings: Option<String>,
    launches: Option<String>,
    modes: Option<String>,
) -> Vec<String> {
    state
        .into_iter()
        .chain(settings)
        .chain(launches)
        .chain(modes)
        .collect()
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::testing::window::app;

    /// A settings or modes file that could not be read at start fell back
    /// to the defaults: the user is told with a toast, which counts on the
    /// bell.
    #[test]
    fn each_start_problem_shows_as_a_toast() {
        let mut app = app();

        let _none = app.tell_start_problems([
            String::from("Could not read the settings"),
            String::from("Could not read the pinned modes"),
        ]);

        let mut ui = simulator(view::view(&app));
        assert_eq!(app.notifications.unseen_count(), 2);
        assert!(ui.find("Could not read the settings").is_ok());
        assert!(ui.find("Could not read the pinned modes").is_ok());
    }

    /// The folders of the app (the old config folder, the cache folder,
    /// the plugins and the shell integration in the data folder) of a test
    /// app lie under the system temp folder, so no test reads or writes
    /// the files of the user running it.
    #[test]
    fn a_test_app_keeps_its_files_under_the_temp_folder() {
        let app = app();
        let env = FolderEnv::from_process();
        let home = user_home();
        let files_home = home_or_temp(home.as_deref());

        assert!(app.config_dir.starts_with(std::env::temp_dir()));
        assert_ne!(app.config_dir, env.config_dir(&files_home));
        assert!(app.plugins_folder.starts_with(std::env::temp_dir()));
        assert!(app.shell_integration_dir.starts_with(std::env::temp_dir()));
    }

    /// The shell integration has a folder of its own in the data folder,
    /// never the config folder: zsh would read the user's start files from
    /// there, and programs run in a tab would write theirs into it.
    #[test]
    fn the_shell_integration_folder_is_in_the_data_folder() {
        let app = app();
        let data_dir = Path::new("/home/user/.local/share/otty");

        assert_eq!(
            shell_integration_dir(data_dir),
            PathBuf::from("/home/user/.local/share/otty/shell-integration")
        );
        assert!(!app.shell_integration_dir.starts_with(&app.config_dir));
    }

    /// A `ZDOTDIR` is stale when it names the zsh folder of the
    /// integration or the config folder older tabs gave as `ZDOTDIR`.
    #[test]
    fn the_stale_zdotdirs_are_the_zsh_folder_and_the_config_folder() {
        let folders = otty_zdotdirs(
            Path::new("/home/user/.config/otty"),
            Path::new("/home/user/.local/share/otty"),
        );

        assert_eq!(
            folders,
            [
                PathBuf::from(
                    "/home/user/.local/share/otty/shell-integration/zsh"
                ),
                PathBuf::from("/home/user/.config/otty"),
            ]
        );
    }

    #[test]
    fn without_a_home_the_temp_folder_stands_for_it() {
        let home = Path::new("/home/user");

        assert_eq!(home_or_temp(Some(home)), home);
        assert_eq!(home_or_temp(None), std::env::temp_dir());
    }

    #[test]
    fn the_config_folder_is_otty_in_the_users_config_folder() {
        let env = FolderEnv::unix();

        assert_eq!(
            env.config_dir(Path::new("/home/user")),
            PathBuf::from("/home/user/.config/otty")
        );
    }

    #[test]
    fn the_cache_folder_is_otty_in_the_users_cache_folder() {
        let env = FolderEnv::unix();

        assert_eq!(
            env.cache_dir(Path::new("/home/user")),
            PathBuf::from("/home/user/.cache/otty")
        );
    }

    #[test]
    fn the_data_folder_follows_xdg_data_home_when_it_is_absolute() {
        let home = Path::new("/home/user");
        let data = std::env::current_dir()
            .expect("current directory")
            .join("data");

        assert_eq!(
            FolderEnv::unix().data_dir(home),
            PathBuf::from("/home/user/.local/share/otty")
        );
        assert_eq!(
            FolderEnv::unix().with_xdg_data_home(&data).data_dir(home),
            data.join("otty")
        );
        assert_eq!(
            FolderEnv::unix()
                .with_xdg_data_home("relative")
                .data_dir(home),
            PathBuf::from("/home/user/.local/share/otty")
        );
    }

    #[test]
    fn windows_folders_use_appdata_and_localappdata_with_home_fallbacks() {
        let home = Path::new(r"C:\Users\alice");
        let env = FolderEnv::windows()
            .with_app_data(r"C:\Users\alice\AppData\Roaming")
            .with_local_app_data(r"C:\Users\alice\AppData\Local");

        assert_eq!(
            env.config_dir(home),
            PathBuf::from(r"C:\Users\alice\AppData\Roaming").join("otty")
        );
        assert_eq!(
            env.data_dir(home),
            PathBuf::from(r"C:\Users\alice\AppData\Local").join("otty")
        );
        assert_eq!(
            env.cache_dir(home),
            PathBuf::from(r"C:\Users\alice\AppData\Local")
                .join("otty")
                .join("cache")
        );

        let roaming_only = FolderEnv::windows()
            .with_app_data(r"C:\Users\alice\AppData\Roaming")
            .with_local_app_data("");
        assert_eq!(
            roaming_only.data_dir(home),
            home.join("AppData").join("Local").join("otty")
        );

        let fallback = FolderEnv::windows();
        assert_eq!(
            fallback.config_dir(home),
            home.join("AppData").join("Roaming").join("otty")
        );
        assert_eq!(
            fallback.data_dir(home),
            home.join("AppData").join("Local").join("otty")
        );
        assert_eq!(
            fallback.cache_dir(home),
            home.join("AppData")
                .join("Local")
                .join("otty")
                .join("cache")
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_hidden_entries_are_split_by_commas() {
        assert_eq!(entry_ids(" tealcloud, ,codex "), ["tealcloud", "codex"]);
    }

    /// With several problems the user is told about them in the order
    /// they are read: the state database, the settings, the launches, then
    /// the pinned modes.
    #[test]
    fn start_problems_come_in_the_order_they_are_read() {
        let problems = start_problems(
            Some(String::from("state")),
            Some(String::from("settings")),
            Some(String::from("launches")),
            Some(String::from("modes")),
        );

        assert_eq!(problems, ["state", "settings", "launches", "modes"]);
        assert_eq!(
            start_problems(None, None, Some(String::from("launches")), None),
            ["launches"]
        );
    }

    #[test]
    fn a_start_without_problems_tells_nothing() {
        let mut app = app();

        let _none = app.tell_start_problems(Vec::new());

        assert_eq!(app.notifications.unseen_count(), 0);
        assert_eq!(app.notifications.subscription().units(), 0);
    }

    #[test]
    fn unix_default_shell_uses_shell_env_or_bash_fallback() {
        let never_found = |_: &str| -> Option<PathBuf> {
            panic!("unix should not probe windows shells")
        };

        assert_eq!(
            resolve_default_shell(
                false,
                Some("/bin/zsh"),
                Some(r"C:\Windows\System32\cmd.exe"),
                never_found,
            ),
            "/bin/zsh"
        );
        assert_eq!(
            resolve_default_shell(false, Some(""), None, never_found),
            "/bin/bash"
        );
        assert_eq!(
            resolve_default_shell(false, None, None, never_found),
            "/bin/bash"
        );
    }

    #[test]
    fn windows_default_shell_prefers_shell_then_powershell_then_comspec_then_cmd()
     {
        let pwsh = PathBuf::from(r"C:\Program Files\PowerShell\7\pwsh.exe");
        let powershell = PathBuf::from(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        );

        assert_eq!(
            resolve_default_shell(
                true,
                Some(r"C:\Program Files\Git\bin\bash.exe"),
                Some(r"C:\Windows\System32\cmd.exe"),
                |_| Some(pwsh.clone()),
            ),
            r"C:\Program Files\Git\bin\bash.exe"
        );
        assert_eq!(
            resolve_default_shell(
                true,
                Some(""),
                Some(r"C:\Windows\System32\cmd.exe"),
                |program| (program == "pwsh.exe").then(|| pwsh.clone()),
            ),
            r"C:\Program Files\PowerShell\7\pwsh.exe"
        );
        assert_eq!(
            resolve_default_shell(
                true,
                None,
                Some(r"C:\Windows\System32\cmd.exe"),
                |program| {
                    (program == "powershell.exe").then(|| powershell.clone())
                },
            ),
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
        );
        assert_eq!(
            resolve_default_shell(
                true,
                None,
                Some(r"C:\Windows\System32\cmd.exe"),
                |_| None,
            ),
            r"C:\Windows\System32\cmd.exe"
        );
        assert_eq!(
            resolve_default_shell(true, None, Some(""), |_| None),
            "cmd.exe"
        );
        assert_eq!(
            resolve_default_shell(true, None, None, |_| None),
            "cmd.exe"
        );
    }
}
