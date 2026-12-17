//! The Limits or Credits card of a subscription (spec Decisions 5, 9 and
//! 10): each usage window with its bar, the extra usage and the credits,
//! built from the account's numbers metric by metric
//! ([`UsageReadings`]). Each row says on its own whether it is current,
//! stale with when it was last observed, or could not be retrieved
//! (review of PR #140, point 3).

use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use otty_agents::{
    Credits, ExtraUsage, Percent, SourceFailure, SourceId, WindowId,
};
use otty_app_i18n::{self as i18n, Key};

use super::reset_time::resets_text;
use super::window_name::window_name;
use crate::accounts::account_reads::AccountRead;
use crate::accounts::usage_readings::{Metric, Observed, WindowReading};
use crate::failure_text::failure_reasons;

/// The Usage block of a subscription or credits account on its page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LimitsViewModel {
    /// When the latest reading was taken, such as "Updated 2 min ago".
    pub(crate) updated: Option<String>,
    /// The usage windows and the credits of a subscription.
    pub(crate) usage: LimitsUsage,
    /// How old the latest reading is when the source read it from a record
    /// in a session file rather than told it as it is now.
    pub(crate) recorded: Option<String>,
    /// Why the latest read failed: the limits are not available, or could
    /// not be read again.
    pub(crate) failure: Option<String>,
}

impl LimitsViewModel {
    /// The limits `read` holds at `now`, with the reset times in the
    /// user's `time_zone`, or in UTC when it is not known; `None` while
    /// there is nothing to draw: nothing was read yet, nothing reads them,
    /// or a read found the account has no usage to show.
    pub(crate) fn of(
        read: &AccountRead,
        now: SystemTime,
        time_zone: Option<&TimeZone>,
    ) -> Option<Self> {
        if !read.has_reader() {
            return None;
        }

        let readings = read.readings();
        let failures = read.failure().map(|error| {
            [SourceFailure::new(SourceId::ProviderPart, error.clone())]
        });
        if readings.is_empty() {
            let failures = failures?;
            return Some(Self {
                updated: None,
                usage: LimitsUsage::default(),
                recorded: None,
                failure: Some(i18n::with_error(
                    Key::TplAgentsLimitsNotAvailable,
                    &failure_reasons(&failures),
                )),
            });
        }

        let mut windows: Vec<UsageRowViewModel> = readings
            .windows()
            .iter()
            .map(|window| window_row(window, now, time_zone))
            .collect();
        windows.extend(
            readings
                .model_groups_not_retrieved()
                .iter()
                .map(|minutes| model_group_row(*minutes)),
        );
        windows.extend(
            readings
                .extra_usage()
                .map(|extra| extra_usage_row(extra, now)),
        );
        let credits = readings
            .credits()
            .map(|credits| credits_view(credits, now, time_zone));
        let usage = LimitsUsage { windows, credits };

        Some(Self {
            updated: readings
                .read_at()
                .map(|read_at| updated_text(now, read_at)),
            usage,
            recorded: readings.recorded_at().map(|recorded_at| {
                i18n::filled(
                    Key::TplAgentsLimitsRecorded,
                    &[("time", &i18n::time_ago_since(now, recorded_at))],
                )
            }),
            failure: failures.map(|failures| {
                i18n::with_error(
                    Key::TplAgentsLimitsReadFailed,
                    &failure_reasons(&failures),
                )
            }),
        })
    }

    /// Whether the block shows a number a read gave, current or stale,
    /// not only rows that could not be retrieved or why the reads failed.
    pub(crate) fn has_numbers(&self) -> bool {
        let LimitsUsage { windows, credits } = &self.usage;

        windows.iter().any(UsageRowViewModel::has_number)
            || credits.as_ref().is_some_and(|credits| {
                credits.freshness != RowFreshness::NotRetrieved
            })
    }
}

#[cfg(test)]
impl LimitsViewModel {
    /// The rows of the usage windows.
    pub(crate) fn windows(&self) -> &[UsageRowViewModel] {
        &self.usage.windows
    }

    /// The credits, when the account has them.
    pub(crate) fn credits(&self) -> Option<&CreditsViewModel> {
        self.usage.credits.as_ref()
    }
}

/// What the Usage block of a subscription shows: its usage windows and
/// its credits, each with its own freshness, as one reading may hold both
/// (spec Decision 19).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LimitsUsage {
    /// One bar for each usage window, then the groups of model windows that
    /// could not be retrieved, then the extra usage; none while nothing
    /// was read.
    pub(crate) windows: Vec<UsageRowViewModel>,
    /// The credits of the account, when it has them.
    pub(crate) credits: Option<CreditsViewModel>,
}

/// How fresh the value of one row is (review of PR #140, point 3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum RowFreshness {
    /// The latest reading gave it.
    #[default]
    Current,
    /// An older value a later reading could not read again, or one whose
    /// reset passed, drawn greyed with when it was last observed, such as
    /// "Stale, last observed 12 min ago".
    Stale(String),
    /// The account has it, but no reading could give it yet: the value
    /// says "Could not retrieve".
    NotRetrieved,
}

impl RowFreshness {
    /// Whether the row is drawn greyed: stale, or with no value.
    pub(crate) fn is_greyed(&self) -> bool {
        *self != Self::Current
    }

    /// The line under the name of a stale row, with when it was last
    /// observed.
    pub(crate) fn stale_line(&self) -> Option<&str> {
        match self {
            Self::Stale(line) => Some(line),
            _ => None,
        }
    }

    /// The freshness of `observed` at `now`: stale when a later reading
    /// could not read it again or `is_historical`, with when it was last
    /// observed.
    fn of<T>(
        observed: &Observed<T>,
        is_historical: bool,
        now: SystemTime,
    ) -> Self {
        if !observed.is_stale() && !is_historical {
            return Self::Current;
        }

        Self::Stale(i18n::filled(
            Key::TplAgentsLastObserved,
            &[("time", &i18n::time_ago_since(now, observed.observed_at()))],
        ))
    }
}

/// One row of the Usage block: a usage window or the extra usage of a
/// subscription, or the money of an API key, its name on the left and its
/// value on the right, with a bar when it has a limit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct UsageRowViewModel {
    /// The name of the row, such as "5 hours" or "Today".
    pub(crate) name: String,
    /// How much is used, such as "42 % used", "$4.20 of $50", "$12.40" or
    /// "Could not retrieve".
    pub(crate) used: String,
    /// How full the bar is, from 0 to 100; `None` draws no bar.
    pub(crate) percent: Option<u8>,
    /// When the window starts again, such as "Resets in 2 h 10 min, at
    /// 15:30", "Next reset unknown" or "Reset time could not be retrieved".
    pub(crate) resets: Option<String>,
    /// Whether the value is current, stale or could not be retrieved.
    pub(crate) freshness: RowFreshness,
}

impl UsageRowViewModel {
    /// Whether the row shows a value a read gave, current or stale.
    pub(crate) fn has_number(&self) -> bool {
        self.freshness != RowFreshness::NotRetrieved
    }

    /// The row named `name` of a number no reading could give yet.
    pub(crate) fn not_retrieved(name: String) -> Self {
        Self {
            name,
            used: i18n::t(Key::AgentsCouldNotRetrieve).to_string(),
            freshness: RowFreshness::NotRetrieved,
            ..Self::default()
        }
    }
}

/// The credits of an account, ready to draw: the value on the right of
/// the Credits row, the bar only when the pool is known, the muted line
/// under it and the note of credits with no number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CreditsViewModel {
    /// The credits used of the pool, such as "1 240 of 5 000 used", when
    /// both are known; else what is left, such as "3 760 left",
    /// "Unlimited", "Available" or "Could not retrieve".
    pub(crate) value: String,
    /// How much of the pool is used, from 0 to 100, when both are known.
    pub(crate) percent: Option<u8>,
    /// What is left and when the pool renews, such as "3 760 left,
    /// Resets on Thursday at 09:00", leaving out what the value already
    /// says.
    pub(crate) line: Option<String>,
    /// Why credits that are only available have no number: "This plan
    /// does not report a balance."
    pub(crate) note: Option<&'static str>,
    /// Whether the credits are current, stale or could not be retrieved.
    pub(crate) freshness: RowFreshness,
}

/// When the usage read at `read_at` was read, from `now`: "Updated 2
/// min ago".
pub(crate) fn updated_text(now: SystemTime, read_at: SystemTime) -> String {
    i18n::filled(
        Key::TplAgentsUpdated,
        &[("time", &i18n::time_ago_since(now, read_at))],
    )
}

/// The credits left, such as "3 760 left", or that they have no limit;
/// `None` when the source told neither.
pub(crate) fn credits_left(credits: &Credits) -> Option<String> {
    if credits.is_unlimited() {
        return Some(i18n::t(Key::AgentsCreditsUnlimited).to_string());
    }

    let left = credits.left()?;
    Some(i18n::filled(
        Key::TplAgentsCreditsLeft,
        &[("amount", &i18n::rounded_number(left))],
    ))
}

/// How much of `whole` the `part` is, from 0 to 100; `None` unless both
/// are known and the whole is above zero.
pub(crate) fn share_of(part: Option<f64>, whole: Option<f64>) -> Option<u8> {
    let (part, whole) = (part?, whole?);
    if whole <= 0.0 {
        return None;
    }

    Some(Percent::new(part / whole * 100.0).rounded())
}

/// The row of the usage window `reading` at `now`: the percent rounded
/// and kept between 0 and 100. A future reset is written from its time in
/// the user's `time_zone`; a reset that passed leaves the next one unknown
/// and the percent historical, so stale. The agent's own text of the reset
/// shows only on a current row. A reset the reading could not read says
/// so; a window with no reset says nothing of it.
fn window_row(
    reading: &WindowReading,
    now: SystemTime,
    time_zone: Option<&TimeZone>,
) -> UsageRowViewModel {
    let name = window_name(reading.id());
    let Metric::Observed(observed) = reading.metric() else {
        return UsageRowViewModel::not_retrieved(name);
    };

    let window = observed.value().window();
    let percent = window.percent_used().rounded();
    let has_reset_passed = window.resets_at().is_some_and(|at| at <= now);
    let resets = match (window.resets_at(), window.reset_text()) {
        (Some(resets_at), _) => Some(resets_text(now, resets_at, time_zone)),
        (None, Some(text)) if !observed.is_stale() => Some(text.to_string()),
        (None, Some(_)) => {
            Some(i18n::t(Key::AgentsNextResetUnknown).to_string())
        },
        (None, None) if observed.value().is_reset_missing() => {
            Some(i18n::t(Key::AgentsResetNotRetrieved).to_string())
        },
        (None, None) => None,
    };

    UsageRowViewModel {
        name,
        used: i18n::with_count(Key::TplAgentsPercentUsed, u64::from(percent)),
        percent: Some(percent),
        resets,
        freshness: RowFreshness::of(observed, has_reset_passed, now),
    }
}

/// The row of the group of windows of single models `minutes` long that
/// no reading could give yet, such as "7 days, each model": no model name
/// is made up.
fn model_group_row(minutes: u32) -> UsageRowViewModel {
    let length = Duration::from_secs(u64::from(minutes) * 60);
    let name = i18n::filled(
        Key::TplAgentsModelWindows,
        &[("length", &window_name(&WindowId::new(Some(length))))],
    );

    UsageRowViewModel::not_retrieved(name)
}

/// The extra usage as a row at `now`: the money spent of the limit, and
/// the bar only when both are known.
fn extra_usage_row(
    extra: &Metric<ExtraUsage>,
    now: SystemTime,
) -> UsageRowViewModel {
    let name = i18n::t(Key::AgentsExtraUsage).to_string();
    let Metric::Observed(observed) = extra else {
        return UsageRowViewModel::not_retrieved(name);
    };

    UsageRowViewModel {
        freshness: RowFreshness::of(observed, false, now),
        ..extra_usage_bar(observed.value())
    }
}

/// The extra usage as a bar: the money spent of the limit, and the bar
/// only when both are known.
fn extra_usage_bar(extra: &ExtraUsage) -> UsageRowViewModel {
    let currency = extra.currency();
    let spent = extra.spent().map(|spent| i18n::money(spent, currency));
    let limit = extra.limit().map(|limit| i18n::money(limit, currency));

    let used = match (spent, limit) {
        (Some(spent), Some(limit)) => i18n::filled(
            Key::TplAgentsAmountOf,
            &[("amount", &spent), ("limit", &limit)],
        ),
        (Some(spent), None) => spent,
        (None, Some(limit)) => limit,
        (None, None) => String::new(),
    };

    UsageRowViewModel {
        name: i18n::t(Key::AgentsExtraUsage).to_string(),
        used,
        percent: share_of(extra.spent(), extra.limit()),
        resets: None,
        freshness: RowFreshness::Current,
    }
}

/// The credits of `metric` at `now`, or that they could not be retrieved.
fn credits_view(
    metric: &Metric<Credits>,
    now: SystemTime,
    time_zone: Option<&TimeZone>,
) -> CreditsViewModel {
    let Metric::Observed(observed) = metric else {
        return CreditsViewModel {
            value: i18n::t(Key::AgentsCouldNotRetrieve).to_string(),
            freshness: RowFreshness::NotRetrieved,
            ..CreditsViewModel::default()
        };
    };

    CreditsViewModel {
        freshness: RowFreshness::of(observed, false, now),
        ..credits_window(observed.value(), now, time_zone)
    }
}

/// The credits: used of the pool and the bar only when both are known,
/// what is left, when the pool renews. Credits with no number are
/// "Available", with a note that the plan tells no balance (spec Decision
/// 9: show what is known, guess nothing).
fn credits_window(
    credits: &Credits,
    now: SystemTime,
    time_zone: Option<&TimeZone>,
) -> CreditsViewModel {
    let used = match (credits.used(), credits.pool()) {
        (Some(used), Some(pool)) => Some(i18n::filled(
            Key::TplAgentsCreditsUsedOf,
            &[
                ("used", &i18n::rounded_number(used)),
                ("pool", &i18n::rounded_number(pool)),
            ],
        )),
        _ => None,
    };
    let left = credits_left(credits).or_else(|| {
        credits
            .is_only_available()
            .then(|| i18n::t(Key::AgentsCreditsAvailable).to_string())
    });
    let renews = credits
        .renews_at()
        .map(|renews_at| resets_text(now, renews_at, time_zone));

    let value = used.or_else(|| left.clone()).unwrap_or_default();
    // After the comma "resets" starts in lower case (issue 17 of spec
    // 2026-11-23-accounts-apart-from-profiles).
    let line = match (left, renews) {
        (Some(left), Some(renews)) => Some(i18n::filled(
            Key::TplAgentsCreditsLeftRenews,
            &[("left", &left), ("renews", &i18n::after_comma(&renews))],
        )),
        (Some(left), None) => Some(left),
        (None, renews) => renews,
    };

    CreditsViewModel {
        percent: share_of(credits.used(), credits.pool()),
        line: line.filter(|line| *line != value),
        value,
        note: credits
            .is_only_available()
            .then(|| i18n::t(Key::AgentsCreditsNoBalance)),
        freshness: RowFreshness::Current,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use otty_agents::{
        Account, Billing, LimitWindow, Limits, Profile, SourceError,
        Subscription, Unavailable, UsagePart,
    };

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::model::time_text::{DAY, HOUR, MINUTE};
    use crate::state::AgentsState;
    use crate::testing::{
        chatgpt_login, claude, claude_login, codex, connected,
        five_hour_limits, limits_usage, moscow, now, reduce, usage_loaded,
        with_accounts,
    };

    const HOUR_LATER: Duration = Duration::from_secs(HOUR);

    /// Agents mode with `profile` connected and `login` found in it.
    fn with_login(profile: Profile, login: Account) -> AgentsState {
        with_accounts(
            &[(profile, connected(), vec![login])],
            AgentsSetup::default(),
        )
    }

    /// The limits of the Claude login read at `read_at`: what its
    /// provider part answered, or why it failed.
    fn read_limits(
        state: &mut AgentsState,
        answer: Result<Limits, SourceError>,
        read_at: SystemTime,
    ) {
        let usage = answer.map(limits_usage);

        let _ = reduce(state, usage_loaded(&claude_login(), usage, read_at));
    }

    /// The limits of the first account listed.
    fn limits_of(state: &AgentsState) -> Option<LimitsViewModel> {
        let account =
            state.accounts().shown(state.saved()).into_iter().next()?;

        LimitsViewModel::of(
            state.accounts().usage_of(account, state.registry())?,
            now(),
            Some(&moscow()),
        )
    }

    /// When a window that resets at `resets_at` resets, as the Moscow user
    /// reads it at [`now`].
    fn resets_at(resets_at: SystemTime) -> Option<String> {
        Some(resets_text(now(), resets_at, Some(&moscow())))
    }

    /// The line under the credits: `left` credits left, and the pool
    /// renews at `renews_at`.
    fn left_and_renews(left: &str, renews_at: SystemTime) -> Option<String> {
        Some(i18n::filled(
            Key::TplAgentsCreditsLeftRenews,
            &[
                (
                    "left",
                    &i18n::filled(
                        Key::TplAgentsCreditsLeft,
                        &[("amount", left)],
                    ),
                ),
                (
                    "renews",
                    &i18n::after_comma(
                        &resets_at(renews_at).unwrap_or_default(),
                    ),
                ),
            ],
        ))
    }

    /// A row stale since `observed_at`, as the Moscow user reads it at
    /// [`now`].
    fn last_observed(observed_at: SystemTime) -> RowFreshness {
        RowFreshness::Stale(crate::testing::last_observed_text(observed_at))
    }

    #[test]
    fn an_answer_gives_one_bar_for_each_window_and_when_it_was_updated() {
        let mut state = with_login(claude(), claude_login());
        let five_hours = LimitWindow::new(
            WindowId::hours(5),
            41.6,
            Some(now() + HOUR_LATER),
        );
        let weekly = LimitWindow::new(WindowId::days(7), 103.4, None);
        let limits = Limits::new(
            Billing::Subscription(Subscription::new(
                vec![five_hours, weekly],
                None,
                None,
            )),
            Some(String::from("Plus")),
        );
        let two_minutes_ago = now() - Duration::from_secs(2 * MINUTE);
        read_limits(&mut state, Ok(limits), two_minutes_ago);

        let vm = limits_of(&state).expect("the limits show");

        assert_eq!(
            vm,
            LimitsViewModel {
                updated: Some(i18n::filled(
                    Key::TplAgentsUpdated,
                    &[("time", &i18n::with_count(Key::TplMinutesAgo, 2))]
                )),
                usage: LimitsUsage {
                    windows: vec![
                        UsageRowViewModel {
                            name: String::from("5 hours"),
                            used: crate::testing::percent_used_text(42),
                            percent: Some(42),
                            resets: resets_at(now() + HOUR_LATER),
                            freshness: RowFreshness::Current,
                        },
                        UsageRowViewModel {
                            name: String::from("7 days"),
                            used: crate::testing::percent_used_text(100),
                            percent: Some(100),
                            resets: None,
                            freshness: RowFreshness::Current,
                        },
                    ],
                    credits: None
                },
                recorded: None,
                failure: None,
            }
        );
    }

    #[test]
    fn a_window_with_no_reset_time_shows_the_agents_own_reset_text() {
        let with_text = LimitWindow::new(WindowId::hours(5), 29.0, None)
            .with_reset_text("Resets 5pm (Europe/Berlin)");
        let with_both =
            LimitWindow::new(WindowId::days(7), 17.0, Some(now() + HOUR_LATER))
                .with_reset_text("Resets Nov 20, 10am (Europe/Berlin)");

        let mut state = with_login(claude(), claude_login());
        let usage = Subscription::new(vec![with_text, with_both], None, None);
        let limits = Limits::new(Billing::Subscription(usage), None);
        read_limits(&mut state, Ok(limits), now());

        let vm = limits_of(&state).expect("the limits show");
        assert_eq!(
            vm.windows()[0].resets.as_deref(),
            Some("Resets 5pm (Europe/Berlin)")
        );
        assert_eq!(vm.windows()[1].resets, resets_at(now() + HOUR_LATER));
    }

    #[test]
    fn the_extra_usage_shows_its_money_and_a_bar_only_with_a_limit() {
        let mut state = with_login(claude(), claude_login());
        let extra =
            ExtraUsage::new(Some(4.2), Some(50.0), Some(String::from("USD")));
        let limits = Limits::new(
            Billing::Subscription(Subscription::new(
                Vec::new(),
                None,
                Some(extra),
            )),
            None,
        );
        read_limits(&mut state, Ok(limits), now());
        let with_limit = limits_of(&state).expect("the limits show");

        let spent_only =
            extra_usage_bar(&ExtraUsage::new(Some(4.2), None, None));

        assert_eq!(
            with_limit.windows(),
            vec![UsageRowViewModel {
                name: i18n::t(Key::AgentsExtraUsage).to_string(),
                used: i18n::filled(
                    Key::TplAgentsAmountOf,
                    &[("amount", "$4.20"), ("limit", "$50.00")]
                ),
                percent: Some(8),
                resets: None,
                freshness: RowFreshness::Current,
            }]
        );
        assert_eq!(spent_only.used, "$4.20");
        assert_eq!(spent_only.percent, None);
    }

    #[test]
    fn usage_from_a_session_file_say_how_old_they_are() {
        let mut state = with_login(codex(), chatgpt_login());
        let half_an_hour_ago = now() - Duration::from_secs(30 * MINUTE);
        let recorded =
            five_hour_limits(42.0).with_recorded_at(half_an_hour_ago);
        let _ = reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Ok(limits_usage(recorded)), now()),
        );

        let vm = limits_of(&state).expect("the limits show");

        assert_eq!(
            vm.recorded,
            Some(i18n::filled(
                Key::TplAgentsLimitsRecorded,
                &[("time", &i18n::with_count(Key::TplMinutesAgo, 30))]
            ))
        );
        assert_eq!(
            vm.windows()[0].freshness,
            RowFreshness::Current,
            "the read itself answered"
        );
    }

    #[test]
    fn the_last_good_answer_is_kept_greyed_with_its_time_after_a_failure() {
        let mut state = with_login(claude(), claude_login());
        let ten_minutes_ago = now() - Duration::from_secs(10 * MINUTE);
        read_limits(&mut state, Ok(five_hour_limits(42.0)), ten_minutes_ago);
        read_limits(
            &mut state,
            Err(SourceError::Network(String::from("timed out"))),
            now(),
        );

        let vm = limits_of(&state).expect("the limits show");

        assert_eq!(vm.windows().len(), 1);
        assert_eq!(vm.windows()[0].percent, Some(42));
        assert_eq!(vm.windows()[0].freshness, last_observed(ten_minutes_ago));
        assert_eq!(vm.updated, Some(updated_text(now(), ten_minutes_ago)));
        assert_eq!(
            vm.failure,
            Some(i18n::with_error(
                Key::TplAgentsLimitsReadFailed,
                &format!(
                    "{}: network error: timed out",
                    i18n::t(Key::AgentsSourcePlugin)
                )
            ))
        );
    }

    #[test]
    fn with_no_answer_ever_the_reasons_show() {
        let mut state = with_login(claude(), claude_login());
        read_limits(&mut state, Err(crate::testing::login_expired()), now());

        let vm = limits_of(&state).expect("the reasons show");

        assert!(vm.windows().is_empty());

        assert_eq!(vm.updated, None);
        assert_eq!(
            vm.failure,
            Some(i18n::with_error(
                Key::TplAgentsLimitsNotAvailable,
                &format!(
                    "{}: The login expired",
                    i18n::t(Key::AgentsSourcePlugin)
                )
            ))
        );
    }

    #[test]
    fn nothing_shows_before_a_read_or_for_an_account_no_part_reads() {
        let before = with_login(claude(), claude_login());
        let mut unread = with_login(codex(), chatgpt_login());
        let no_part = SourceError::NotAvailable(Unavailable::NoAccountSource);
        let _ = reduce(
            &mut unread,
            usage_loaded(&chatgpt_login(), Err(no_part), now()),
        );

        assert_eq!(limits_of(&before), None);
        assert_eq!(limits_of(&unread), None);
    }

    #[test]
    fn credits_with_a_known_pool_have_a_bar_and_a_balance_alone_has_none() {
        let renews_at = now() + Duration::from_secs(3 * DAY);
        let pool = credits_window(
            &Credits::new(
                Some(3760.0),
                Some(1240.0),
                Some(5000.0),
                Some(renews_at),
            ),
            now(),
            Some(&moscow()),
        );
        let balance = credits_window(
            &Credits::new(Some(3760.0), None, None, None),
            now(),
            Some(&moscow()),
        );
        let unlimited =
            credits_window(&Credits::unlimited(), now(), Some(&moscow()));

        assert_eq!(
            pool,
            CreditsViewModel {
                value: i18n::filled(
                    Key::TplAgentsCreditsUsedOf,
                    &[("used", "1 240"), ("pool", "5 000")]
                ),
                percent: Some(25),
                line: left_and_renews("3 760", renews_at),
                note: None,
                freshness: RowFreshness::Current,
            }
        );
        assert_eq!(
            balance,
            CreditsViewModel {
                value: i18n::filled(
                    Key::TplAgentsCreditsLeft,
                    &[("amount", "3 760")]
                ),
                percent: None,
                line: None,
                note: None,
                freshness: RowFreshness::Current,
            },
            "the balance is the value and not repeated under it"
        );
        assert_eq!(unlimited.value, i18n::t(Key::AgentsCreditsUnlimited));
        assert_eq!(unlimited.note, None);
    }

    #[test]
    fn credits_with_no_number_are_available_with_a_note() {
        let renews_at = now() + Duration::from_secs(3 * DAY);
        let renewing = Credits::new(None, None, None, Some(renews_at));

        let available =
            credits_window(&Credits::available(), now(), Some(&moscow()));
        let renewing = credits_window(&renewing, now(), Some(&moscow()));

        assert_eq!(
            available,
            CreditsViewModel {
                value: i18n::t(Key::AgentsCreditsAvailable).to_string(),
                percent: None,
                line: None,
                note: Some(i18n::t(Key::AgentsCreditsNoBalance)),
                freshness: RowFreshness::Current,
            }
        );
        assert_eq!(
            renewing.line,
            Some(i18n::filled(
                Key::TplAgentsCreditsLeftRenews,
                &[
                    ("left", i18n::t(Key::AgentsCreditsAvailable)),
                    (
                        "renews",
                        &i18n::after_comma(
                            &resets_at(renews_at).unwrap_or_default()
                        ),
                    ),
                ]
            ))
        );
        assert_eq!(renewing.note, Some(i18n::t(Key::AgentsCreditsNoBalance)));
    }

    #[test]
    fn a_workspace_pool_has_its_used_part_a_bar_and_the_renewal() {
        let mut state = with_login(codex(), chatgpt_login());
        let renews_at = now() + Duration::from_secs(14 * DAY);
        let pool = Limits::new(
            Billing::Subscription(Subscription::new(
                Vec::new(),
                Some(Credits::new(
                    Some(67_999.6),
                    Some(12_000.4),
                    Some(80_000.0),
                    Some(renews_at),
                )),
                None,
            )),
            Some(String::from("Enterprise")),
        );
        let _ = reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Ok(limits_usage(pool)), now()),
        );

        let vm = limits_of(&state).expect("the credits show");

        // Issue 17 of spec 2026-11-23-accounts-apart-from-profiles: after
        // the comma "resets" starts in lower case.
        let line = vm
            .credits()
            .as_ref()
            .and_then(|credits| credits.line.clone())
            .unwrap_or_default();
        assert!(!line.contains(", Resets"), "{line}");
        assert_eq!(
            vm.credits(),
            Some(&CreditsViewModel {
                value: i18n::filled(
                    Key::TplAgentsCreditsUsedOf,
                    &[("used", "12 000"), ("pool", "80 000")]
                ),
                percent: Some(15),
                line: left_and_renews("68 000", renews_at),
                note: None,
                freshness: RowFreshness::Current,
            })
        );
    }

    /// The review of PR #147: credits with extra usage and no window show
    /// the credits, as the left panel does, and the extra usage bar after
    /// them.
    #[test]
    fn credits_with_extra_usage_and_no_window_show_both() {
        let mut state = with_login(codex(), chatgpt_login());
        let extra =
            ExtraUsage::new(Some(4.2), Some(50.0), Some(String::from("USD")));
        let limits = Limits::new(
            Billing::Subscription(Subscription::new(
                Vec::new(),
                Some(Credits::new(Some(10.0), None, None, None)),
                Some(extra.clone()),
            )),
            None,
        );
        let _ = reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Ok(limits_usage(limits)), now()),
        );

        let vm = limits_of(&state).expect("the credits show");

        assert_eq!(
            vm.credits().map(|credits| credits.value.clone()),
            Some(i18n::filled(Key::TplAgentsCreditsLeft, &[("amount", "10")]))
        );
        assert_eq!(vm.windows(), [extra_usage_bar(&extra)]);
    }

    #[test]
    fn a_credits_answer_has_credits_and_no_windows() {
        let mut state = with_login(codex(), chatgpt_login());
        let limits = Limits::new(
            Billing::Subscription(Subscription::new(
                Vec::new(),
                Some(Credits::new(Some(10.0), None, None, None)),
                None,
            )),
            None,
        );
        let _ = reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Ok(limits_usage(limits)), now()),
        );

        let vm = limits_of(&state).expect("the credits show");

        assert!(vm.windows().is_empty());
        assert_eq!(
            vm.credits().map(|credits| credits.value.clone()),
            Some(i18n::filled(Key::TplAgentsCreditsLeft, &[("amount", "10")]))
        );
    }

    /// PR #147: one subscription reading with windows and credits shows
    /// both on the card; the credits row stays next to the windows.
    #[test]
    fn a_reading_with_windows_and_credits_shows_both() {
        let mut state = with_login(codex(), chatgpt_login());
        let limits = Limits::new(
            Billing::Subscription(Subscription::new(
                vec![LimitWindow::new(WindowId::hours(5), 30.0, None)],
                Some(Credits::new(Some(10.0), None, None, None)),
                None,
            )),
            None,
        );
        let _ = reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Ok(limits_usage(limits)), now()),
        );

        let vm = limits_of(&state).expect("the limits show");

        let windows: Vec<&str> =
            vm.windows().iter().map(|row| row.used.as_str()).collect();
        assert_eq!(windows, [crate::testing::percent_used_text(30)]);
        assert_eq!(
            vm.credits().map(|credits| credits.value.clone()),
            Some(i18n::filled(Key::TplAgentsCreditsLeft, &[("amount", "10")]))
        );
        assert!(vm.has_numbers());
    }

    /// Zero credits left are shown as 0, not hidden.
    #[test]
    fn zero_credits_left_show_as_zero() {
        let mut state = with_login(codex(), chatgpt_login());
        let limits = Limits::new(
            Billing::Subscription(Subscription::new(
                vec![LimitWindow::new(WindowId::hours(5), 30.0, None)],
                Some(Credits::new(Some(0.0), None, None, None)),
                None,
            )),
            None,
        );
        let _ = reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Ok(limits_usage(limits)), now()),
        );

        let vm = limits_of(&state).expect("the limits show");

        assert_eq!(
            vm.credits().map(|credits| credits.value.clone()),
            Some(i18n::filled(Key::TplAgentsCreditsLeft, &[("amount", "0")]))
        );
    }

    /// Review of PR #140, point 5: a known reset passes while a refresh
    /// fails. The percent of the period before stays, stale, with when it
    /// was observed, the countdown stops, and the next reset is unknown;
    /// nothing is set to zero.
    #[test]
    fn a_reset_passing_during_a_failed_refresh_leaves_the_next_unknown() {
        let mut state = with_login(claude(), claude_login());
        let two_hours_ago = now() - Duration::from_secs(2 * HOUR);
        let passed_reset = now() - Duration::from_secs(HOUR);
        let window =
            LimitWindow::new(WindowId::hours(5), 40.0, Some(passed_reset));
        let usage = Subscription::new(vec![window], None, None);
        read_limits(
            &mut state,
            Ok(Limits::new(Billing::Subscription(usage), None)),
            two_hours_ago,
        );
        let down = SourceError::Network(String::from("down"));
        read_limits(&mut state, Err(down), now());

        let vm = limits_of(&state).expect("the limits show");

        let row = &vm.windows()[0];
        assert_eq!(row.used, crate::testing::percent_used_text(40));
        assert_eq!(
            row.resets.as_deref(),
            Some(i18n::t(Key::AgentsNextResetUnknown))
        );
        assert_eq!(row.freshness, last_observed(two_hours_ago));
    }

    /// Review of PR #140, point 3: a stale five-hour value does not grey a
    /// fresh weekly one; a window the account has that was never read
    /// could not be retrieved, and a group of model windows missing at
    /// first is one row with no model name made up.
    #[test]
    fn each_row_tells_its_own_freshness() {
        let mut state = with_login(claude(), claude_login());
        let ten_minutes_ago = now() - Duration::from_secs(10 * MINUTE);
        let five_hours = LimitWindow::new(WindowId::hours(5), 30.0, None);
        let first = Subscription::new(vec![five_hours], None, None);
        read_limits(
            &mut state,
            Ok(Limits::new(Billing::Subscription(first), None)
                .with_missing(vec![UsagePart::Window { minutes: 10_080 }])),
            ten_minutes_ago,
        );
        let not_retrieved = limits_of(&state).expect("the limits show");
        let weekly = LimitWindow::new(WindowId::days(7), 60.0, None);
        let second = Subscription::new(vec![weekly], None, None);
        read_limits(
            &mut state,
            Ok(
                Limits::new(Billing::Subscription(second), None).with_missing(
                    vec![
                        UsagePart::Window { minutes: 300 },
                        UsagePart::ModelWindows { minutes: 10_080 },
                        UsagePart::ResetTimes,
                    ],
                ),
            ),
            now(),
        );

        let vm = limits_of(&state).expect("the limits show");

        assert_eq!(
            not_retrieved.windows()[1],
            UsageRowViewModel::not_retrieved(String::from("7 days"))
        );
        assert!(not_retrieved.has_numbers());
        let freshness: Vec<RowFreshness> = vm
            .windows()
            .iter()
            .map(|row| row.freshness.clone())
            .collect();
        assert_eq!(
            freshness,
            [
                last_observed(ten_minutes_ago),
                RowFreshness::Current,
                RowFreshness::NotRetrieved,
            ]
        );
        assert_eq!(
            vm.windows()[1].resets.as_deref(),
            Some(i18n::t(Key::AgentsResetNotRetrieved))
        );
        assert_eq!(
            vm.windows()[2].name,
            i18n::filled(Key::TplAgentsModelWindows, &[("length", "7 days")])
        );
    }

    /// A reading of only parts that could not be read shows rows, but no
    /// number.
    #[test]
    fn a_reading_of_only_missing_parts_has_no_numbers() {
        let mut state = with_login(claude(), claude_login());
        let nothing =
            Limits::new(Billing::Subscription(Subscription::default()), None)
                .with_missing(vec![UsagePart::Window { minutes: 300 }]);
        read_limits(&mut state, Ok(nothing), now());

        let vm = limits_of(&state).expect("the limits show");

        assert_eq!(vm.windows().len(), 1);
        assert!(!vm.has_numbers());
    }
}
