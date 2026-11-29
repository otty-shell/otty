//! What a waiting request gets from the reader of the channel, and the
//! failed call a request with no answer is, as its part counts it. Why a
//! request got no answer, [`Unanswered`], is a plain value of
//! `otty-plugin-types`.

use otty_plugin_host::CallError;
use otty_plugin_host::agents::prices::ProviderRef;
use otty_plugin_types::{Refusal, Unanswered};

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

/// The failed call `why` is, as the part counts it: only the cause of a
/// stop counts.
pub(crate) fn call_error(why: &Unanswered) -> CallError {
    match why {
        Unanswered::TooSlow(deadline) => CallError::MissedDeadline(*deadline),
        Unanswered::Crashed(reason) => {
            CallError::ProcessCrashed(reason.clone())
        },
        Unanswered::Refused(_) | Unanswered::Paused => {
            CallError::Trap(why.to_string())
        },
        _ => CallError::ProcessStopped(why.to_string()),
    }
}
