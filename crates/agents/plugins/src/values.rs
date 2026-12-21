//! The values of the plugin contracts turned into the values of this crate
//! and back: a profile as a part is asked about it, and the tokens,
//! times, providers, limits and money a part answers, and the parts of
//! the usage it could not read.

use std::time::{Duration, SystemTime};

use otty_agents::{
    Amount, Balance, Billing, Credits, Dollars, ExtraUsage, KeyLimit,
    LimitWindow, Limits, MoneyByKind, Profile, ProviderRef, Subscription,
    TokenCount, UsagePart, WindowId,
};
use otty_plugin_host::agents::agent::{
    PricedCost, Profile as PartProfile, ProviderRef as PartProviderRef,
    TokenCount as PartTokenCount,
};
use otty_plugin_host::agents::provider::{
    AccountUsage as PartUsage, Credits as PartCredits, Money,
    UsagePart as PartUsagePart,
};

use crate::timestamp::time_from_millis;

/// `profile` as an agent part is asked about it: the agent's id, the
/// folder, and whether it is the agent's default folder.
pub(crate) fn part_profile(profile: &Profile) -> PartProfile {
    PartProfile {
        agent: profile.agent().as_str().to_string(),
        folder: profile.config_dir().display().to_string(),
        is_default: profile.is_in_default_config_dir(),
    }
}

/// The time `millis` milliseconds after the Unix epoch; the epoch itself
/// for a time before it.
pub(crate) fn time_of(millis: i64) -> SystemTime {
    time_from_millis(millis as f64).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// The tokens of a part's answer. The part's reasoning tokens are a share
/// of its output, which OTTY counts already.
pub(crate) fn tokens_of(tokens: &PartTokenCount) -> TokenCount {
    TokenCount::new(tokens.input, tokens.cached, tokens.output)
        .with_cache_written(tokens.cache_written)
}

/// Money at API prices a part counted, kind by kind, as OTTY keeps it.
/// The total the part gives next to the kinds is their sum, which
/// [`MoneyByKind::total`] makes again.
pub(crate) fn money_by_kind(cost: &PricedCost) -> MoneyByKind {
    let micro = Dollars::from_micro_dollars;

    MoneyByKind::new(
        micro(cost.input),
        micro(cost.cache_written),
        micro(cost.cached),
        micro(cost.output),
    )
}

/// The provider a part names: by id, or by the host of a key's server,
/// in small letters.
pub(crate) fn provider_of(provider: &PartProviderRef) -> ProviderRef {
    match provider {
        PartProviderRef::Id(id) => ProviderRef::of_id(id.as_str()),
        PartProviderRef::Host(host) => {
            ProviderRef::Host(host.trim().to_ascii_lowercase())
        },
    }
}

/// The limits of a subscription in the usage a provider part read, built
/// once: its usage windows, its credits and its extra usage, any of them
/// together (spec 2026-11-16-agents-mode, Decision 19), with the plan
/// `plan` and the time the usage was true, when the part tells.
pub(crate) fn limits_of(limits: &PartUsage, plan: Option<String>) -> Limits {
    let windows: Vec<LimitWindow> = limits
        .windows
        .iter()
        .map(|window| {
            let length = window
                .length_minutes
                .map(|minutes| Duration::from_secs(u64::from(minutes) * 60));
            let mut id = WindowId::new(length);
            if let Some(model) = &window.model {
                id = id.for_model(model.as_str());
            }
            let resets_at = window.resets_at_ms.map(time_of);
            let limit = LimitWindow::new(id, window.percent_used, resets_at);

            match &window.reset_text {
                Some(text) => limit.with_reset_text(text.as_str()),
                None => limit,
            }
        })
        .collect();

    let credits = limits.credits.as_ref().map(credits_of);
    let extra_usage = limits.extra_usage.as_ref().map(|extra| {
        ExtraUsage::new(extra.used, extra.monthly_limit, extra.currency.clone())
    });
    let subscription = Subscription::new(windows, credits, extra_usage);

    let read = Limits::new(Billing::Subscription(subscription), plan);
    match limits.recorded_at_ms {
        Some(millis) => read.with_recorded_at(time_of(millis)),
        None => read,
    }
}

/// The parts a subscription could not read in `usage`, as OTTY's own
/// parts, in the order the part named them first, each once (spec
/// 2026-11-16-agents-mode, Decision 19). Only the parts of a subscription
/// are kept: its windows, the windows of its models, the exact reset
/// times, the extra usage and the credits. A part whose value `limits`,
/// as OTTY built them, holds is read, so it is left out even when the
/// part named it; a group, the windows of single models, names only what
/// the limits do not hold, so it stays, even with no window. The exact
/// reset times are those of the windows the limits hold, so they stay only
/// next to a window with no exact reset.
pub(crate) fn limits_missing(
    usage: &PartUsage,
    limits: &Limits,
) -> Vec<UsagePart> {
    let Billing::Subscription(subscription) = limits.billing() else {
        return Vec::new();
    };

    missing_where(usage, |part| match part {
        UsagePart::Window { minutes } => {
            !holds_window(subscription.windows(), *minutes)
        },
        UsagePart::ModelWindows { .. } => true,
        UsagePart::ResetTimes => subscription
            .windows()
            .iter()
            .any(|window| window.resets_at().is_none()),
        UsagePart::ExtraUsage => subscription.extra_usage().is_none(),
        UsagePart::Credits => subscription.credits().is_none(),
        _ => false,
    })
}

/// The parts a key could not read in `usage`, as [`limits_missing`] gives
/// them for a subscription. Only the parts of a key are kept: the money
/// left, the key's limit, the money spent this month and the credits; a
/// part whose value `balance`, as OTTY built it, holds is read. An amount
/// that is not a number is not in the balance, so its part stays.
pub(crate) fn balance_missing(
    usage: &PartUsage,
    balance: &Balance,
) -> Vec<UsagePart> {
    missing_where(usage, |part| match part {
        UsagePart::MoneyLeft => balance.left().is_none(),
        UsagePart::KeyLimit => balance.key_limit().is_none(),
        UsagePart::SpentThisMonth => balance.spent_this_month().is_none(),
        UsagePart::Credits => balance.credits().is_none(),
        _ => false,
    })
}

/// The credits a part read.
pub(crate) fn credits_of(credits: &PartCredits) -> Credits {
    if credits.is_unlimited {
        return Credits::unlimited();
    }

    Credits::new(
        credits.left,
        credits.used,
        credits.pool,
        credits.renews_at_ms.map(time_of),
    )
}

/// An amount of money the part read; `None` when it is not a number.
pub(crate) fn amount_of(money: &Money) -> Option<Amount> {
    Amount::new(money.amount, &money.currency)
}

/// What a key told in `usage`: the money left, the key's own limit, the
/// money spent this month, with its kinds when the part counted it at API
/// prices, the credits, and the time the money was true, when the part
/// read it from an older record.
pub(crate) fn balance_of(usage: &PartUsage) -> Balance {
    let key_limit = usage.key_limit.as_ref().and_then(|limit| {
        let used = amount_of(&limit.used)?;
        Some(KeyLimit::new(
            used,
            limit.limit.as_ref().and_then(amount_of),
        ))
    });

    let balance =
        Balance::new(usage.left.as_ref().and_then(amount_of), key_limit)
            .with_spent_this_month(
                usage.spent_this_month.as_ref().and_then(amount_of),
            )
            .with_spent_by_kind(
                usage
                    .spent_this_month
                    .as_ref()
                    .and_then(|spent| spent.by_kind.as_ref())
                    .map(money_by_kind),
            )
            .with_credits(usage.credits.as_ref().map(credits_of));

    match usage.recorded_at_ms {
        Some(millis) => balance.with_recorded_at(time_of(millis)),
        None => balance,
    }
}

/// The parts `usage` names missing for which `is_missing` holds, as OTTY's
/// own parts, each once, in the order the part named them first.
fn missing_where(
    usage: &PartUsage,
    is_missing: impl Fn(&UsagePart) -> bool,
) -> Vec<UsagePart> {
    let mut missing = Vec::new();

    for part in usage.missing.iter().map(|part| usage_part_of(*part)) {
        if is_missing(&part) && !missing.contains(&part) {
            missing.push(part);
        }
    }

    missing
}

/// Whether `windows` hold the window of every model of `minutes`.
fn holds_window(windows: &[LimitWindow], minutes: u32) -> bool {
    let length = Duration::from_secs(u64::from(minutes) * 60);

    windows.iter().any(|window| {
        window.id().model().is_none() && window.id().length() == Some(length)
    })
}

/// OTTY's part of the contract's usage part `part`: the same list.
fn usage_part_of(part: PartUsagePart) -> UsagePart {
    match part {
        PartUsagePart::Window(minutes) => UsagePart::Window { minutes },
        PartUsagePart::ModelWindows(minutes) => {
            UsagePart::ModelWindows { minutes }
        },
        PartUsagePart::ResetTimes => UsagePart::ResetTimes,
        PartUsagePart::ExtraUsage => UsagePart::ExtraUsage,
        PartUsagePart::Credits => UsagePart::Credits,
        PartUsagePart::MoneyLeft => UsagePart::MoneyLeft,
        PartUsagePart::KeyLimit => UsagePart::KeyLimit,
        PartUsagePart::SpentThisMonth => UsagePart::SpentThisMonth,
    }
}

#[cfg(test)]
mod tests {
    use otty_plugin_host::agents::provider::{
        ExtraUsage as PartExtraUsage, KeyLimit as PartKeyLimit,
        LimitWindow as PartWindow, UsagePart as PartUsagePart,
    };

    use super::*;
    use crate::testing::empty_usage;

    /// The limits of `usage` with its own plan.
    fn limits(usage: &PartUsage) -> Limits {
        limits_of(usage, usage.plan.clone())
    }

    /// The parts a subscription answering `usage` could not read.
    fn subscription_missing(usage: &PartUsage) -> Vec<UsagePart> {
        limits_missing(usage, &limits(usage))
    }

    /// The parts a key answering `usage` could not read.
    fn key_missing(usage: &PartUsage) -> Vec<UsagePart> {
        balance_missing(usage, &balance_of(usage))
    }

    fn part_limits(
        windows: Vec<PartWindow>,
        credits: Option<PartCredits>,
    ) -> PartUsage {
        PartUsage {
            windows,
            credits,
            plan: Some("Pro".to_string()),
            ..empty_usage()
        }
    }

    #[test]
    fn usage_windows_keep_their_length_model_and_reset() {
        let window = PartWindow {
            length_minutes: Some(300),
            model: Some("Opus".to_string()),
            percent_used: 62.0,
            resets_at_ms: Some(1_000),
            reset_text: None,
        };

        let limits = limits(&part_limits(vec![window], None));

        let Billing::Subscription(usage) = limits.billing() else {
            panic!("a subscription: {limits:?}");
        };
        let window = &usage.windows()[0];
        assert_eq!(window.id(), &WindowId::hours(5).for_model("Opus"));
        assert_eq!(window.resets_at(), Some(time_of(1_000)));
        assert_eq!(limits.plan(), Some("Pro"));
    }

    #[test]
    fn credits_with_no_window_are_credits() {
        let credits = PartCredits {
            left: Some(12.0),
            used: None,
            pool: Some(20.0),
            renews_at_ms: None,
            is_unlimited: false,
        };

        let limits = limits(&part_limits(Vec::new(), Some(credits)));

        assert_eq!(
            limits.billing(),
            &Billing::Subscription(Subscription::new(
                Vec::new(),
                Some(Credits::new(Some(12.0), None, Some(20.0), None)),
                None,
            ))
        );
    }

    /// A window of `minutes` of `model`, used `percent_used`, with the
    /// exact reset `resets_at_ms` and the reset text `reset_text`.
    fn window(
        minutes: Option<u32>,
        model: Option<&str>,
        resets_at_ms: Option<i64>,
        reset_text: Option<&str>,
    ) -> PartWindow {
        PartWindow {
            length_minutes: minutes,
            model: model.map(String::from),
            percent_used: 10.0,
            resets_at_ms,
            reset_text: reset_text.map(String::from),
        }
    }

    /// The ids of the windows of `limits`.
    fn window_ids(limits: &Limits) -> Vec<WindowId> {
        let Billing::Subscription(usage) = limits.billing() else {
            panic!("a subscription: {limits:?}");
        };

        usage
            .windows()
            .iter()
            .map(|window| window.id().clone())
            .collect()
    }

    /// Decision 19 of spec 2026-11-16-agents-mode: each part of the
    /// contract's fixed list is the same part of OTTY's, a window with its
    /// length, in the order the part named them.
    #[test]
    fn every_missing_part_of_the_contract_is_one_of_otty_s() {
        let usage = PartUsage {
            missing: vec![
                PartUsagePart::Window(300),
                PartUsagePart::Window(1440),
                PartUsagePart::Window(10080),
                PartUsagePart::ModelWindows(10080),
                PartUsagePart::ResetTimes,
                PartUsagePart::ExtraUsage,
                PartUsagePart::Credits,
                PartUsagePart::MoneyLeft,
                PartUsagePart::KeyLimit,
                PartUsagePart::SpentThisMonth,
            ],
            ..part_limits(vec![window(None, None, None, None)], None)
        };

        assert_eq!(
            subscription_missing(&usage),
            [
                UsagePart::Window { minutes: 300 },
                UsagePart::Window { minutes: 1440 },
                UsagePart::Window { minutes: 10080 },
                UsagePart::ModelWindows { minutes: 10080 },
                UsagePart::ResetTimes,
                UsagePart::ExtraUsage,
                UsagePart::Credits,
            ]
        );
        assert_eq!(
            key_missing(&usage),
            [
                UsagePart::Credits,
                UsagePart::MoneyLeft,
                UsagePart::KeyLimit,
                UsagePart::SpentThisMonth,
            ]
        );
    }

    /// The review of PR #147: exact reset times are missing only of a
    /// window the subscription holds, so with no window the marker tells
    /// nothing.
    #[test]
    fn missing_reset_times_with_no_window_are_nothing() {
        let usage = PartUsage {
            missing: vec![PartUsagePart::ResetTimes],
            ..part_limits(Vec::new(), None)
        };

        let read = limits(&usage).with_missing(subscription_missing(&usage));

        assert!(read.missing().is_empty());
        assert!(read.is_nothing());
    }

    /// The review of PR #147: exact reset times are missing only while a
    /// window the subscription holds has none; when every window has its
    /// exact reset, the marker tells nothing.
    #[test]
    fn missing_reset_times_stay_only_next_to_a_window_with_no_exact_reset() {
        let exact = window(Some(300), None, Some(60_000), None);
        let text_only = window(Some(10080), None, None, Some("Resets Monday"));
        let missing = vec![PartUsagePart::ResetTimes];
        let every_exact = PartUsage {
            missing: missing.clone(),
            ..part_limits(vec![exact.clone()], None)
        };
        let one_without = PartUsage {
            missing,
            ..part_limits(vec![exact, text_only], None)
        };

        assert!(subscription_missing(&every_exact).is_empty());
        assert_eq!(subscription_missing(&one_without), [UsagePart::ResetTimes]);
    }

    /// The windows of the models are a group: with no window the marker
    /// still tells that they apply and were not read.
    #[test]
    fn missing_model_windows_with_no_window_are_a_reading() {
        let usage = PartUsage {
            missing: vec![PartUsagePart::ModelWindows(10080)],
            ..part_limits(Vec::new(), None)
        };

        let read = limits(&usage).with_missing(subscription_missing(&usage));

        assert_eq!(
            read.missing(),
            [UsagePart::ModelWindows { minutes: 10080 }]
        );
        assert!(!read.is_nothing());
    }

    /// The review of PR #147: a subscription keeps no marker of a key's
    /// money, so one that told only its plan and the money left as
    /// missing told nothing.
    #[test]
    fn a_subscription_with_only_a_marker_of_money_is_nothing() {
        let usage = PartUsage {
            missing: vec![PartUsagePart::MoneyLeft],
            ..part_limits(Vec::new(), None)
        };

        let read = limits(&usage).with_missing(subscription_missing(&usage));

        assert_eq!(read.plan(), Some("Pro"));
        assert!(read.is_nothing());
    }

    /// A key keeps no extra usage and no marker of it: neither belongs
    /// to a key.
    #[test]
    fn a_key_keeps_neither_the_extra_usage_nor_its_marker() {
        let usage = PartUsage {
            extra_usage: Some(PartExtraUsage {
                used: Some(4.2),
                monthly_limit: Some(50.0),
                currency: Some("USD".to_string()),
            }),
            missing: vec![PartUsagePart::ExtraUsage],
            ..part_limits(Vec::new(), None)
        };

        let read = balance_of(&usage).with_missing(key_missing(&usage));

        assert!(read.missing().is_empty());
        assert!(read.is_nothing());
    }

    /// Usage that names no missing part is complete.
    #[test]
    fn usage_with_no_missing_part_misses_nothing() {
        assert!(
            subscription_missing(&part_limits(Vec::new(), None)).is_empty()
        );
    }

    /// Windows of five hours, a day and a week keep their lengths: a
    /// length the contract has no case for needs none.
    #[test]
    fn windows_of_300_1440_and_10080_minutes_keep_their_lengths() {
        let windows = vec![
            window(Some(300), None, None, None),
            window(Some(1440), None, None, None),
            window(Some(10080), None, None, None),
        ];

        let limits = limits(&part_limits(windows, None));

        assert_eq!(
            window_ids(&limits),
            [WindowId::hours(5), WindowId::days(1), WindowId::days(7)]
        );
    }

    /// Two models with weekly windows of their own and the weekly window
    /// of every model are three windows.
    #[test]
    fn two_models_of_the_same_length_and_the_window_of_every_model_stay_apart()
    {
        let windows = vec![
            window(Some(10080), None, None, None),
            window(Some(10080), Some("Opus"), None, None),
            window(Some(10080), Some("Sonnet"), None, None),
        ];

        let limits = limits(&part_limits(windows, None));

        assert_eq!(
            window_ids(&limits),
            [
                WindowId::days(7),
                WindowId::days(7).for_model("Opus"),
                WindowId::days(7).for_model("Sonnet"),
            ]
        );
    }

    /// A window whose length the part does not know stays as it was
    /// read, with no length made up.
    #[test]
    fn a_window_with_no_length_is_kept_as_it_was_read() {
        let limits =
            limits(&part_limits(vec![window(None, None, None, None)], None));

        assert_eq!(window_ids(&limits), [WindowId::new(None)]);
    }

    /// An exact reset the part could not read leaves the reset text the
    /// agent wrote, and the exact time of another window.
    #[test]
    fn a_missing_exact_reset_keeps_the_text_of_the_reset() {
        let usage = PartUsage {
            missing: vec![PartUsagePart::ResetTimes],
            ..part_limits(
                vec![
                    window(Some(300), None, None, Some("Resets 5pm")),
                    window(Some(10080), None, Some(1_000), None),
                ],
                None,
            )
        };

        let limits = limits(&usage);

        let Billing::Subscription(windows) = limits.billing() else {
            panic!("a subscription: {limits:?}");
        };
        assert_eq!(windows.windows()[0].reset_text(), Some("Resets 5pm"));
        assert_eq!(windows.windows()[0].resets_at(), None);
        assert_eq!(windows.windows()[1].resets_at(), Some(time_of(1_000)));
        assert_eq!(subscription_missing(&usage), [UsagePart::ResetTimes]);
    }

    /// Decision 19: a value the answer holds is read, even when the part
    /// named it missing too.
    #[test]
    fn a_value_named_missing_too_is_read() {
        let usage = PartUsage {
            credits: Some(PartCredits {
                left: Some(0.0),
                used: None,
                pool: None,
                renews_at_ms: None,
                is_unlimited: false,
            }),
            missing: vec![
                PartUsagePart::Window(300),
                PartUsagePart::Credits,
                PartUsagePart::Window(10080),
            ],
            ..part_limits(vec![window(Some(300), None, None, None)], None)
        };

        assert_eq!(
            subscription_missing(&usage),
            [UsagePart::Window { minutes: 10080 }]
        );
    }

    /// The review of PR #147: a value OTTY can not turn into a number is
    /// dropped, so a marker of it stays: the usage then names it missing.
    #[test]
    fn a_value_that_is_not_a_number_stays_missing() {
        let nan = Money {
            amount: f64::NAN,
            currency: "USD".to_string(),
            by_kind: None,
        };
        let usage = PartUsage {
            left: Some(nan.clone()),
            key_limit: Some(PartKeyLimit {
                used: nan.clone(),
                limit: None,
            }),
            spent_this_month: Some(nan),
            missing: vec![
                PartUsagePart::MoneyLeft,
                PartUsagePart::KeyLimit,
                PartUsagePart::SpentThisMonth,
            ],
            ..part_limits(Vec::new(), None)
        };

        assert_eq!(
            key_missing(&usage),
            [
                UsagePart::MoneyLeft,
                UsagePart::KeyLimit,
                UsagePart::SpentThisMonth
            ]
        );
    }

    /// The review of PR #147: a part named twice is missing once, in the
    /// order the plugin named the parts first.
    #[test]
    fn a_part_named_twice_is_missing_once_in_the_plugin_s_order() {
        let usage = PartUsage {
            missing: vec![
                PartUsagePart::ExtraUsage,
                PartUsagePart::Window(300),
                PartUsagePart::ExtraUsage,
                PartUsagePart::ResetTimes,
                PartUsagePart::Window(300),
            ],
            ..part_limits(vec![window(None, None, None, None)], None)
        };

        assert_eq!(
            subscription_missing(&usage),
            [
                UsagePart::ExtraUsage,
                UsagePart::Window { minutes: 300 },
                UsagePart::ResetTimes,
            ]
        );
    }

    /// The window of one model does not answer for the missing window of
    /// every model of the same length.
    #[test]
    fn a_window_of_a_model_leaves_the_window_of_every_model_missing() {
        let usage = PartUsage {
            missing: vec![PartUsagePart::Window(10080)],
            ..part_limits(
                vec![window(Some(10080), Some("Opus"), None, None)],
                None,
            )
        };

        assert_eq!(
            subscription_missing(&usage),
            [UsagePart::Window { minutes: 10080 }]
        );
    }

    /// A group names only the windows the answer does not hold: the Opus
    /// window is read, and the marker stays for the models left out.
    #[test]
    fn a_group_marker_names_only_the_windows_the_answer_does_not_hold() {
        let usage = PartUsage {
            missing: vec![PartUsagePart::ModelWindows(10080)],
            ..part_limits(
                vec![window(Some(10080), Some("Opus"), None, None)],
                None,
            )
        };

        let limits = limits(&usage);

        assert_eq!(window_ids(&limits), [WindowId::days(7).for_model("Opus")]);
        assert_eq!(
            subscription_missing(&usage),
            [UsagePart::ModelWindows { minutes: 10080 }]
        );
    }

    /// Usage at zero is a value the provider observed.
    #[test]
    fn zero_usage_is_a_value() {
        let limits = limits(&part_limits(
            vec![PartWindow {
                percent_used: 0.0,
                ..window(Some(300), None, None, None)
            }],
            None,
        ));

        assert!(!limits.is_nothing());
    }

    #[test]
    fn a_host_is_kept_in_small_letters_and_an_id_as_it_is() {
        let host = PartProviderRef::Host(" API.Tealcloud.example ".to_string());
        let id = PartProviderRef::Id("openai".to_string());

        assert_eq!(
            provider_of(&host),
            ProviderRef::Host("api.tealcloud.example".to_string())
        );
        assert_eq!(provider_of(&id), ProviderRef::of_id("openai"));
    }
}
