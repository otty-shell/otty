//! A made-up plugin folder as an install of it records it, for the tests
//! of other crates, such as Agents mode. Only with the `fixtures`
//! feature, which only test builds turn on. The other made-up plugin
//! records are in `otty_plugin_types::fixtures`.

use std::collections::BTreeMap;
use std::path::Path;

use otty_plugin_manifest::Manifest;
use otty_plugin_types::{InstalledPlugin, Source};

use crate::package::{MANIFEST_FILE, hashes_of};

/// The plugin in the folder `folder` as the installer records it after
/// an install of that folder: from the folder, all its parts on, with the
/// SHA-256 of its manifest, its `.wasm` and the icons it holds, so
/// [`InstalledFiles::read`](crate::InstalledFiles::read) reads it.
///
/// # Panics
///
/// When the folder holds no valid manifest or no `.wasm`.
pub fn installed_in(folder: &Path) -> InstalledPlugin {
    let manifest =
        std::fs::read(folder.join(MANIFEST_FILE)).expect("the manifest");
    let text = String::from_utf8(manifest.clone()).expect("a text manifest");
    let parsed = Manifest::parse(&text).expect("a valid manifest");
    let source = Source::Local {
        folder: folder.to_path_buf(),
    };
    let tag = parsed.plugin().version().to_string();
    let mut plugin = InstalledPlugin::new(&parsed, source, &tag);

    let wasm = std::fs::read(folder.join(plugin.wasm())).expect("the .wasm");
    let mut files = BTreeMap::from([
        (MANIFEST_FILE.to_string(), manifest),
        (plugin.wasm().to_string(), wasm),
    ]);
    for part in parsed.parts() {
        let Some(icon) = parsed.part(&part).map(|part| part.icon()) else {
            continue;
        };
        if let Ok(bytes) = std::fs::read(folder.join(icon)) {
            files.insert(icon.to_string(), bytes);
        }
    }
    plugin.record_hashes(&tag, hashes_of(&files));

    plugin
}
