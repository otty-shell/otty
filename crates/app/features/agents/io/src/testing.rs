//! Helpers that the tests of several files share: running a task to its
//! end, writing files, made-up programs to run, and the agents and the
//! providers of the example test plugin of `otty-plugin-host`.

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;

use iced::Task;
use iced::futures::StreamExt;
use iced::futures::executor::block_on;
use iced_test::runtime::Action;
use iced_test::runtime::task::into_stream;
#[cfg(unix)]
use otty_agents::AgentCommand;
use otty_app_agents::{AgentList, AgentsIntent};
#[cfg(unix)]
use otty_app_testing::temp_dir::TempDir;
use otty_plugin_host::PartRef;

/// The agent part of the example plugin.
pub(crate) const EXAMPLE_AGENT: &str = "example-agent";
/// The provider part of the example plugin.
pub(crate) const EXAMPLE_CLOUD: &str = "example-cloud";

/// The folder next to the test binary its compiled plugins are kept in,
/// so the plugin is compiled once for all the tests, not in each.
const COMPILED_FOLDER: &str = "otty-agents-io-compiled-plugins";

/// The built example test plugin of `otty-plugin-host`, a copy of the
/// plugin template, as an installed plugin folder holds it: its manifest,
/// its `.wasm` and its icons.
pub(crate) fn example_copy() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../plugins/host/tests/fixtures/example")
}

/// An empty price list: the agent parts price no answer whose cost the
/// agent did not write.
pub(crate) fn no_prices() -> std::sync::Arc<otty_agents::ApiPrices> {
    std::sync::Arc::new(otty_agents::ApiPrices::default())
}

/// The agents of Agents mode with the example plugin installed, loaded as
/// the app loads it: its agent part Example Agent. The plugin sees `home`
/// as the home folder and no variable; nothing it starts runs, since the
/// shell is not there.
pub(crate) fn agents_with_example(home: &Path) -> AgentList {
    readers_of(home, &[PartRef::agent(EXAMPLE_AGENT)], "/no/such/shell")
        .readers
        .agents
}

/// The provider part Example Cloud of the example plugin, loaded as the
/// app loads it, with no agent part on. The plugin sees `home` as the home
/// folder and no variable.
pub(crate) fn providers_with_example(
    home: &Path,
) -> crate::plugin_parts::ProviderList {
    readers_of(home, &[PartRef::provider(EXAMPLE_CLOUD)], "/no/such/shell")
        .providers
}

/// The agent part and the provider part of the example plugin, loaded as
/// the app loads them, whose programs and hidden terminals start through
/// the shell `shell`. Its provider part may also run `example-agent usage`
/// in a hidden terminal: the copy of the plugin in `home` declares it. The
/// plugin sees `home` as the home folder and no variable.
#[cfg(unix)]
pub(crate) fn agents_and_providers_with_shell(
    home: &Path,
    shell: &str,
) -> (AgentList, crate::plugin_parts::ProviderList) {
    let copy = example_copy_with_usage(&home.join("example-with-usage"));
    let parts = [
        PartRef::agent(EXAMPLE_AGENT),
        PartRef::provider(EXAMPLE_CLOUD),
    ];

    let loaded = readers_in(&copy, home, &parts, shell);
    (loaded.readers.agents, loaded.providers)
}

/// A copy of the built example plugin in `folder` whose manifest also
/// lets the provider part run `example-agent usage` in a hidden terminal,
/// as a plugin that reads a login with no key that way declares it.
#[cfg(unix)]
fn example_copy_with_usage(folder: &Path) -> PathBuf {
    let built = example_copy();
    std::fs::create_dir_all(folder).expect("the folder of the copy");
    for name in ["example.wasm", "example-agent.svg", "example-cloud.svg"] {
        std::fs::copy(built.join(name), folder.join(name))
            .expect("a file of the plugin");
    }

    let manifest = std::fs::read_to_string(built.join("otty-plugin.toml"))
        .expect("the manifest");
    let sites = "http = [\"api.example.com\"]\n";
    let usage = "\n[[agents.provider.permissions.terminal]]\n\
                 program = \"example-agent\"\nargs = [\"usage\"]\n";
    assert!(manifest.contains(sites), "the provider part's sites");
    std::fs::write(
        folder.join("otty-plugin.toml"),
        manifest.replacen(sites, &format!("{sites}{usage}"), 1),
    )
    .expect("the manifest of the copy");

    folder.to_path_buf()
}

/// The readers of the parts `on` of the example plugin. The plugin starts
/// its programs through `shell`.
fn readers_of(
    home: &Path,
    on: &[PartRef],
    shell: &str,
) -> crate::plugin_readers::LoadedReaders {
    readers_in(&example_copy(), home, on, shell)
}

/// The readers of the parts `on` of the plugin in `folder`, loaded as the
/// app loads them. The plugin sees `home` as the home folder and starts
/// its programs through `shell`.
fn readers_in(
    folder: &Path,
    home: &Path,
    on: &[PartRef],
    shell: &str,
) -> crate::plugin_readers::LoadedReaders {
    let compiled = std::env::current_exe()
        .ok()
        .and_then(|binary| Some(binary.parent()?.join(COMPILED_FOLDER)))
        .expect("the folder of the test binary");
    let engine = crate::plugin_readers::plugin_engine(&compiled, shell)
        .expect("the engine");
    let plugins = [crate::plugin_parts::InstalledParts {
        folder: folder.to_path_buf(),
        plugin: otty_plugin_releases::fixtures::installed_in(folder),
        on: on.to_vec(),
    }];

    crate::plugin_readers::readers_now(
        &engine,
        &plugins,
        home.to_path_buf(),
        &[],
        |_| None,
        &[],
    )
}

/// Run `task` to its end and return the intents it answers with.
pub(crate) fn run(task: Task<AgentsIntent>) -> Vec<AgentsIntent> {
    run_all(task)
}

/// Run `task`, which answers once, to its end and return its answer.
pub(crate) fn run_task<T: Send + 'static>(task: Task<T>) -> T {
    run_all(task).pop().expect("an answer")
}

/// Run `task` to its end and return what it answers with.
fn run_all<T: Send + 'static>(task: Task<T>) -> Vec<T> {
    let stream = into_stream(task).expect("a task");
    let actions: Vec<Action<T>> = block_on(stream.collect());

    actions
        .into_iter()
        .filter_map(|action| match action {
            Action::Output(intent) => Some(intent),
            _ => None,
        })
        .collect()
}

/// Write `text` to the file at `path`, making its folders.
pub(crate) fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a parent"))
        .expect("the folder is made");
    std::fs::write(path, text).expect("the file is written");
}

/// Write an executable `/bin/sh` script with `body` at `name` in `folder`.
///
/// The file is written by a `/bin/sh` child, not by the test process. A
/// file the test process writes is open for writing for a moment, and
/// another test thread that starts a program then may copy that open file
/// into its child; running the script fails with "Text file busy" until
/// that child has started its program. Here no thread of the test process
/// ever holds the file open for writing, so it can always be run.
#[cfg(unix)]
pub(crate) fn executable_script(
    folder: &Path,
    name: &str,
    body: &str,
) -> PathBuf {
    let path = folder.join(name);
    let text = format!("#!/bin/sh\n{body}\n");

    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg("printf '%s' \"$2\" > \"$1\"")
        .arg("sh")
        .arg(&path)
        .arg(&text)
        .status()
        .expect("the script should be written");
    assert!(status.success(), "the script should be written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("the script should be executable");

    path
}

/// A made-up shell in `folder`: it checks that it was started as a login
/// and interactive shell and runs the script with `/bin/sh`, so the user's
/// own start files are never read. Each start adds a line to `starts` in
/// the folder, which [`starts`] counts.
#[cfg(unix)]
pub(crate) fn fake_shell(folder: &TempDir) -> String {
    let starts = folder.path().join("starts");
    let body = format!(
        "echo started >> '{}'\n\
         [ \"$1\" = -l ] && [ \"$2\" = -i ] && [ \"$3\" = -c ] || exit 2\n\
         exec /bin/sh -c \"$4\"",
        starts.display()
    );

    executable_script(folder.path(), "fake-shell", &body)
        .display()
        .to_string()
}

/// How many times the [`fake_shell`] of `folder` was started.
#[cfg(unix)]
pub(crate) fn starts(folder: &TempDir) -> usize {
    std::fs::read_to_string(folder.path().join("starts"))
        .map_or(0, |text| text.lines().count())
}

/// A made-up agent program in `folder` that runs `body`.
#[cfg(unix)]
pub(crate) fn agent(folder: &TempDir, body: &str) -> AgentCommand {
    let path = executable_script(folder.path(), "agent", body);

    AgentCommand::new(path.display().to_string())
}

/// Whether a process with `pid` still exists.
#[cfg(unix)]
pub(crate) fn is_running(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
