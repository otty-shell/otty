//! Test-only values shared by the tests of this crate: temporary folders,
//! author files and the built example test plugin of `otty-plugin-host`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A full commit of the tests.
pub(crate) const COMMIT_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
/// Another full commit of the tests.
pub(crate) const COMMIT_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
/// A third full commit of the tests.
pub(crate) const COMMIT_C: &str = "cccccccccccccccccccccccccccccccccccccccc";

/// The version of the example test plugin's manifest.
pub(crate) const EXAMPLE_VERSION: &str = "0.1.11";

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
        let name =
            format!("otty-plugin-registry-{}-{number}", std::process::id());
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

/// The author file of the example plugin with `versions`, each a version
/// and its commit, in that order. The last `[[versions]]` ends the text,
/// so a test may add `yanked` or `blocked` to it.
pub(crate) fn entry_text(versions: &[(&str, &str)]) -> String {
    let mut text = String::from(
        "name = \"Example\"\ndescription = \"A made-up plugin.\"\nrepository \
         = \"https://github.com/otty-shell/otty-plugin-example\"\n",
    );

    for (version, commit) in versions {
        text.push_str(&format!(
            "\n[[versions]]\nversion = \"{version}\"\ncommit = \"{commit}\"\n"
        ));
    }

    text
}

/// The example plugin's author file with `versions`, parsed.
pub(crate) fn entry(versions: &[(&str, &str)]) -> crate::Entry {
    crate::Entry::parse("example", &entry_text(versions)).expect("valid")
}

/// The built example test plugin of `otty-plugin-host`: its manifest,
/// `.wasm` and icons.
pub(crate) fn example_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/example")
}

/// The `.wasm` of the example test plugin.
pub(crate) fn example_wasm() -> PathBuf {
    example_folder().join("example.wasm")
}

/// A plugin folder in `folder` with the example plugin's manifest, with
/// the first `from` replaced by `to`, and its icons.
pub(crate) fn source_with(folder: &Path, from: &str, to: &str) -> PathBuf {
    let source = folder.join("source");
    std::fs::create_dir_all(&source).expect("create the source");
    for name in ["example-agent.svg", "example-cloud.svg"] {
        std::fs::copy(example_folder().join(name), source.join(name))
            .expect("copy an icon");
    }

    let manifest =
        std::fs::read_to_string(example_folder().join("otty-plugin.toml"))
            .expect("the example manifest")
            .replace("\r\n", "\n");
    assert!(manifest.contains(from), "the manifest holds {from:?}");
    std::fs::write(
        source.join("otty-plugin.toml"),
        manifest.replacen(from, to, 1),
    )
    .expect("write the manifest");

    source
}
