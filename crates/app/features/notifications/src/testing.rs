//! Test helpers of the notifications feature.

use std::time::Instant;

/// The time a test starts its clock at. An [`Instant`] can only be read
/// from the clock, so the tests read it here, the one place they may.
#[allow(
    clippy::disallowed_methods,
    reason = "an Instant is made only by reading the clock"
)]
pub(crate) fn now() -> Instant {
    Instant::now()
}
