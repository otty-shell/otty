//! What Plugins mode hands to the load of the plugins into Agents mode,
//! and what the load answers back (spec 2026-11-19-agent-plugins, "How
//! plugins talk to OTTY"): the parts of each plugin that are on, with the
//! files Plugins mode read of it, and the plugins that did not load.

use std::collections::HashMap;
use std::path::PathBuf;

use otty_plugin_manifest::{Manifest, PartRef};
use otty_plugin_types::{InstalledFilesError, InstalledPlugin};

/// The parts of one plugin that are on, in the folder of its installed
/// version, with its manifest and icons as Plugins mode read them for its
/// list: what the binary loads into Agents mode, which reads only the
/// `.wasm` again. A plain bag.
///
/// # Examples
///
/// ```
/// use std::collections::HashMap;
/// use std::path::PathBuf;
///
/// use otty_app_domain::plugin_load::PartsToLoad;
/// use otty_plugin_manifest::PartRef;
/// use otty_plugin_types::fixtures::{example_manifest, installed};
/// use otty_plugin_types::{InstalledFilesError, Source};
///
/// let folder = PathBuf::from("/plugins/example/0.1.0");
/// let parts = PartsToLoad {
///     plugin: installed(
///         &example_manifest("0.1.0"),
///         Source::Local {
///             folder: folder.clone(),
///         },
///     ),
///     folder,
///     on: vec![PartRef::agent("example-agent")],
///     manifest: Err(InstalledFilesError::Changed {
///         file: String::from("otty-plugin.toml"),
///     }),
///     icons: HashMap::new(),
/// };
///
/// assert!(parts.manifest.is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartsToLoad {
    /// The folder of the installed version.
    pub folder: PathBuf,
    /// The record of the plugin the installer keeps, with the hashes its
    /// files must have to load.
    pub plugin: InstalledPlugin,
    /// The parts that are on; the others are not loaded.
    pub on: Vec<PartRef>,
    /// The manifest of the installed version, checked against its hash
    /// when it was read, or why it can not be read, such as files that
    /// changed outside OTTY.
    pub manifest: Result<Manifest, InstalledFilesError>,
    /// The SVG of the icon of each part whose icon could be read.
    pub icons: HashMap<PartRef, Vec<u8>>,
}

/// A plugin the binary could not load into Agents mode: its id and why,
/// such as a `.wasm` that does not match its manifest (issue 17 of spec
/// 2026-11-23-accounts-apart-from-profiles). A plain bag: Plugins mode
/// shows the plugin broken until it loads.
///
/// # Examples
///
/// ```
/// use otty_app_domain::plugin_load::{LoadFailure, PluginLoadFailure};
///
/// let failure = PluginLoadFailure {
///     plugin: String::from("example"),
///     reason: LoadFailure::FilesChanged,
/// };
///
/// assert_eq!(failure.reason, LoadFailure::FilesChanged);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLoadFailure {
    /// The plugin id.
    pub plugin: String,
    /// Why it was not loaded.
    pub reason: LoadFailure,
}

/// Why the binary could not load a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadFailure {
    /// Its manifest or `.wasm` is not the file OTTY installed: it changed
    /// outside OTTY (issue 23 of spec 2026-11-25-agents-review).
    FilesChanged,
    /// The engine refused it, with the host's reason.
    Refused(String),
}
