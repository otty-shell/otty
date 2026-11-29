//! Why a request to the plugin process got no answer, and why a request of
//! OTTY's, such as a compile, was not done. The plugin process makes them;
//! they live here so the installer keeps them as values without the
//! process (issue 17 of spec 2026-11-27-agents-review-followups).

use std::time::Duration;

use crate::refusal::Refusal;

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unanswered {
    /// The process could not start, or OTTY starts it no more, with why.
    #[error("the plugin process could not start: {0}")]
    NotStarted(String),
    /// The process stopped while the request ran, not because of it, with
    /// why.
    #[error("the plugin process stopped: {0}")]
    Stopped(String),
    /// The process crashed while this request, of the certain culprit,
    /// ran, with why.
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
    /// The answer is not what the request gives, with why.
    #[error("the plugin process answered what OTTY can not read: {0}")]
    Garbled(String),
}

/// Why a request of OTTY's, such as a compile, was not done.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    /// The process refused it, with why.
    #[error("{0}")]
    Refused(#[from] Refusal),
    /// The process did not answer.
    #[error("{0}")]
    Unanswered(#[from] Unanswered),
}
