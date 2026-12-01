//! Test-only values shared by the tests of this crate: a made-up plugin
//! written to a temporary folder for the test host.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The manifest of the made-up plugin: an agent part with the program
/// `made-up`, and a provider part that reads the logins of the agent
/// part's profiles.
pub(crate) const MANIFEST: &str = r#"
[plugin]
id = "made-up"
name = "Made up"
version = "0.1.0"
wasm = "made-up.wasm"

[[agents.agent]]
id = "made-up-agent"
name = "Made-up agent"
icon = "agent.svg"
program = "made-up"

[[agents.provider]]
id = "made-up-cloud"
name = "Made-up cloud"
icon = "cloud.svg"
hosts = ["example.com"]

[[agents.provider.logins]]
agent = "made-up-agent"
folder_env = "MADE_UP_HOME"
log_in = true
"#;

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(0);

/// The made-up plugin in a folder of its own, removed when dropped: its
/// manifest and the files of its `fixtures/`.
pub(crate) struct MadeUpPlugin {
    folder: PathBuf,
}

impl MadeUpPlugin {
    /// The plugin's folder.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// The plugin with no fixture yet.
    pub(crate) fn new() -> Self {
        let number = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
        let name = format!("otty-plugin-sdk-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);

        std::fs::create_dir_all(folder.join("fixtures")).expect("the folder");
        std::fs::write(folder.join("otty-plugin.toml"), MANIFEST)
            .expect("the manifest");

        Self { folder }
    }

    /// Writes the fixture `relative` of the home folder.
    pub(crate) fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.join("fixtures").join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("the fixture's folder");
        }

        std::fs::write(&path, bytes).expect("the fixture");

        path.canonicalize().expect("a written fixture")
    }
}

impl Drop for MadeUpPlugin {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
