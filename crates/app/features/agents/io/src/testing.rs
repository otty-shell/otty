//! Helpers that the tests of several files share: running a task to its
//! end, writing files, made-up programs to run and the environment of a
//! made-up login shell to find them in, and the agents and the providers
//! of the example test plugin of `otty-plugin-host`, and its parts as
//! Plugins mode hands them to the load.

#[cfg(unix)]
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::Arc;

use iced::Task;
use iced::futures::StreamExt;
use iced::futures::executor::block_on;
use iced_test::runtime::Action;
use iced_test::runtime::task::into_stream;
use otty_app_agents::{AgentList, AgentsIntent};
use otty_app_domain::plugin_load::PartsToLoad;
#[cfg(unix)]
use otty_app_login_shell::{LoginEnvironment, marked_env};
#[cfg(unix)]
pub(crate) use otty_app_testing::scripts::executable_script;
#[cfg(unix)]
use otty_app_testing::scripts::{fake_otty, fake_shell};
#[cfg(unix)]
use otty_app_testing::temp_dir::TempDir;
use otty_plugin_manifest::{Manifest, PartRef};
use otty_plugin_process::fixtures::in_thread_process_with;
use otty_plugin_releases::InstalledFiles;
use otty_plugin_releases::fixtures::installed_in;
use otty_plugin_types::InstalledPlugin;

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
/// the shell `shell`, such as `example-agent usage` in a hidden terminal.
/// The plugin sees `home` as the home folder and no variable.
#[cfg(unix)]
pub(crate) fn agents_and_providers_with_shell(
    home: &Path,
    shell: &str,
) -> (AgentList, crate::plugin_parts::ProviderList) {
    let parts = [
        PartRef::agent(EXAMPLE_AGENT),
        PartRef::provider(EXAMPLE_CLOUD),
    ];

    let loaded = readers_in(&example_copy(), home, &parts, shell);
    (loaded.readers.agents, loaded.providers)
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
        crate::plugin_readers::engine_setup(&compiled, shell, &[]),
        otty_app_plugin_host::plugin_engine,
    );
    let plugins = [parts_to_load(folder, on)];

    crate::plugin_readers::readers_now(
        &process,
        &plugins,
        home.to_path_buf(),
        &[],
        &[],
    )
}

/// The parts `on` of the plugin in `folder` as Plugins mode hands them to
/// the load, installed as OTTY records the folder: the hashes of its files
/// are those of the folder now.
pub(crate) fn parts_to_load(folder: &Path, on: &[PartRef]) -> PartsToLoad {
    parts_to_load_with(folder, installed_in(folder), on)
}

/// The parts `on` of the plugin `plugin` in `folder` as Plugins mode hands
/// them to the load: its manifest and the icons of its parts read from the
/// folder now, as Plugins mode reads them for its list.
pub(crate) fn parts_to_load_with(
    folder: &Path,
    plugin: InstalledPlugin,
    on: &[PartRef],
) -> PartsToLoad {
    let manifest =
        InstalledFiles::read(folder, &plugin).map(|files| files.into_parts().0);
    let icons = manifest
        .as_ref()
        .map(|manifest| part_icons(manifest, folder))
        .unwrap_or_default();

    PartsToLoad {
        folder: folder.to_path_buf(),
        plugin,
        on: on.to_vec(),
        manifest,
        icons,
    }
}

/// The SVG of the icon of each part of `manifest` in `folder`.
fn part_icons(manifest: &Manifest, folder: &Path) -> HashMap<PartRef, Vec<u8>> {
    manifest
        .parts()
        .into_iter()
        .filter_map(|part| {
            let icon = manifest.part(&part)?.icon();
            let svg = std::fs::read(folder.join(icon)).ok()?;
            Some((part, svg))
        })
        .collect()
}

/// The environment of a made-up login shell in `folder`, which never reads
/// the user's start files: its `PATH` is the folder `bin` of `folder`,
/// holding a made-up program for each of `programs`, a name and the body
/// of its `/bin/sh` script.
#[cfg(unix)]
pub(crate) fn login_env_with(
    folder: &TempDir,
    programs: &[(&str, &str)],
) -> Arc<LoginEnvironment> {
    let bin = folder.path().join("bin");
    std::fs::create_dir_all(&bin).expect("the folder is made");
    for (name, body) in programs {
        let _ = executable_script(&bin, name, body);
    }
    let vars =
        BTreeMap::from([(String::from("PATH"), bin.display().to_string())]);
    let shell = fake_shell(folder);
    let binary = fake_otty(folder, &marked_env(&vars));

    Arc::new(LoginEnvironment::new(&shell, &binary, folder.path()))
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
