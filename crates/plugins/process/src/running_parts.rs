//! The handles of a loaded plugin that tell how it runs, as the app keeps
//! them after a load: its log and the health of each of its called parts.

use otty_plugin_host::PluginLog;
use otty_plugin_manifest::PartRef;

use crate::part_health::PartHealth;

/// One loaded plugin: its log and the health of each of its parts that was
/// loaded, as a [`CalledPart`](crate::CalledPart) counts it. The load of
/// the agent and provider parts makes it, and the watch of Plugins mode
/// keeps it, shows it as snapshots and starts a paused part again. A plain
/// bag of shared handles: one type for both, so nothing copies it field by
/// field (issue 08 of spec 2026-11-27-agents-review-followups).
///
/// # Examples
///
/// ```
/// use otty_plugin_host::PluginLog;
/// use otty_plugin_manifest::PartRef;
/// use otty_plugin_process::{PartHealth, RunningParts};
///
/// let running = RunningParts {
///     plugin: String::from("example"),
///     log: PluginLog::default(),
///     parts: vec![(PartRef::agent("example-agent"), PartHealth::default())],
/// };
///
/// assert!(!running.parts[0].1.is_paused());
/// ```
#[derive(Debug, Clone)]
pub struct RunningParts {
    /// The plugin id.
    pub plugin: String,
    /// What the plugin writes to its log.
    pub log: PluginLog,
    /// Each loaded part with its health.
    pub parts: Vec<(PartRef, PartHealth)>,
}
