//! The parts of an account's usage, from the fixed list OTTY shows. A
//! provider part names the ones it could not read in one answer, so OTTY
//! tells a number the source could not give this time from a number the
//! account does not have, metric by metric (spec 2026-11-16-agents-mode,
//! Decision 19).

/// One part of an account's usage that a provider part may fail to read.
/// The list is OTTY's, fixed by the provider contract: a part never adds
/// one of its own. A window is named by its length, so a window of a new
/// length needs no change of the contract.
///
/// A value the answer holds is read, even when the part also named it
/// missing. A group, [`UsagePart::ModelWindows`], names only the members
/// the answer does not hold: a weekly Opus window in the answer stays
/// read next to `ModelWindows { minutes: 10080 }`, and says nothing of a
/// Sonnet window the answer left out.
///
/// ```
/// use std::time::Duration;
///
/// use otty_agents::{
///     Billing, LimitWindow, Limits, Subscription, UsagePart, WindowId,
/// };
///
/// // The five-hour window is read; the weekly window, the weekly windows
/// // of the models and the exact reset times are not.
/// let window = LimitWindow::new(WindowId::hours(5), 42.0, None);
/// let limits = Limits::new(
///     Billing::Subscription(Subscription::new(vec![window], None, None)),
///     None,
/// )
/// .with_missing(vec![
///     UsagePart::Window { minutes: 10080 },
///     UsagePart::ModelWindows { minutes: 10080 },
///     UsagePart::ResetTimes,
/// ]);
///
/// assert!(
///     limits
///         .missing()
///         .contains(&UsagePart::Window { minutes: 10080 })
/// );
/// assert!(!limits.is_nothing());
/// assert_eq!(
///     WindowId::days(7).length(),
///     Some(Duration::from_secs(10080 * 60))
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UsagePart {
    /// The window of every model, with no model of its own, that lasts
    /// `minutes`, such as 300 for the five-hour window or 10080 for the
    /// weekly one.
    Window {
        /// The length of the window in minutes.
        minutes: u32,
    },
    /// The windows of single models, such as Opus, that last `minutes`:
    /// the ones the answer does not hold, as a part that could not read
    /// them may not know their models.
    ModelWindows {
        /// The length of the windows in minutes.
        minutes: u32,
    },
    /// The exact times the windows start again; a window may still have
    /// the text the agent wrote in their place, and another window its
    /// exact time.
    ResetTimes,
    /// The extra usage a subscription may buy past its windows.
    ExtraUsage,
    /// The credits of the account.
    Credits,
    /// The money left on the account, as "Left" shows it.
    MoneyLeft,
    /// The limit of a key and what of it was used.
    KeyLimit,
    /// The money spent this month.
    SpentThisMonth,
}
