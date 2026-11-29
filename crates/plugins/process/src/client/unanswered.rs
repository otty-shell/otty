//! What a waiting request gets from the reader of the channel, and why a
//! request got no answer.

use std::time::Duration;

use otty_plugin_host::CallError;
use otty_plugin_host::agents::prices::ProviderRef;

use crate::refusal::Refusal;

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unanswered {
    /// The process could not start, or OTTY starts it no more.
    #[error("the plugin process could not start: {0}")]
    NotStarted(String),
    /// The process stopped while the request ran, not because of it.
    #[error("the plugin process stopped: {0}")]
    Stopped(String),
    /// The process crashed while this request, of the certain culprit,
    /// ran.
    #[error("the plugin process crashed: {0}")]
    Crashed(String),
    /// This request ran past its margin, and the process was stopped for
    /// it; the deadline of its kind.
    #[error("the request did not finish within {} s", .0.as_secs())]
    TooSlow(Duration),
    /// The process could not answer it, with why.
    #[error("{0}")]
    Refused(Refusal),
    /// The plugin is paused, so OTTY does not ask it.
    #[error("the plugin is paused")]
    Paused,
    /// The answer is not what the request gives.
    #[error("the plugin process answered what OTTY can not read: {0}")]
    Garbled(String),
}

impl Unanswered {
    /// The failed call this is, as the part counts it: only the cause of
    /// a stop counts.
    pub(crate) fn call_error(&self) -> CallError {
        match self {
            Unanswered::TooSlow(deadline) => {
                CallError::MissedDeadline(*deadline)
            },
            Unanswered::Crashed(reason) => {
                CallError::ProcessCrashed(reason.clone())
            },
            Unanswered::Refused(_) | Unanswered::Paused => {
                CallError::Trap(self.to_string())
            },
            _ => CallError::ProcessStopped(self.to_string()),
        }
    }
}

/// What a waiting request gets.
pub(super) enum Reply {
    /// Its answer.
    Answer(serde_json::Value),
    /// Why it has none.
    Refused(Refusal),
    /// A question about a price while it runs.
    PriceAsked {
        /// The question's number.
        ask: u64,
        /// The model.
        model: String,
        /// Who served it.
        provider: Option<ProviderRef>,
    },
    /// The process stopped before it answered.
    Ended(Unanswered),
}
