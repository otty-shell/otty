//! The parts of an account's usage, from the fixed list OTTY shows. A
//! provider part names the ones it could not read in one answer, so OTTY
//! tells a number the source could not give this time from a number the
//! account does not have (spec 2026-11-16-agents-mode, Decision 19).

/// One part of an account's usage that a provider part may fail to read.
/// The list is OTTY's, fixed by the provider contract: a part never adds
/// one of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UsagePart {
    /// The five-hour window of every model.
    FiveHourWindow,
    /// The weekly window of every model.
    WeeklyWindow,
    /// The weekly windows of single models, such as Opus, all of them.
    ModelWeeklyWindows,
    /// The exact times the windows start again; the answer may still
    /// have the text the agent wrote in their place.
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
