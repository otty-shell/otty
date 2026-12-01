use std::time::{Instant, SystemTime};

/// What Containers mode reads from outside while it reduces: the clock,
/// which the binary reads, so that `reduce` stays plain and tests can pick
/// the time.
///
/// A plain input bag that crosses the crate boundary, so its fields are
/// public.
///
/// # Example
///
/// ```
/// use std::time::{Instant, SystemTime};
///
/// use otty_app_containers::ContainersCtx;
///
/// let ctx = ContainersCtx {
///     now: Instant::now(),
///     time: SystemTime::now(),
/// };
///
/// assert!(ctx.time > SystemTime::UNIX_EPOCH);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ContainersCtx {
    /// The moment the intent is handled at: an engine search that ended
    /// shortly before it is still trusted.
    pub now: Instant,
    /// The date and time on the computer's clock: the ages of the rows are
    /// counted up to it.
    pub time: SystemTime,
}
