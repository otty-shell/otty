//! The kind of failure a failed call into a plugin part, or a host
//! operation that failed a read, gives (spec 2026-11-19-agent-plugins,
//! "What the UI shows"). The kind is a plain value of
//! `otty-plugin-types`; the errors it is made of are the host's, so the
//! mapping is here. A host error's text, which may name a path, is left
//! out.

use otty_plugin_types::PluginFailureKind;

use crate::calls::CallError;
use crate::operations::v0_1::otty::host::types::HostError;

impl CallError {
    /// The kind of failure of this call.
    ///
    /// ```
    /// use std::time::Duration;
    ///
    /// use otty_plugin_host::CallError;
    /// use otty_plugin_types::PluginFailureKind;
    ///
    /// let late = CallError::MissedDeadline(Duration::from_secs(2));
    ///
    /// assert_eq!(late.failure_kind(), PluginFailureKind::TooSlow);
    /// ```
    pub fn failure_kind(&self) -> PluginFailureKind {
        match self {
            CallError::MissedDeadline(_) => PluginFailureKind::TooSlow,
            CallError::ProcessStopped(_) => PluginFailureKind::Unreachable,
            _ => PluginFailureKind::Stopped,
        }
    }
}

impl HostError {
    /// The kind of a read the part gave up on because the host operation
    /// failed with this error; its text, which may name a path, is left
    /// out.
    pub fn failure_kind(&self) -> PluginFailureKind {
        let reason = match self {
            HostError::NotAllowed(_) => "host error: not allowed",
            HostError::NotFound(_) => "host error: not found",
            HostError::TooBig(_) => "host error: too big",
            HostError::TimedOut(_) => "host error: timed out",
            HostError::Failed(_) => "host error: failed",
        };

        PluginFailureKind::CouldNotRead(reason)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use otty_plugin_types::{PluginFailure, PluginPart};

    use super::*;

    fn part() -> PluginPart {
        PluginPart::new(
            "example",
            "Example",
            "0.1.0",
            "https://github.com/otty-shell/otty-plugin-example",
            "example-agent",
        )
    }

    /// Spec "What the UI shows": the report names the plugin id, version,
    /// repository, part id, the call and the error kind, and no value.
    #[test]
    fn the_report_names_the_part_the_call_and_the_kind_only() {
        let error = HostError::NotFound(
            "/home/user/.example-agent/secret-session.jsonl".to_string(),
        );
        let failure =
            PluginFailure::new(part(), "read-spend", error.failure_kind());

        let report = failure.report();

        for line in [
            "The plugin Example 0.1.0 could not read.",
            "Plugin: example 0.1.0",
            "Repository: https://github.com/otty-shell/otty-plugin-example",
            "Part: example-agent",
            "Call: read-spend",
            "Error: the plugin could not read what it needs (host error: \
             not found)",
        ] {
            assert!(report.contains(line), "{line} in {report}");
        }
        assert!(!report.contains("secret"), "{report}");
    }

    #[test]
    fn a_missed_deadline_is_too_slow_and_any_other_stop_stopped() {
        let late = CallError::MissedDeadline(Duration::from_secs(2));
        let trap = CallError::Trap("wasm trap: unreachable".to_string());

        assert_eq!(late.failure_kind(), PluginFailureKind::TooSlow);
        assert_eq!(trap.failure_kind(), PluginFailureKind::Stopped);
        // Issue 01 of spec 2026-11-27-plugins-on-trust: a stop caused by
        // another plugin is the process out of reach; a crash during the
        // only running call is this plugin's.
        assert_eq!(
            CallError::ProcessStopped("it ended".to_string()).failure_kind(),
            PluginFailureKind::Unreachable
        );
        assert_eq!(
            CallError::ProcessCrashed("it ended".to_string()).failure_kind(),
            PluginFailureKind::Stopped
        );
        assert_eq!(
            CallError::MemoryCap.failure_kind(),
            PluginFailureKind::Stopped
        );
    }

    #[test]
    fn a_host_error_is_named_by_its_kind_only() {
        let kinds = [
            HostError::NotAllowed("~/.ssh".to_string()),
            HostError::TooBig("8 MiB".to_string()),
            HostError::TimedOut("10 s".to_string()),
            HostError::Failed("no".to_string()),
        ]
        .map(|error| error.failure_kind());

        assert_eq!(
            kinds,
            [
                PluginFailureKind::CouldNotRead("host error: not allowed"),
                PluginFailureKind::CouldNotRead("host error: too big"),
                PluginFailureKind::CouldNotRead("host error: timed out"),
                PluginFailureKind::CouldNotRead("host error: failed"),
            ]
        );
    }
}
