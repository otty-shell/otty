//! Test-only values shared by the tests of this crate: a manifest, the
//! built test plugins and temporary folders.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use otty_plugin_manifest::{ContractVersion, Environment, Manifest, PartRef};
use semver::Version;

use crate::agents::agent::ReadError;
use crate::agents::prices::{MockPriceList, PriceList};
use crate::agents::provider::{
    Account, AccountKind, AccountUsage, LoginFolder,
};
use crate::calls::{CallBatch, CallKind, CallState};
use crate::engine::PluginEngine;
use crate::https::MockHttpsSend;
use crate::operations::OperationError;
use crate::outside::Outside;
use crate::plugin::LoadedPlugin;
use crate::system_keyring::MockKeyringRead;

/// The manifest of a test plugin with one agent part: every test plugin
/// exports the agent contract.
pub(crate) const TEST_PLUGIN_MANIFEST: &str = r#"
[plugin]
id = "test-plugin"
name = "Test plugin"
version = "1.0.0"
wasm = "plugin.wasm"

[[agents.agent]]
id = "test-agent"
name = "Test agent"
icon = "test.svg"
"#;

/// The manifest of a test plugin with one agent part and two provider
/// parts, each with its own host. The example test plugin's `.wasm` loads
/// with it: it exports both contracts and the language receiver.
pub(crate) const CLOUDS_MANIFEST: &str = r#"
[plugin]
id = "test-plugin"
name = "Test plugin"
version = "1.0.0"
wasm = "plugin.wasm"

[[agents.agent]]
id = "test-agent"
name = "Test agent"
icon = "test.svg"

[[agents.provider]]
id = "test-cloud"
name = "Test cloud"
icon = "cloud.svg"
hosts = ["example.com"]

[[agents.provider]]
id = "other-cloud"
name = "Other cloud"
icon = "other.svg"
hosts = ["example.org"]
"#;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

/// A folder of its own for one test, removed when dropped.
pub(crate) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn new() -> Self {
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let name = format!("otty-plugin-host-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);

        std::fs::create_dir_all(&path).expect("create test dir");

        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The contract version `major.minor`, as a component exports it.
pub(crate) fn contract_version(major: u64, minor: u64) -> ContractVersion {
    ContractVersion::of_export(&Version::new(major, minor, 0))
}

/// `result` with its operation error in debug form, to compare: the
/// values of the bindings it holds, such as SQLite rows, have no
/// `PartialEq`.
pub(crate) fn debug_err<T>(
    result: Result<T, OperationError>,
) -> Result<T, String> {
    result.map_err(|error| format!("{error:?}"))
}

/// Writes `bytes` to `path`, making its folders.
pub(crate) fn write_file(path: &Path, bytes: &[u8]) {
    let folder = path.parent().expect("a folder");

    std::fs::create_dir_all(folder).expect("create the folder");
    std::fs::write(path, bytes).expect("write the file");
}

/// Makes a FIFO, a named pipe, at `path` with the system's `mkfifo`.
/// Opening one to read waits for a writer, so a read that opens it hangs.
#[cfg(unix)]
pub(crate) fn make_fifo(path: &Path) {
    let status = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("mkfifo runs");

    assert!(status.success(), "mkfifo made {}", path.display());
}

/// The built test plugin `name`, such as `spin`, from `tests/fixtures/`.
pub(crate) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.wasm"))
}

/// The built test plugin `name` with the agent contract 0.2 in place of
/// 0.1, written into `folder`: the version is part of each name of the
/// contract's interface, so every name is changed, in bytes of the same
/// length.
pub(crate) fn fixture_with_agent_0_2(name: &str, folder: &Path) -> PathBuf {
    let old = b"otty:agents-agent/agent@0.1.0";
    let new = b"otty:agents-agent/agent@0.2.0";
    let mut bytes = std::fs::read(fixture(name)).expect("a test plugin");

    let mut start = 0;
    while let Some(found) = bytes[start..]
        .windows(old.len())
        .position(|window| window == old)
    {
        let at = start + found;
        bytes[at..at + new.len()].copy_from_slice(new);
        start = at + new.len();
    }

    let path = folder.join(format!("{name}-agent-0.2.wasm"));
    std::fs::write(&path, bytes).expect("write the test plugin");
    path
}

/// The built example test plugin, as an installed plugin folder holds it:
/// `tests/fixtures/example/`, made from `tests/example/` by
/// `scripts/build-test-plugins.sh`.
pub(crate) fn example_copy() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/example")
}

/// The `.wasm` of the built example test plugin.
pub(crate) fn example_wasm() -> PathBuf {
    example_copy().join("example.wasm")
}

/// The environment of the example plugin's tests: `tests/example/home/`
/// is the home folder.
pub(crate) fn example_env() -> Environment {
    Environment::new(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/example/home"),
    )
}

/// The built example test plugin loaded with its own manifest by `engine`
/// for `env`.
pub(crate) fn load_example(
    engine: &PluginEngine,
    env: &Environment,
) -> LoadedPlugin {
    let text = std::fs::read_to_string(example_copy().join("otty-plugin.toml"))
        .expect("the example's manifest");
    let manifest = Manifest::parse(&text).expect("a valid manifest");

    engine
        .load(manifest, &example_wasm(), env)
        .expect("the example loads")
}

/// A test environment whose home folder does not exist.
pub(crate) fn test_env() -> Environment {
    Environment::new(PathBuf::from("/home/test-user"))
}

/// The test plugin `name` loaded with [`TEST_PLUGIN_MANIFEST`] by
/// `engine`.
pub(crate) fn load_fixture(engine: &PluginEngine, name: &str) -> LoadedPlugin {
    let manifest = Manifest::parse(TEST_PLUGIN_MANIFEST).expect("valid");

    engine
        .load(manifest, &fixture(name), &test_env())
        .expect("the test plugin loads")
}

/// An engine whose plugins reach `https` and `keyring` in place of the
/// network and the system keyring.
pub(crate) fn engine_with(
    cache: &TempDir,
    https: MockHttpsSend,
    keyring: MockKeyringRead,
) -> PluginEngine {
    let outside = Outside::new(Box::new(https), Box::new(keyring));

    PluginEngine::with_outside(cache.path().to_path_buf(), outside)
        .expect("engine")
}

/// The example test plugin's `.wasm` loaded with [`CLOUDS_MANIFEST`] by
/// `engine` for `env`.
pub(crate) fn load_clouds_plugin(
    engine: &PluginEngine,
    env: &Environment,
) -> LoadedPlugin {
    let manifest = Manifest::parse(CLOUDS_MANIFEST).expect("valid");

    engine
        .load(manifest, &example_wasm(), env)
        .expect("the test plugin loads")
}

/// Runs `run` with the call state of one call into `part` of `plugin`,
/// as a host operation of that call gets it.
pub(crate) fn in_call<T>(
    plugin: &LoadedPlugin,
    part: &PartRef,
    run: impl FnOnce(&mut CallState) -> T,
) -> T {
    let mut batch = plugin.start_calls(part).expect("a listed part");

    batch
        .call(CallKind::Quick, |store, _| Ok(run(store.data_mut())))
        .expect("the call")
}

/// The manifest of the `programs` test plugin: the agent parts
/// `test-agent` and `other-agent`, and the provider parts `test-provider`
/// and `other-provider`, which read the usage of an account by running
/// a program (issue 29).
pub(crate) const PROGRAMS_MANIFEST: &str = r#"
[plugin]
id = "test-plugin"
name = "Test plugin"
version = "1.0.0"
wasm = "plugin.wasm"

[[agents.agent]]
id = "test-agent"
name = "Test agent"
icon = "test.svg"

[[agents.agent]]
id = "other-agent"
name = "Other agent"
icon = "other.svg"

[[agents.provider]]
id = "test-provider"
name = "Test provider"
icon = "test.svg"
hosts = ["test.example.com"]

[[agents.provider]]
id = "other-provider"
name = "Other provider"
icon = "other.svg"
hosts = ["other.example.com"]
"#;

/// `texts` as owned strings, such as the arguments of a program.
pub(crate) fn strings(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_string()).collect()
}

/// Asserts that `actual` prints as `expected`: the host's WIT types, such
/// as `HostError`, have no `PartialEq`.
#[track_caller]
pub(crate) fn assert_same<T: std::fmt::Debug>(actual: T, expected: T) {
    assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
}

/// The usage the provider part of `batch` of the `programs` test plugin
/// reads for an account found in the profile in `folder`, the way `way`
/// names, such as `run`: the test plugin takes the way from the account's
/// name, and puts what the program answered in the plan. The account's id
/// is its first profile, so the pace of its readings is kept per profile.
// A `ReadError` may hold a need, a record the contract can not box.
#[allow(clippy::result_large_err)]
pub(crate) fn read_by_way(
    batch: &mut CallBatch<'_>,
    folder: &str,
    way: &str,
) -> Result<AccountUsage, ReadError> {
    read_in_profiles(batch, &[("test-agent", folder)], way)
}

/// The usage the provider part of `batch` of the `programs` test plugin
/// reads, the way `way` names, for an account found in `profiles`, each
/// the id of its agent part and its folder. The test plugin reads in the
/// first profile, or in no folder when there is none.
// A `ReadError` may hold a need, a record the contract can not box.
#[allow(clippy::result_large_err)]
pub(crate) fn read_in_profiles(
    batch: &mut CallBatch<'_>,
    profiles: &[(&str, &str)],
    way: &str,
) -> Result<AccountUsage, ReadError> {
    let found_in: Vec<LoginFolder> = profiles
        .iter()
        .map(|(agent, folder)| {
            LoginFolder::Profile((agent.to_string(), folder.to_string()))
        })
        .collect();
    let id = profiles
        .first()
        .map(|(agent, folder)| format!("{agent} {folder}"))
        .unwrap_or_default();
    let account = Account {
        id,
        name: way.to_string(),
        kind: AccountKind::Subscription,
        plan: None,
        found_in,
        needs: Vec::new(),
    };

    batch
        .provider()
        .expect("a provider part")
        .read_usage(&account, &[], &no_prices())
        .expect("the call")
}

/// A price list with no price, for a read that prices nothing.
pub(crate) fn no_prices() -> Arc<dyn PriceList> {
    let mut prices = MockPriceList::new();
    prices.expect_price_of().returning(|_, _| None);

    Arc::new(prices)
}

/// What the program answered, as [`read_by_way`] gave it: the plan, or
/// the error of the part.
// A `ReadError` may hold a need, a record the contract can not box.
#[allow(clippy::result_large_err)]
pub(crate) fn plan_of(
    usage: Result<AccountUsage, ReadError>,
) -> Result<String, String> {
    usage
        .map(|usage| usage.plan.unwrap_or_default())
        .map_err(|error| format!("{error:?}"))
}

/// The `programs` test plugin loaded with [`PROGRAMS_MANIFEST`] by
/// `engine`.
pub(crate) fn load_programs_plugin(engine: &PluginEngine) -> LoadedPlugin {
    load_programs_plugin_with(engine, PROGRAMS_MANIFEST)
}

/// The `programs` test plugin loaded with the manifest `text` by
/// `engine`.
pub(crate) fn load_programs_plugin_with(
    engine: &PluginEngine,
    text: &str,
) -> LoadedPlugin {
    let manifest = Manifest::parse(text).expect("valid");

    engine
        .load(manifest, &fixture("programs"), &test_env())
        .expect("the test plugin loads")
}
