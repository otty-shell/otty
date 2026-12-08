//! The pace of the slow readings of an account's usage by one provider
//! part: a reading that ran a program or a hidden terminal, such as
//! `codex app-server` or Claude Code's `/usage` screen, runs at most once
//! in the five minutes of the limits Agents mode reads, per account id.
//! Within that time the answer of the last reading is given again. OTTY
//! keeps it, so it outlives a restart of the plugin process. An answer
//! that asks the user to do something, such as log in, is not kept.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use otty_plugin_host::agents::agent::ReadError;
use otty_plugin_host::agents::provider::{AccountUsage, UsageReading};

/// How long the answer of a reading is given again instead of starting
/// the program anew. Agents mode reads the limits every five minutes; a
/// reading starts a little after the timer, by as much as the reads
/// before it took, so the gap is a little shorter than five minutes. A
/// timer read may then start a new reading each time, while a Refresh or
/// a return to Agents mode in between gets the remembered answer.
pub(crate) const PACE_GAP: Duration = Duration::from_secs(4 * 60 + 30);

/// What a reading of an account's usage gave: the usage, or why the
/// part could not read it.
pub(crate) type UsageAnswer = Result<AccountUsage, ReadError>;

/// The last slow reading of each account of one provider part.
#[derive(Default)]
pub(crate) struct UsagePacing {
    readings: Mutex<HashMap<String, Reading>>,
}

impl UsagePacing {
    /// The usage of the account `account`: the answer of its last slow
    /// reading while that is recent, else what `read` reads now, which is
    /// remembered when the reading was slow. A call that failed, `E`, is
    /// not remembered, nor an answer that asks the user to do something:
    /// once the user did it, such as log in, the next read reads anew.
    pub(crate) fn read<E>(
        &self,
        account: &str,
        read: impl FnOnce() -> Result<UsageReading, E>,
    ) -> Result<UsageAnswer, E> {
        let started_at = Instant::now();
        if let Some(answer) = self.recent(account, started_at) {
            return Ok(answer);
        }

        let reading = read()?;

        let asks_user =
            matches!(reading.answer(), Err(ReadError::NeedsUser(_)));
        if reading.is_slow() && !asks_user {
            self.remember(account, started_at, reading.answer().clone());
        }
        Ok(reading.into_answer())
    }

    /// The answer of the reading of the account `account` that started
    /// less than the gap before `now`; `None` when a new reading may
    /// start.
    // A `ReadError` may hold a need, a record the contract can not box.
    #[allow(clippy::result_large_err)]
    fn recent(&self, account: &str, now: Instant) -> Option<UsageAnswer> {
        let readings =
            self.readings.lock().unwrap_or_else(PoisonError::into_inner);

        let reading = readings.get(account)?;
        let is_recent =
            now.saturating_duration_since(reading.started_at) < PACE_GAP;

        is_recent.then(|| reading.answer.clone())
    }

    /// Remembers `answer` of the slow reading of the account `account`
    /// that started at `started_at`.
    fn remember(
        &self,
        account: &str,
        started_at: Instant,
        answer: UsageAnswer,
    ) {
        let mut readings =
            self.readings.lock().unwrap_or_else(PoisonError::into_inner);

        let reading = Reading { started_at, answer };
        readings.insert(account.to_string(), reading);
    }
}

/// One slow reading: when it started and what it answered.
struct Reading {
    started_at: Instant,
    answer: UsageAnswer,
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use otty_plugin_host::agents::agent::{Need, NeedAction};
    use otty_plugin_host::agents::provider::LimitWindow;

    use super::*;

    const ACCOUNT: &str = "chatgpt:made-up-one";

    fn limits(percent_used: f64) -> AccountUsage {
        AccountUsage {
            windows: vec![LimitWindow {
                length_minutes: Some(300),
                model: None,
                percent_used,
                resets_at_ms: None,
                reset_text: None,
            }],
            credits: None,
            extra_usage: None,
            left: None,
            key_limit: None,
            spent_this_month: None,
            plan: None,
            recorded_at_ms: None,
            missing: Vec::new(),
        }
    }

    fn percent(answer: Option<UsageAnswer>) -> Option<f64> {
        answer?.ok().map(|limits| limits.windows[0].percent_used)
    }

    /// A reading that ran a program runs once in five minutes per
    /// account; another account, and a reading that ran no program, read
    /// again.
    #[test]
    fn a_slow_reading_runs_once_within_the_gap_and_a_quick_one_each_time() {
        let pacing = UsagePacing::default();
        let reads = Cell::new(0);
        let read = |account: &str, is_slow: bool| {
            pacing.read(account, || {
                reads.set(reads.get() + 1);
                Ok::<_, ()>(UsageReading::new(Ok(limits(29.0)), is_slow))
            })
        };

        let first = read(ACCOUNT, true);
        let second = read(ACCOUNT, true);
        let other_account = read("chatgpt:made-up-two", true);
        let slow_reads = reads.replace(0);
        let quick = [read("quick", false), read("quick", false)];

        assert_eq!(percent(first.ok()), Some(29.0));
        assert_eq!(percent(second.ok()), Some(29.0));
        assert!(other_account.is_ok());
        assert_eq!(slow_reads, 2, "the second reading was the first again");
        assert!(quick.iter().all(Result::is_ok));
        assert_eq!(reads.get(), 2, "a quick reading runs each time");
    }

    #[test]
    fn a_failed_call_is_not_remembered() {
        let pacing = UsagePacing::default();

        let failed = pacing.read(ACCOUNT, || Err("the plugin trapped"));
        let again = pacing.read(ACCOUNT, || {
            Ok::<_, &str>(UsageReading::new(Ok(limits(29.0)), true))
        });

        assert_eq!(failed.err(), Some("the plugin trapped"));
        assert_eq!(percent(again.ok()), Some(29.0));
    }

    #[test]
    fn pacing_skips_a_second_probe_within_five_minutes() {
        let pacing = UsagePacing::default();
        let started_at = Instant::now();

        pacing.remember(ACCOUNT, started_at, Ok(limits(29.0)));

        let soon = started_at + Duration::from_secs(60);
        assert_eq!(percent(pacing.recent(ACCOUNT, soon)), Some(29.0));
    }

    #[test]
    fn a_failed_reading_is_given_again_within_the_gap_too() {
        let pacing = UsagePacing::default();
        let started_at = Instant::now();

        pacing.remember(
            ACCOUNT,
            started_at,
            Err(ReadError::Failed("the server answered 500".to_string())),
        );

        let soon = started_at + Duration::from_secs(60);
        let answer = pacing.recent(ACCOUNT, soon);
        assert!(matches!(answer, Some(Err(ReadError::Failed(_)))));
    }

    /// A reading that asks the user to log in is read again at once:
    /// once the user logged in, the card shows the usage, not the old
    /// ask to log in.
    #[test]
    fn a_reading_that_asks_the_user_is_not_remembered() {
        let pacing = UsagePacing::default();
        let reads = Cell::new(0);
        let need = Need {
            id: "not-logged-in".to_string(),
            title: "Needs login".to_string(),
            text: "Nobody is logged in.".to_string(),
            action: NeedAction::OpenPage("https://example.com".to_string()),
        };

        let asked = pacing.read(ACCOUNT, || {
            reads.set(reads.get() + 1);
            Ok::<_, ()>(UsageReading::new(
                Err(ReadError::NeedsUser(need)),
                true,
            ))
        });
        let after_login = pacing.read(ACCOUNT, || {
            reads.set(reads.get() + 1);
            Ok::<_, ()>(UsageReading::new(Ok(limits(29.0)), true))
        });

        assert!(matches!(asked, Ok(Err(ReadError::NeedsUser(_)))));
        assert_eq!(percent(after_login.ok()), Some(29.0));
        assert_eq!(reads.get(), 2);
    }

    #[test]
    fn a_new_reading_may_start_after_the_gap() {
        let pacing = UsagePacing::default();
        let started_at = Instant::now();

        pacing.remember(ACCOUNT, started_at, Ok(limits(29.0)));

        let later = started_at + PACE_GAP;
        assert!(pacing.recent(ACCOUNT, later).is_none());
    }

    #[test]
    fn each_account_has_its_own_reading() {
        let pacing = UsagePacing::default();
        let started_at = Instant::now();

        pacing.remember(ACCOUNT, started_at, Ok(limits(29.0)));

        assert!(pacing.recent("chatgpt:made-up-two", started_at).is_none());
    }
}
