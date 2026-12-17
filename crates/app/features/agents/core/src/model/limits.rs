use std::time::SystemTime;

use jiff::tz::TimeZone;
use otty_agents::{
    Billing, Credits, ExtraUsage, LimitWindow, Percent, Subscription,
};
use otty_app_i18n::{self as i18n, Key};

use super::reset_time::resets_text;
use super::window_name::window_name;
use crate::accounts::limits::AccountLimits;
use crate::failure_text::failure_reasons;
use crate::last_good::KeptAnswer;

/// The Usage block of a subscription or credits profile on its page
/// (spec Decisions 5, 9 and 10): each usage window with its bar, the extra
/// usage, or the credits, with when they were read. The last good answer
/// stays, greyed, when a later read fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LimitsViewModel {
    /// When the usage was read, such as "Updated 2 min ago".
    pub(crate) updated: Option<String>,
    /// The usage windows of a subscription, or the credits of an account
    /// paid for by credits: its billing is one or the other.
    pub(crate) usage: LimitsUsage,
    /// Whether the usage is an older answer, drawn greyed, because the
    /// latest read failed.
    pub(crate) is_stale: bool,
    /// How old the usage is when the source read it from a record
    /// in a session file rather than told them as they are now.
    pub(crate) recorded: Option<String>,
    /// Why the latest read failed: the limits are not available, or could
    /// not be read again.
    pub(crate) failure: Option<String>,
}

impl LimitsViewModel {
    /// The limits of a profile at `now`, with the reset times in the
    /// user's `time_zone`, or in UTC when it is not known; `None` while
    /// there is nothing to draw: nothing was read yet, or the agent has no
    /// way to read limits.
    pub(crate) fn from_limits(
        limits: &AccountLimits,
        now: SystemTime,
        time_zone: Option<&TimeZone>,
    ) -> Option<Self> {
        if !limits.has_sources() {
            return None;
        }

        let (value, read_at, failures) = match limits.kept() {
            KeptAnswer::Nothing => return None,
            KeptAnswer::OnlyFailure(failures) => {
                return Some(Self {
                    updated: None,
                    usage: LimitsUsage::Windows(Vec::new()),
                    is_stale: false,
                    recorded: None,
                    failure: Some(i18n::with_error(
                        Key::TplAgentsLimitsNotAvailable,
                        &failure_reasons(failures),
                    )),
                });
            },
            KeptAnswer::Answer {
                value,
                read_at,
                failure,
            } => (value, read_at, failure),
        };

        let usage = match value.billing() {
            Billing::Subscription(usage) => {
                subscription_usage(usage, now, time_zone)
            },
            _ => LimitsUsage::Windows(Vec::new()),
        };

        Some(Self {
            updated: Some(updated_text(now, read_at)),
            usage,
            is_stale: failures.is_some(),
            recorded: value.recorded_at().map(|recorded_at| {
                i18n::filled(
                    Key::TplAgentsLimitsRecorded,
                    &[("time", &i18n::time_ago_since(now, recorded_at))],
                )
            }),
            failure: failures.map(|failures| {
                i18n::with_error(
                    Key::TplAgentsLimitsReadFailed,
                    &failure_reasons(failures),
                )
            }),
        })
    }
}

#[cfg(test)]
impl LimitsViewModel {
    /// The rows of the usage windows; none for credits.
    pub(crate) fn windows(&self) -> &[UsageRowViewModel] {
        match &self.usage {
            LimitsUsage::Windows(windows) => windows,
            LimitsUsage::Credits { .. } => &[],
        }
    }

    /// The credits; `None` for usage windows.
    pub(crate) fn credits(&self) -> Option<&CreditsViewModel> {
        match &self.usage {
            LimitsUsage::Credits { credits, .. } => Some(credits),
            LimitsUsage::Windows(_) => None,
        }
    }

    /// The extra usage shown with the credits; `None` for usage windows.
    pub(crate) fn extra_usage(&self) -> Option<&UsageRowViewModel> {
        match &self.usage {
            LimitsUsage::Credits { extra_usage, .. } => extra_usage.as_ref(),
            LimitsUsage::Windows(_) => None,
        }
    }
}

/// What the Usage block of a subscription shows: its usage windows or its
/// credits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LimitsUsage {
    /// One bar for each usage window, then the extra usage, in the order
    /// of the answer; none while nothing was read.
    Windows(Vec<UsageRowViewModel>),
    /// The credits of an account that told no usage window, then its
    /// extra usage, when it told one.
    Credits {
        /// The credits.
        credits: CreditsViewModel,
        /// The bar of the extra usage.
        extra_usage: Option<UsageRowViewModel>,
    },
}

/// One row of the Usage block: a usage window or the extra usage of a
/// subscription, or the money of an API key, its name on the left and its
/// value on the right, with a bar when it has a limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UsageRowViewModel {
    /// The name of the row, such as "5 hours" or "Today".
    pub(crate) name: String,
    /// How much is used, such as "42 % used", "$4.20 of $50" or "$12.40".
    pub(crate) used: String,
    /// How full the bar is, from 0 to 100; `None` draws no bar.
    pub(crate) percent: Option<u8>,
    /// When the window starts again, such as "Resets in 2 h 10 min, at
    /// 15:30".
    pub(crate) resets: Option<String>,
}

/// The credits of an account, ready to draw: the value on the right of
/// the Credits row, the bar only when the pool is known, the muted line
/// under it and the note of credits with no number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreditsViewModel {
    /// The credits used of the pool, such as "1 240 of 5 000 used", when
    /// both are known; else what is left, such as "3 760 left",
    /// "Unlimited" or "Available".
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

/// The bar of a usage window at `now`: the percent is rounded and kept
/// between 0 and 100. The reset is written from its time in the user's
/// `time_zone`, or, for a source that gives no time,
/// is the agent's own text.
fn window_bar(
    window: &LimitWindow,
    now: SystemTime,
    time_zone: Option<&TimeZone>,
) -> UsageRowViewModel {
    let percent = window.percent_used().rounded();

    UsageRowViewModel {
        name: window_name(window.id()),
        used: i18n::with_count(Key::TplAgentsPercentUsed, u64::from(percent)),
        percent: Some(percent),
        resets: match window.resets_at() {
            Some(resets_at) => Some(resets_text(now, resets_at, time_zone)),
            None => window.reset_text().map(str::to_string),
        },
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
    }
}

/// What the Usage block shows of `subscription`: a bar for each window
/// and the extra usage, or, with no window, the credits and the extra
/// usage bar, as the left panel shows the credits then. The card that
/// shows windows and credits together is the second stage of PR #140.
fn subscription_usage(
    subscription: &Subscription,
    now: SystemTime,
    time_zone: Option<&TimeZone>,
) -> LimitsUsage {
    let has_windows = !subscription.windows().is_empty();

    match (has_windows, subscription.credits()) {
        (false, Some(credits)) => LimitsUsage::Credits {
            credits: credits_window(credits, now, time_zone),
            extra_usage: subscription.extra_usage().map(extra_usage_bar),
        },
        _ => {
            let mut windows: Vec<UsageRowViewModel> = subscription
                .windows()
                .iter()
                .map(|window| window_bar(window, now, time_zone))
                .collect();
            windows.extend(subscription.extra_usage().map(extra_usage_bar));
            LimitsUsage::Windows(windows)
        },
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use otty_agents::{
        Account, Limits, Profile, SourceError, Subscription, Unavailable,
        WindowId,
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

        LimitsViewModel::from_limits(
            state.accounts().limits(account, state.registry())?,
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

    fn percent_used(percent: u64) -> String {
        i18n::with_count(Key::TplAgentsPercentUsed, percent)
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
                usage: LimitsUsage::Windows(vec![
                    UsageRowViewModel {
                        name: String::from("5 hours"),
                        used: percent_used(42),
                        percent: Some(42),
                        resets: resets_at(now() + HOUR_LATER),
                    },
                    UsageRowViewModel {
                        name: String::from("7 days"),
                        used: percent_used(100),
                        percent: Some(100),
                        resets: None,
                    },
                ]),
                is_stale: false,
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

        let text_bar = window_bar(&with_text, now(), Some(&moscow()));
        let both_bar = window_bar(&with_both, now(), Some(&moscow()));

        assert_eq!(
            text_bar.resets.as_deref(),
            Some("Resets 5pm (Europe/Berlin)")
        );
        assert_eq!(both_bar.resets, resets_at(now() + HOUR_LATER));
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
        assert!(!vm.is_stale, "the read itself answered");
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
        assert!(vm.is_stale);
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
        assert!(!vm.is_stale);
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
        assert_eq!(vm.extra_usage(), Some(&extra_usage_bar(&extra)));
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
}
