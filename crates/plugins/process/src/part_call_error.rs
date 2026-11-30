//! Why a call into a part through the plugin process failed: the call
//! itself failed in the engine, or the process stopped under it (issue 01
//! of spec 2026-11-27-plugins-on-trust). Only the process knows of its
//! stops, so they are its own kinds next to the engine's [`CallError`].

use otty_plugin_host::CallError;
use otty_plugin_types::PluginFailureKind;

/// Why a call into a part through the plugin process failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PartCallError {
    /// The call failed in the engine: a trap, a missed deadline, the
    /// memory cap, or a part the plugin does not have.
    #[error("{0}")]
    Call(#[from] CallError),
    /// The plugin process stopped while the call ran because of another
    /// plugin, or could not be reached; OTTY starts it again. It does not
    /// count against the part.
    #[error("The plugin process stopped: {0}")]
    ProcessStopped(String),
    /// The plugin process crashed while this call, the only one running,
    /// ran: the call is taken for the cause and counts against the part.
    #[error("The plugin process crashed during the call: {0}")]
    ProcessCrashed(String),
}

impl PartCallError {
    /// The kind of failure of this call: a stop caused by another plugin
    /// is the process out of reach; a crash during the only running call
    /// is this plugin's.
    ///
    /// ```
    /// use otty_plugin_process::PartCallError;
    /// use otty_plugin_types::PluginFailureKind;
    ///
    /// let stopped = PartCallError::ProcessStopped("it ended".to_string());
    ///
    /// assert_eq!(stopped.failure_kind(), PluginFailureKind::Unreachable);
    /// ```
    pub fn failure_kind(&self) -> PluginFailureKind {
        match self {
            Self::Call(error) => error.failure_kind(),
            Self::ProcessStopped(_) => PluginFailureKind::Unreachable,
            _ => PluginFailureKind::Stopped,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_stop_by_another_plugin_is_unreachable_and_a_crash_stopped() {
        let late = PartCallError::Call(CallError::MissedDeadline(
            Duration::from_secs(2),
        ));

        assert_eq!(
            PartCallError::ProcessStopped("it ended".to_string())
                .failure_kind(),
            PluginFailureKind::Unreachable
        );
        assert_eq!(
            PartCallError::ProcessCrashed("it ended".to_string())
                .failure_kind(),
            PluginFailureKind::Stopped
        );
        assert_eq!(late.failure_kind(), PluginFailureKind::TooSlow);
    }
}
