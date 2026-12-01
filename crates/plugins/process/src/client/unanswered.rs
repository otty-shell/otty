//! What a waiting request gets from the reader of the channel, and the
//! failed call a request with no answer is, as its part counts it.

use otty_plugin_host::CallError;
use otty_plugin_host::agents::prices::ProviderRef;

use crate::part_call_error::PartCallError;
use crate::refusal::Refusal;
use crate::request_error::Unanswered;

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
pub(crate) fn call_error(why: &Unanswered) -> PartCallError {
    match why {
        Unanswered::TooSlow(deadline) => {
            CallError::MissedDeadline(*deadline).into()
        },
        Unanswered::Crashed(reason) => {
            PartCallError::ProcessCrashed(reason.clone())
        },
        Unanswered::Refused(_) | Unanswered::Paused => {
            CallError::Trap(why.to_string()).into()
        },
        _ => PartCallError::ProcessStopped(why.to_string()),
    }
}
