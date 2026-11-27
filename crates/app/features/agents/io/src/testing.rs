//! Helpers that the tests of several files share: running a task to its
//! end, writing files, made-up programs to run, and the agents and the
//! providers of the example test plugin of `otty-plugin-host`.

use std::path::{Path, PathBuf};

use iced::Task;
use iced::futures::StreamExt;
use iced::futures::executor::block_on;
use iced_test::runtime::Action;
use iced_test::runtime::task::into_stream;
use otty_app_agents::{AgentList, AgentsIntent};
#[cfg(unix)]
pub(crate) use otty_app_testing::scripts::{
    executable_script, fake_shell, starts,
};
use otty_plugin_host::PartRef;
use otty_plugin_process::fixtures::in_thread_process_with;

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
    let process = in_thread_process_with(
        crate::plugin_readers::engine_setup(&compiled, shell),
        otty_app_plugin_host::plugin_engine,
    );
    let plugins = [crate::plugin_parts::InstalledParts {
        folder: folder.to_path_buf(),
        plugin: otty_plugin_releases::fixtures::installed_in(folder),
        on: on.to_vec(),
    }];

    crate::plugin_readers::readers_now(
        &process,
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
