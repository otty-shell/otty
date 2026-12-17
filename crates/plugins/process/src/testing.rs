//! Test helpers of the crate: a temporary folder and the minimal test
//! plugin of `otty-plugin-host`, loaded in a plugin process on threads of
//! the test.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use otty_plugin_host::agents::provider::AccountUsage;
use otty_plugin_manifest::{Environment, Manifest};

use crate::client::PluginProcess;
use crate::fixtures::in_thread_process;
use crate::running_plugin::RunningPlugin;

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

/// The manifest the minimal test plugin loads with: one agent part,
/// `test-agent`.
pub(crate) const MINIMAL_MANIFEST: &str = r#"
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

/// A folder removed when the test ends.
pub(crate) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn new() -> Self {
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let name =
            format!("otty-plugin-process-{}-{number}", std::process::id());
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

/// The minimal test plugin, loaded in a process of its own whose cache is
/// `cache`.
pub(crate) fn load_minimal(cache: &TempDir) -> RunningPlugin {
    let process = in_thread_process(cache.path());

    load_minimal_in(&process)
}

/// The minimal test plugin, loaded in `process`.
pub(crate) fn load_minimal_in(process: &PluginProcess) -> RunningPlugin {
    let manifest = Manifest::parse(MINIMAL_MANIFEST).expect("valid");
    let wasm = std::fs::read(host_fixture("minimal")).expect("the .wasm");
    let env = Environment::new(PathBuf::from("/home/test-user"));

    process.load_wasm(manifest, wasm, &env).expect("loaded")
}

/// The built test plugin `name` of `otty-plugin-host`.
pub(crate) fn host_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../host/tests/fixtures")
        .join(format!("{name}.wasm"))
}

/// Usage with nothing in it.
pub(crate) fn empty_usage() -> AccountUsage {
    AccountUsage {
        windows: Vec::new(),
        credits: None,
        extra_usage: None,
        left: None,
        key_limit: None,
        spent_this_month: None,
        plan: None,
        recorded_at_ms: None,
        missing: Vec::new(),
    }
}
