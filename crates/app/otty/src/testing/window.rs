//! A new app for tests, built without reading files, and the states the
//! tests start from.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use otty_app_containers::{
    ActionsIntent, ContainersIntent, LoadedLists, Place, ResourceKind,
    RowAction,
};
use otty_app_domain::mode::Mode;
use otty_app_explorer::{ExplorerIntent, ExplorerMenuAction, FileNode};
use otty_app_i18n::Locale;
use otty_app_login_shell::LoginEnvironment;
use otty_app_modes::{DEFAULT_PINNED, ModesIntent};
use otty_app_notifications::NotificationsIntent;
use otty_app_palette::PaletteIntent;
use otty_app_quick_launch::{
    QuickLaunchFile, QuickLaunchIntent, QuickLaunchSetupOutcome, SshSecretKind,
    SshSecretRequest,
};
use otty_app_settings::{LanguageSetting, SettingsData, SettingsIntent};
use otty_app_slots::Component;
use otty_app_tabs::TabsIntent;
use otty_app_terminal::{TerminalIntent, TerminalWorkspace};
use otty_app_testing::terminal::ScriptedTerminals;
use otty_containers::{EngineKind, fixtures};

use crate::app::{App, PluginIo};
use crate::dispatch;
use crate::message::AppEvent;

/// A real shell without OTTY shell integration: building its session writes
/// no files, and a terminal tab of the tests starts it.
#[cfg(unix)]
pub(crate) const TEST_SHELL_PATH: &str = "/bin/sh";
/// A real shell without OTTY shell integration: building its session writes
/// no files, and a terminal tab of the tests starts it.
#[cfg(target_os = "windows")]
pub(crate) const TEST_SHELL_PATH: &str = "cmd.exe";

/// Saved settings for tests: the defaults, with a shell whose session
/// writes no files, and English, so applying them never switches the
/// language the other tests read their texts in.
pub(crate) fn test_settings() -> SettingsData {
    let mut saved = SettingsData::defaults(TEST_SHELL_PATH);
    saved.set_terminal_shell(String::from(TEST_SHELL_PATH));
    saved.set_language(LanguageSetting::Fixed(Locale::En));

    saved
}

/// A new app as on a first start: the default theme, Terminal mode and the
/// default pinned modes. It opens no state database: what it saves is kept
/// in memory.
pub(crate) fn app() -> App {
    app_with_launches(QuickLaunchFile::default())
}

/// A new app as [`app`] with `launches` read at start.
pub(crate) fn app_with_launches(launches: QuickLaunchFile) -> App {
    app_with_terminal(launches, TerminalWorkspace::new())
}

/// A new app as [`app`] whose terminals have a mock in place of their
/// program, so no shell starts. The returned [`ScriptedTerminals`] decide
/// what each terminal shows next.
pub(crate) fn app_with_scripted_terminals() -> (App, ScriptedTerminals) {
    let terminals = ScriptedTerminals::default();
    let terminal = TerminalWorkspace::starting_terminals_with(Rc::new(
        terminals.starter(),
    ));

    (
        app_with_terminal(QuickLaunchFile::default(), terminal),
        terminals,
    )
}

/// The config folder of a test app: a folder of its own under the system
/// temp folder, never the `~/.config/otty` of the user running the tests.
/// Nothing creates it until a test writes a file there.
pub(crate) fn test_config_dir() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let process = std::process::id();

    std::env::temp_dir()
        .join(format!("otty-app-test-config-{process}-{number}"))
}

/// Tell the user about an error, as the binary does for a feature's
/// outcome: a toast shows `text`.
pub(crate) fn show_toast(app: &mut App, text: &str) {
    let _none = dispatch::dispatch(
        app,
        AppEvent::Notifications(NotificationsIntent::Push(String::from(text))),
    );
}

/// Open the notifications list, as the bell does.
pub(crate) fn open_notification_list(app: &mut App) {
    let _focus = dispatch::dispatch(
        app,
        AppEvent::Notifications(NotificationsIntent::OpenList),
    );
}

/// Open a terminal tab, as New terminal does: its shell starts and its only
/// pane is the focused pane of the tab in front.
///
/// A shell that does not start closes its tab and only logs why, so the
/// warnings are shown in the output of a test that fails.
pub(crate) fn open_terminal_tab(app: &mut App) {
    show_warnings_of_failed_tests();

    let _scroll = dispatch::dispatch(
        app,
        AppEvent::Tabs(TabsIntent::OpenTerminalTab { folder: None }),
    );
}

/// Open a terminal tab, as New terminal does, and return its id.
pub(crate) fn open_shell_tab(app: &mut App) -> u64 {
    open_terminal_tab(app);

    app.tabs.active_tab_id().expect(
        "the shell tab should open; the warning above tells why it did not",
    )
}

/// Open a shell tab and the context menu of its pane, as a right press on
/// the pane does.
pub(crate) fn open_pane_menu(app: &mut App) {
    let tab_id = open_shell_tab(app);
    let (_, pane) = app.terminal.focused_pane().expect("the pane of the tab");
    let terminal_id = app
        .terminal
        .focused_terminal_id()
        .expect("the terminal of the pane");

    let _keyboard = dispatch::dispatch(
        app,
        AppEvent::Terminal(TerminalIntent::OpenContextMenu {
            tab_id,
            pane,
            terminal_id,
        }),
    );
}

/// Open the command palette, as its shortcut does.
pub(crate) fn open_palette(app: &mut App) {
    let _focus =
        dispatch::dispatch(app, AppEvent::Palette(PaletteIntent::Open));
}

/// Open the Settings dialog, as the gear does. The read of the settings
/// file it asks for is not run.
pub(crate) fn open_settings(app: &mut App) {
    let _read =
        dispatch::dispatch(app, AppEvent::Settings(SettingsIntent::Open));
}

/// Type `shell` in the Shell field of the open Settings dialog: an edit
/// that is not saved.
pub(crate) fn edit_the_shell(app: &mut App, shell: &str) {
    let _none = dispatch::dispatch(
        app,
        AppEvent::Settings(SettingsIntent::ShellChanged(String::from(shell))),
    );
}

/// Open the SSH secret prompt, as the check of an SSH launch that needs a
/// password does.
pub(crate) fn open_secret_prompt(app: &mut App) {
    let launch = serde_json::from_value(serde_json::json!({
        "title": "laptop",
        "spec": {"type": "Ssh", "ssh": {"host": "192.168.1.20", "port": 22,
            "user": "ubuntu", "identity_file": null, "extra_args": []}}
    }))
    .expect("the launch should parse");
    let asked = QuickLaunchSetupOutcome::SecretRequired {
        path: vec![String::from("laptop")],
        launch_id: 1,
        command: Box::new(launch),
        request: SshSecretRequest::new(
            SshSecretKind::Password,
            String::from("ubuntu@192.168.1.20:22"),
            false,
        ),
    };

    let _focus = dispatch::dispatch(
        app,
        AppEvent::QuickLaunch(QuickLaunchIntent::SetupCompleted(asked)),
    );
}

/// Open the context menu of the Launches tree, as a right press on its
/// empty area does.
pub(crate) fn open_launch_menu(app: &mut App) {
    let _keyboard = dispatch::dispatch(
        app,
        AppEvent::QuickLaunch(QuickLaunchIntent::BackgroundRightClicked),
    );
}

/// Start naming a new folder in the Launches tree, as New folder does.
pub(crate) fn start_inline_edit(app: &mut App) {
    let _focus = dispatch::dispatch(
        app,
        AppEvent::QuickLaunch(QuickLaunchIntent::HeaderCreateFolder),
    );
}

/// Make the Files tree follow a folder that holds the file `notes.txt`.
/// Nothing is read from disk: the entries are handed in as a read would.
pub(crate) fn follow_files_folder(app: &mut App) {
    let root = PathBuf::from("/tmp/otty-files-overlays");
    let _read = dispatch::dispatch(
        app,
        AppEvent::Explorer(ExplorerIntent::SyncRoot { cwd: root.clone() }),
    );
    let _none = dispatch::dispatch(
        app,
        AppEvent::Explorer(ExplorerIntent::RootLoaded {
            root: root.clone(),
            nodes: vec![FileNode::new(
                String::from("notes.txt"),
                root.join("notes.txt"),
                false,
            )],
        }),
    );
}

/// Open the Files context menu of `notes.txt`, as a right press on its row
/// does.
pub(crate) fn open_files_menu(app: &mut App) {
    follow_files_folder(app);

    let _keyboard = dispatch::dispatch(
        app,
        AppEvent::Explorer(ExplorerIntent::NodeRightClicked {
            path: vec![String::from("notes.txt")],
        }),
    );
}

/// Pick `action` in the open Files context menu of `notes.txt`.
fn choose_in_files_menu(app: &mut App, action: ExplorerMenuAction) {
    open_files_menu(app);

    let _focus = dispatch::dispatch(
        app,
        AppEvent::Explorer(ExplorerIntent::ContextMenuAction(action)),
    );
}

/// Open the Files dialog that asks before `notes.txt` is deleted.
pub(crate) fn open_files_delete_dialog(app: &mut App) {
    choose_in_files_menu(app, ExplorerMenuAction::Delete);
}

/// Start renaming `notes.txt` in the Files tree.
pub(crate) fn start_files_inline_edit(app: &mut App) {
    choose_in_files_menu(app, ExplorerMenuAction::Rename);
}

/// The app in Containers mode with the fixture Docker engine and its lists,
/// in a window of the simulator's default size.
pub(crate) fn containers_app_with_lists() -> App {
    let mut app = app();
    let _search = dispatch::dispatch(
        &mut app,
        AppEvent::Modes(ModesIntent::Select(Mode::Containers)),
    );
    let docker = fixtures::engine(EngineKind::Docker);
    let resources = fixtures::resources(EngineKind::Docker);
    for intent in [
        ContainersIntent::WindowResized(iced::Size::new(1024.0, 768.0)),
        ContainersIntent::DiscoveryFinished(fixtures::discovery(&[
            EngineKind::Docker,
        ])),
        ContainersIntent::ListsLoaded {
            engine: docker.address().clone(),
            lists: LoadedLists {
                containers: Ok(resources.containers().to_vec()),
                images: Ok(resources.images().to_vec()),
                volumes: Ok(resources.volumes().to_vec()),
                networks: Ok(resources.networks().to_vec()),
            },
        },
    ] {
        let _ = app
            .containers
            .reduce(intent, crate::dispatch::containers_ctx());
    }

    app
}

/// The app in Containers mode, in a [`crate::testing::frames::SMALL_WINDOW`],
/// after a search that gave `discovery`: with no engine to use, the main
/// area shows a no-engine card.
pub(crate) fn app_with_card(discovery: otty_containers::Discovery) -> App {
    let mut app = app();
    let _search = dispatch::dispatch(
        &mut app,
        AppEvent::Modes(ModesIntent::Select(Mode::Containers)),
    );
    for intent in [
        ContainersIntent::WindowResized(crate::testing::frames::SMALL_WINDOW),
        ContainersIntent::DiscoveryFinished(discovery),
    ] {
        let _ = app
            .containers
            .reduce(intent, crate::dispatch::containers_ctx());
    }

    app
}

/// The search that finds a refused Podman socket and nothing else, with
/// the Podman command line on this computer.
pub(crate) fn denied_podman_search() -> otty_containers::Discovery {
    fixtures::denied_discovery_with_cli(
        fixtures::PODMAN_SOCKET,
        otty_containers::CandidateSource::Podman,
        None,
        Some("/usr/bin/podman"),
    )
}

/// Open the Pull image dialog over the images of the fixture engine. `app`
/// is a [`containers_app_with_lists`].
pub(crate) fn open_create_dialog(app: &mut App) {
    let engine = fixtures::engine(EngineKind::Docker);
    for intent in [
        ContainersIntent::Open(Place::new(
            engine.address().clone(),
            ResourceKind::Images,
        )),
        ContainersIntent::OpenCreate,
    ] {
        let _ = app
            .containers
            .reduce(intent, crate::dispatch::containers_ctx());
    }
}

/// Open the menu of a container row, at a point inside the table. `app` is
/// as for [`open_create_dialog`].
pub(crate) fn open_row_menu(app: &mut App) {
    let _keyboard = app.containers.reduce(
        ContainersIntent::OpenRowMenu {
            index: 5,
            position: iced::Point::new(400.0, 200.0),
        },
        crate::dispatch::containers_ctx(),
    );
}

/// Ask to confirm the removal of a container, as Remove in its row menu
/// does. `app` is as for [`open_create_dialog`].
pub(crate) fn open_confirm(app: &mut App) {
    open_row_menu(app);
    let _ = app.containers.reduce(
        ContainersIntent::Actions(ActionsIntent::Act(RowAction::Remove)),
        crate::dispatch::containers_ctx(),
    );
}

/// A new app as [`app`] with `launches` read at start and `terminal` as
/// its terminal feature.
fn app_with_terminal(
    launches: QuickLaunchFile,
    terminal: TerminalWorkspace,
) -> App {
    let config_dir = test_config_dir();
    let cache_dir = test_home().join(".cache").join("otty");
    let data_dir = test_home().join(".local").join("share").join("otty");
    // No test app opens a file: what it saves is kept in memory.
    let store = std::sync::Arc::new(otty_app_state::Store::in_memory());
    let plugin_io = PluginIo::in_folders(
        &config_dir,
        &cache_dir,
        &data_dir,
        &store,
        TEST_SHELL_PATH,
    );

    let mut app = App::with_saved(
        test_settings(),
        &DEFAULT_PINNED,
        launches,
        None,
        String::from(TEST_SHELL_PATH),
        config_dir,
        data_dir,
        store,
        std::sync::Arc::from(test_agents()),
        std::sync::Arc::new(test_registry()),
        otty_agents::AgentEnv::new(test_home()),
        terminal,
        plugin_io,
    );
    // No test asks the login shell of the user running it, which would
    // read their start files: this one is not there, so a test that builds
    // the session of a command gets OTTY's own environment at once.
    app.login_env = std::sync::Arc::new(LoginEnvironment::new(
        "/no/such/login-shell",
        std::path::Path::new("/no/such/otty"),
        &test_home(),
    ));

    app
}

/// The agents of a test app: a stand-in for Codex, which a plugin reads.
fn test_agents() -> Vec<Box<dyn otty_agents::Agent>> {
    vec![otty_agents::fixtures::codex_stand_in(&test_home())]
}

/// The registry of a test app: the stand-in for Codex and a made-up
/// provider part.
fn test_registry() -> otty_agents::Registry {
    let agents = test_agents()
        .iter()
        .map(|agent| agent.entry().clone())
        .collect();
    let part = otty_plugin_types::PluginPart::new(
        "example",
        "Example",
        "0.1.0",
        "",
        "example-cloud",
    );
    let cloud = otty_agents::ProviderEntry::new(
        otty_agents::ProviderId::new("example-cloud"),
        "Example Cloud",
        part,
    )
    .with_hosts(["example.com"]);

    otty_agents::Registry::new(agents, vec![cloud])
}

/// The home folder the agents of a test app look at, with OTTY's cache
/// folder in it: a folder under the system temp folder that nothing
/// creates, so no test reads the agents' files of the user running it.
fn test_home() -> PathBuf {
    std::env::temp_dir().join("otty-app-test-no-home")
}

/// Send the warnings of the app to the output the test harness keeps per
/// test and shows when the test fails. Only the first call sets it up.
fn show_warnings_of_failed_tests() {
    let _already_set = env_logger::builder()
        .is_test(true)
        .filter_level(log::LevelFilter::Warn)
        .try_init();
}
