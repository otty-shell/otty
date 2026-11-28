//! The live handles of what runs, kept apart from Plugins mode: the log
//! and the health of each loaded part of every running plugin, and the
//! health of the plugin process. They change in the background, so the
//! mode never holds them: it is sent a snapshot of plain copies when they
//! changed (issue 05 of spec 2026-11-27-agents-review-followups), and Try
//! again reaches the part through here.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use otty_app_plugins::{PluginsSnapshot, RunningPart, RunningPlugin};
use otty_plugin_host::{PartHealth, PluginLog};
use otty_plugin_manifest::PartRef;
use otty_plugin_process::ProcessHealth;

/// One loaded plugin as the binary gives it after a load: its log and the
/// health of each of its loaded parts. A plain bag of shared handles.
#[derive(Debug, Clone)]
pub struct WatchedPlugin {
    /// The plugin id.
    pub plugin: String,
    /// What the plugin writes to its log.
    pub log: PluginLog,
    /// Each loaded part with its health.
    pub parts: Vec<(PartRef, PartHealth)>,
}

/// The running plugins and the plugin process, and the snapshot of them
/// Plugins mode was last given. The binary asks [`PluginsWatch::changed`]
/// after every update, as the window draws again after each, so the page
/// is as fresh as the window.
///
/// # Example
///
/// ```
/// use otty_app_plugins_io::PluginsWatch;
/// use otty_plugin_process::ProcessHealth;
///
/// let mut watch = PluginsWatch::new(ProcessHealth::default());
///
/// assert_eq!(watch.changed(), None);
/// ```
#[derive(Debug)]
pub struct PluginsWatch {
    process: ProcessHealth,
    plugins: Vec<Watched>,
    shown: PluginsSnapshot,
    is_new: bool,
}

impl PluginsWatch {
    /// Watches `process`, the plugin process, with no plugin running yet.
    pub fn new(process: ProcessHealth) -> Self {
        Self {
            process,
            plugins: Vec::new(),
            shown: PluginsSnapshot::default(),
            is_new: false,
        }
    }

    /// Watches `plugins`, the plugins of the latest load, in place of the
    /// ones before; the next [`PluginsWatch::changed`] gives their
    /// snapshot.
    pub fn watch(&mut self, plugins: Vec<WatchedPlugin>) {
        self.plugins = plugins.into_iter().map(Watched::new).collect();
        self.is_new = true;
    }

    /// Try again of the part `part` of the plugin `plugin`: its count of
    /// failed reads starts from zero. A part that does not run is left.
    pub fn try_again(&self, plugin: &str, part: &PartRef) {
        let health = self
            .plugins
            .iter()
            .filter(|watched| watched.handles.plugin == plugin)
            .flat_map(|watched| &watched.handles.parts)
            .find(|(loaded, _)| loaded == part)
            .map(|(_, health)| health);

        if let Some(health) = health {
            health.try_again();
        }
    }

    /// A new snapshot for Plugins mode when something changed since the
    /// last one: a plugin wrote to its log, a part paused, ran again or
    /// failed a call, the plugin process stopped or may start, or a load
    /// gave other plugins. `None` when nothing changed.
    pub fn changed(&mut self) -> Option<PluginsSnapshot> {
        if !self.is_changed() {
            return None;
        }

        let snapshot = self.snapshot();
        self.shown = snapshot.clone();
        self.is_new = false;

        Some(snapshot)
    }

    /// Whether the handles differ from the snapshot last given. A log is
    /// read only when its listener told of a write, since it holds up to
    /// 64 KiB.
    fn is_changed(&self) -> bool {
        if self.is_new || self.process.stop() != self.shown.process_stop {
            return true;
        }

        self.plugins
            .iter()
            .zip(&self.shown.running)
            .any(|(watched, shown)| watched.is_changed_from(shown))
    }

    /// The plain copies of the handles now.
    fn snapshot(&self) -> PluginsSnapshot {
        PluginsSnapshot {
            running: self.plugins.iter().map(Watched::snapshot).collect(),
            process_stop: self.process.stop(),
        }
    }
}

/// One watched plugin: its handles, and whether its log was written since
/// its last snapshot, as its log listener tells.
#[derive(Debug)]
struct Watched {
    handles: WatchedPlugin,
    is_written: Arc<AtomicBool>,
}

impl Watched {
    /// Watches `handles`: the log listener marks each write.
    fn new(handles: WatchedPlugin) -> Self {
        let is_written = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&is_written);

        handles.log.set_listener(Arc::new(move |_| {
            told.store(true, Ordering::Relaxed);
        }));

        Self {
            handles,
            is_written,
        }
    }

    /// Whether the log was written or a part changed since `shown`, the
    /// snapshot of this plugin last given.
    fn is_changed_from(&self, shown: &RunningPlugin) -> bool {
        if self.is_written.load(Ordering::Relaxed) {
            return true;
        }

        self.handles.parts.iter().zip(&shown.parts).any(
            |((_, health), part)| {
                health.is_paused() != part.is_paused
                    || health.last_failure() != part.last_failure
            },
        )
    }

    /// The plain copy of this plugin now. The mark of a write is cleared
    /// before the log is read, so a write meanwhile is seen next time.
    fn snapshot(&self) -> RunningPlugin {
        self.is_written.store(false, Ordering::Relaxed);

        let parts = self
            .handles
            .parts
            .iter()
            .map(|(part, health)| RunningPart {
                part: part.clone(),
                is_paused: health.is_paused(),
                last_failure: health.last_failure(),
            })
            .collect();

        RunningPlugin {
            plugin: self.handles.plugin.clone(),
            log: self.handles.log.text(),
            parts,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use otty_plugin_host::fixtures::paused_health;
    use otty_plugin_host::{
        LastFailure, PluginFailure, PluginFailureKind, PluginPart,
    };
    use otty_plugin_process::ProcessStop;

    use super::*;

    fn agent() -> PartRef {
        PartRef::agent("example-agent")
    }

    fn provider() -> PartRef {
        PartRef::provider("example-cloud")
    }

    /// The template plugin running with `log`, its agent part with
    /// `agent_health` and its provider part healthy.
    fn example(log: &PluginLog, agent_health: &PartHealth) -> WatchedPlugin {
        WatchedPlugin {
            plugin: String::from("example"),
            log: log.clone(),
            parts: vec![
                (agent(), agent_health.clone()),
                (provider(), PartHealth::default()),
            ],
        }
    }

    fn read_usage_failure() -> PluginFailure {
        let part = PluginPart::new(
            "example",
            "Example",
            "0.1.0",
            "https://github.com/otty-shell/otty-plugin-example",
            "example-agent",
        );

        PluginFailure::new(part, "read-usage", PluginFailureKind::TooSlow)
    }

    /// A load gives the mode the log, the paused parts with their last
    /// failures and why the plugin process stopped, as plain copies.
    #[test]
    fn a_load_gives_a_snapshot_of_what_runs() {
        let at = SystemTime::UNIX_EPOCH;
        let log = PluginLog::new();
        log.push(b"started\n");
        let health = paused_health();
        health.remember_failure(&read_usage_failure(), at);
        let mut watch =
            PluginsWatch::new(ProcessHealth::stopped(ProcessStop::TooOften));

        watch.watch(vec![example(&log, &health)]);
        let snapshot = watch.changed().expect("a snapshot");

        assert_eq!(
            snapshot,
            PluginsSnapshot {
                running: vec![RunningPlugin {
                    plugin: String::from("example"),
                    log: String::from("started\n"),
                    parts: vec![
                        RunningPart {
                            part: agent(),
                            is_paused: true,
                            last_failure: Some(LastFailure::new(
                                read_usage_failure(),
                                at
                            )),
                        },
                        RunningPart {
                            part: provider(),
                            is_paused: false,
                            last_failure: None,
                        },
                    ],
                }],
                process_stop: Some(ProcessStop::TooOften),
            }
        );
    }

    /// Nothing changed since the last snapshot: none is sent, and the
    /// mode is not told again after each update.
    #[test]
    fn nothing_changed_gives_no_snapshot() {
        let log = PluginLog::new();
        let mut watch = PluginsWatch::new(ProcessHealth::default());
        watch.watch(vec![example(&log, &PartHealth::default())]);

        let first = watch.changed();
        let again = watch.changed();

        assert!(first.is_some());
        assert_eq!(again, None);
    }

    /// A write to the log of a running plugin gives a new snapshot with
    /// the new text.
    #[test]
    fn a_log_write_gives_a_new_snapshot() {
        let log = PluginLog::new();
        let mut watch = PluginsWatch::new(ProcessHealth::default());
        watch.watch(vec![example(&log, &PartHealth::default())]);
        let _first = watch.changed();

        log.push(b"read usage\n");
        let snapshot = watch.changed().expect("a snapshot");

        assert_eq!(snapshot.running[0].log, "read usage\n");
        assert_eq!(watch.changed(), None);
    }

    /// A part that pauses after three failed reads, or that fails a call,
    /// gives a new snapshot.
    #[test]
    fn a_part_that_pauses_or_fails_gives_a_new_snapshot() {
        let log = PluginLog::new();
        let health = PartHealth::default();
        let mut watch = PluginsWatch::new(ProcessHealth::default());
        watch.watch(vec![example(&log, &health)]);
        let _first = watch.changed();

        for _ in 0..3 {
            health.failed();
        }
        let paused = watch.changed().expect("a snapshot");
        health.remember_failure(&read_usage_failure(), SystemTime::UNIX_EPOCH);
        let failed = watch.changed().expect("a snapshot");

        assert!(paused.running[0].parts[0].is_paused);
        assert!(failed.running[0].parts[0].last_failure.is_some());
    }

    /// Try again starts the paused part, and the next snapshot shows it
    /// running; the plugin's other part is left as it was.
    #[test]
    fn try_again_starts_the_paused_part() {
        let log = PluginLog::new();
        let health = paused_health();
        let mut watch = PluginsWatch::new(ProcessHealth::default());
        watch.watch(vec![example(&log, &health)]);
        let _first = watch.changed();

        watch.try_again("example", &agent());
        let snapshot = watch.changed().expect("a snapshot");

        assert!(!health.is_paused());
        assert!(!snapshot.running[0].parts[0].is_paused);
    }

    /// Try again of a part of another plugin starts nothing.
    #[test]
    fn try_again_of_another_plugin_starts_nothing() {
        let log = PluginLog::new();
        let health = paused_health();
        let mut watch = PluginsWatch::new(ProcessHealth::default());
        watch.watch(vec![example(&log, &health)]);

        watch.try_again("example-fork", &agent());

        assert!(health.is_paused());
    }

    /// A load with no plugin after one with a plugin gives an empty
    /// snapshot: the plugin runs no more.
    #[test]
    fn a_new_load_gives_its_own_snapshot() {
        let log = PluginLog::new();
        let mut watch = PluginsWatch::new(ProcessHealth::default());
        watch.watch(vec![example(&log, &PartHealth::default())]);
        let _first = watch.changed();

        watch.watch(Vec::new());
        let snapshot = watch.changed().expect("a snapshot");

        assert_eq!(snapshot, PluginsSnapshot::default());
    }
}
