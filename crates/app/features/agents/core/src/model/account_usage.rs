//! The usage block of an account page (spec 2026-11-19, Decision 5),
//! named after what the account has: Limits (usage windows of a
//! subscription), Credits, or Money (Left, the money left on the account;
//! Key limit, of a key with a limit; Credits of a key's account; Spent this
//! month, from the bill or the provider's count). An account's money is
//! only what its provider tells: the tokens of the profiles do not count
//! for it (spec 2026-11-23-accounts-apart-from-profiles, Decision 1).
//! There is no budget: OTTY only shows. Each row comes from the account's
//! numbers metric by metric: a value a later read could not read again
//! stays, greyed, with when it was last observed (review of PR #140).

use std::time::SystemTime;

use otty_agents::{
    Account, AccountKind, Amount, Credits, FoundIn, KeyLimit, MoneyByKind,
    SourceError,
};
use otty_app_i18n::{self as i18n, Key};

use super::limits::{
    LimitsUsage, LimitsViewModel, RowFreshness, UsageRowViewModel,
    credits_left, share_of, updated_text,
};
use super::money::{
    MoneyViewModel, OrganizationBillViewModel, SpentAtApiPricesViewModel,
};
use crate::accounts::account_reads::AccountRead;
use crate::accounts::spent_this_month::SpentThisMonth;
use crate::accounts::usage_readings::Metric;
use crate::failure_text::{named_failure, source_error_text};
use crate::state::AgentsState;

/// The usage block of an account page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AccountUsageViewModel {
    /// The usage windows of a subscription.
    Limits(LimitsViewModel),
    /// The credits of an account paid for by credits.
    Credits(LimitsViewModel),
    /// The money of an account paid per token.
    Money(MoneyViewModel),
}

impl AccountUsageViewModel {
    /// The title of the block: "Limits", "Credits" or "Money".
    pub(crate) fn title(&self) -> &'static str {
        match self {
            Self::Limits(_) => i18n::t(Key::AgentsNumberLimits),
            Self::Credits(_) => i18n::t(Key::AgentsFieldCredits),
            Self::Money(_) => i18n::t(Key::AgentsNumberMoney),
        }
    }

    /// Whether the block shows a number a read gave, current or stale,
    /// not only rows that could not be retrieved or why the reads failed.
    pub(crate) fn has_numbers(&self) -> bool {
        match self {
            Self::Limits(limits) | Self::Credits(limits) => {
                limits.has_numbers()
            },
            Self::Money(money) => {
                let has_spent = money.spent.is_some()
                    || money.spent_at_api_prices.is_some()
                    || matches!(
                        money.organization_bill,
                        Some(OrganizationBillViewModel::Read(_))
                    );

                money.rows.iter().any(UsageRowViewModel::has_number)
                    || (has_spent
                        && money.spent_freshness != RowFreshness::NotRetrieved)
            },
        }
    }

    /// The usage of `account` at `now`; `None` while nothing is known.
    pub(crate) fn of(
        state: &AgentsState,
        account: &Account,
        now: SystemTime,
    ) -> Option<Self> {
        match account.kind() {
            AccountKind::Subscription => limits(state, account, now),
            _ => money(state, account, now).map(Self::Money),
        }
    }
}

/// The amount `amount` in its currency, such as "$4.20" or "¥110.00".
pub(crate) fn amount_text(amount: &Amount) -> String {
    i18n::money(amount.value(), Some(amount.currency()))
}

/// What `spent` this month is, in its currency, such as "$44.87": the
/// bill of this month, or the amount counted; with no mark of an
/// estimate, which each place adds its own way.
pub(crate) fn spent_amount_text(spent: &SpentThisMonth<'_>) -> String {
    match spent {
        SpentThisMonth::Bill { bill, .. } => {
            i18n::dollars(bill.this_month().cents())
        },
        SpentThisMonth::Counted { amount, .. }
        | SpentThisMonth::AtApiPrices { amount, .. } => amount_text(amount),
    }
}

/// The usage windows and the credits of a subscription, as the reads of
/// its provider part left them. The login hint is left out: the need of
/// the page says what to do.
fn limits(
    state: &AgentsState,
    account: &Account,
    now: SystemTime,
) -> Option<AccountUsageViewModel> {
    let read = state.accounts().usage_of(account, state.registry())?;
    let limits = LimitsViewModel::of(read, now, state.time_zone())?;

    // An account that told only its credits has the Credits card.
    let LimitsUsage { windows, credits } = &limits.usage;
    if windows.is_empty() && credits.is_some() {
        return Some(AccountUsageViewModel::Credits(limits));
    }
    Some(AccountUsageViewModel::Limits(limits))
}

/// The money of an account paid per token: what its own key told, the
/// money left on it, the limit of the key and its credits, then what it
/// spent this month, each row with its own freshness, and why the latest
/// read failed when it did.
fn money(
    state: &AgentsState,
    account: &Account,
    now: SystemTime,
) -> Option<MoneyViewModel> {
    let own = state.accounts().reads().of(account);
    let spent = spent_money(state, account, own, now);
    let Some(own) = own else {
        return spent;
    };

    let readings = own.readings();
    let mut rows = balance_rows(own, now);
    let failure = own
        .failure()
        .map(|error| own_failure_text(state, account, error));
    if rows.is_empty() && spent.is_none() && failure.is_none() {
        return None;
    }

    let mut vm = spent.unwrap_or_default();
    rows.append(&mut vm.rows);
    vm.rows = rows;
    if let Some(read_at) = readings.read_at() {
        vm.updated = Some(updated_text(now, read_at));
    }
    if failure.is_some() {
        vm.failure = failure;
    }
    Some(vm)
}

/// The rows of what the key of an account told at `now`: Left, the money
/// left on the account, Key limit, what the key used of its limit, and
/// Credits, what is left of the credits of the account.
fn balance_rows(read: &AccountRead, now: SystemTime) -> Vec<UsageRowViewModel> {
    let readings = read.readings();

    let left = readings.money_left().map(|left| {
        metric_row(left, i18n::t(Key::AgentsLeft), now, |left| {
            UsageRowViewModel {
                used: amount_text(left),
                ..UsageRowViewModel::default()
            }
        })
    });
    let key_limit = readings.key_limit().map(|limit| {
        metric_row(limit, i18n::t(Key::AgentsKeyLimit), now, key_limit_row)
    });
    let credits = readings
        .credits()
        .and_then(|credits| credits_row(credits, now));

    left.into_iter().chain(key_limit).chain(credits).collect()
}

/// The row named `name` of `metric` at `now`: what `row` makes of its
/// value, with its freshness, or that it could not be retrieved.
fn metric_row<T>(
    metric: &Metric<T>,
    name: &str,
    now: SystemTime,
    row: impl Fn(&T) -> UsageRowViewModel,
) -> UsageRowViewModel {
    let Metric::Observed(observed) = metric else {
        return UsageRowViewModel::not_retrieved(name.to_string());
    };

    UsageRowViewModel {
        name: name.to_string(),
        freshness: freshness_of(
            observed.is_stale(),
            observed.observed_at(),
            now,
        ),
        ..row(observed.value())
    }
}

/// The row of the credits of a key's account; none for credits that tell
/// no number left.
fn credits_row(
    credits: &Metric<Credits>,
    now: SystemTime,
) -> Option<UsageRowViewModel> {
    let name = i18n::t(Key::AgentsFieldCredits);
    if let Metric::Observed(observed) = credits {
        credits_left(observed.value())?;
    }

    Some(metric_row(credits, name, now, |credits| {
        UsageRowViewModel {
            used: credits_left(credits).unwrap_or_default(),
            ..UsageRowViewModel::default()
        }
    }))
}

/// The row of the limit of a key: "$12.30 of $50.00" with a bar, or
/// "$0.50, no limit".
fn key_limit_row(key_limit: &KeyLimit) -> UsageRowViewModel {
    let used = amount_text(key_limit.used());
    let (text, percent) = match key_limit.limit() {
        Some(limit) => {
            let text = i18n::filled(
                Key::TplAgentsKeyLimitUsed,
                &[("used", &used), ("limit", &amount_text(limit))],
            );
            let percent =
                share_of(Some(key_limit.used().value()), Some(limit.value()));
            (text, percent)
        },
        None => (
            i18n::filled(Key::TplAgentsKeyUsedNoLimit, &[("used", &used)]),
            None,
        ),
    };

    UsageRowViewModel {
        name: i18n::t(Key::AgentsKeyLimit).to_string(),
        used: text,
        percent,
        resets: None,
        freshness: RowFreshness::Current,
    }
}

/// The freshness of a value observed at `observed_at`, stale when
/// `is_stale`, at `now`.
fn freshness_of(
    is_stale: bool,
    observed_at: SystemTime,
    now: SystemTime,
) -> RowFreshness {
    if !is_stale {
        return RowFreshness::Current;
    }

    RowFreshness::Stale(i18n::filled(
        Key::TplAgentsLastObserved,
        &[("time", &i18n::time_ago_since(now, observed_at))],
    ))
}

/// Why the own read of `account` failed: the provider whose part read it
/// and the reason, such as "Example Cloud: the key was refused".
fn own_failure_text(
    state: &AgentsState,
    account: &Account,
    error: &SourceError,
) -> String {
    let reason = source_error_text(error);

    match state.registry().reader_of(account) {
        Some(provider) => named_failure(provider.name(), &reason),
        None => reason,
    }
}

/// The money spent this month of `account`, from `own`, what was read of
/// it, by the first source that tells it ([`SpentThisMonth`]), stale when
/// a later read could not read it again; "Could not retrieve" when the
/// provider part could not read it yet; with none, only why the bill
/// could not be read with the admin key, if it could not. The bill is the
/// row "Organization bill", which waits for an admin key on an
/// organization whose bill was not read (issue 24). A bill kept from an
/// earlier read shows stale, with why the latest read failed (owner,
/// 2026-12-14).
fn spent_money(
    state: &AgentsState,
    account: &Account,
    own: Option<&AccountRead>,
    now: SystemTime,
) -> Option<MoneyViewModel> {
    let own = own?;
    let mut vm = MoneyViewModel::default();
    let bill_failure = own.bill().failure().map(|error| {
        i18n::with_error(
            Key::TplAgentsBillReadFailed,
            &source_error_text(error),
        )
    });

    let Some(spent) = SpentThisMonth::of(own) else {
        if matches!(
            own.readings().spent_this_month(),
            Some(Metric::NotRetrieved)
        ) {
            vm.spent = Some(i18n::t(Key::AgentsCouldNotRetrieve).to_string());
            vm.spent_freshness = RowFreshness::NotRetrieved;
            vm.failure = bill_failure;
            return Some(vm);
        }
        vm.failure = Some(bill_failure?);
        return Some(vm);
    };

    let amount = spent_amount_text(&spent);
    match spent {
        SpentThisMonth::Bill { .. } => {
            vm.organization_bill =
                Some(OrganizationBillViewModel::Read(amount));
        },
        SpentThisMonth::Counted { .. } => vm.spent = Some(amount),
        SpentThisMonth::AtApiPrices { by_kind, .. } => {
            vm.spent_at_api_prices =
                Some(spent_at_api_prices(state, account, &amount, by_kind)?);
        },
    }

    if vm.organization_bill.is_none()
        && account.kind() == AccountKind::Organization
    {
        vm.organization_bill =
            Some(OrganizationBillViewModel::WaitsForAdminKey);
    }
    vm.spent_freshness =
        freshness_of(spent.is_stale(), spent.observed_at(), now);
    vm.updated = Some(updated_text(now, spent.observed_at()));
    vm.failure = bill_failure;
    Some(vm)
}

/// What the agent's sessions spent through `account` this month, `spent`
/// made of `by_kind` at API prices, with the mark of the list prices read
/// and the agent of the first profile the account was found in; `None`
/// before the prices are read, as the part could not have priced it.
fn spent_at_api_prices(
    state: &AgentsState,
    account: &Account,
    spent: &str,
    by_kind: &MoneyByKind,
) -> Option<SpentAtApiPricesViewModel> {
    let prices = state.prices().last_good()?;
    let agent = account.found_in().iter().find_map(|place| match place {
        FoundIn::ProfileFolder { agent, .. } => Some(state.agent_name(agent)),
        _ => None,
    });

    Some(SpentAtApiPricesViewModel::of(
        spent,
        by_kind,
        agent,
        prices,
        state.time_zone(),
    ))
}

#[cfg(test)]
mod tests {
    use otty_agents::{
        Balance, Billing, Credits, DaySpend, Limits, ModelTokens, ProviderRef,
        Spend, Subscription, TokenCount,
    };

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::testing::{
        at, bill_loaded, bill_of, chatgpt_login, chatgpt_with_limits, claude,
        codex, connected, five_hour_limits, kind_line, now, organization,
        price_table, reduce, saved_with_given_key, set_prices, spend_loaded,
        usage_loaded, with_accounts,
    };
    use crate::types::SpendCount;

    /// Two million input tokens of Claude Sonnet sent to Anthropic today,
    /// 2026-11-16: $6.00 at the made-up prices.
    fn anthropic_spend() -> Spend {
        let tokens = ModelTokens::new(
            Some("claude-sonnet-4-5"),
            TokenCount::new(2_000_000, 0, 0),
            1,
        )
        .with_provider(Some(ProviderRef::of_id("anthropic")));

        Spend::new(
            vec![DaySpend::new(jiff::civil::date(2026, 11, 16), vec![tokens])],
            Vec::new(),
        )
    }

    /// Money spent this month, such as a bill.
    fn exact(amount: &str) -> Option<String> {
        Some(String::from(amount))
    }

    #[test]
    fn a_subscription_shows_its_windows_in_a_limits_block() {
        let state = chatgpt_with_limits(five_hour_limits(42.0));

        let usage = AccountUsageViewModel::of(&state, &chatgpt_login(), now());

        let Some(AccountUsageViewModel::Limits(limits)) = usage else {
            panic!("a subscription has limits");
        };
        assert_eq!(limits.windows().len(), 1);
        assert_eq!(
            limits.windows()[0].used,
            i18n::with_count(Key::TplAgentsPercentUsed, 42)
        );
        assert_eq!(limits.updated, Some(updated_text(now(), at(10))));
        assert_eq!(limits.windows()[0].freshness, RowFreshness::Current);
    }

    /// Spec 2026-11-19, Decision 9: the last good numbers stay, greyed,
    /// and the need of the page says what to do, not the block.
    #[test]
    fn a_failed_read_keeps_the_last_limits_greyed() {
        let mut state = chatgpt_with_limits(five_hour_limits(42.0));
        let _ = reduce(
            &mut state,
            usage_loaded(
                &chatgpt_login(),
                Err(crate::testing::login_expired()),
                at(20),
            ),
        );

        let usage = AccountUsageViewModel::of(&state, &chatgpt_login(), now());

        let Some(AccountUsageViewModel::Limits(limits)) = usage else {
            panic!("the last limits stay");
        };
        assert!(limits.windows()[0].freshness.is_greyed());
        assert_eq!(limits.windows().len(), 1);
    }

    #[test]
    fn credits_show_in_a_credits_block() {
        let state = chatgpt_with_limits(Limits::new(
            Billing::Subscription(Subscription::new(
                Vec::new(),
                Some(Credits::new(None, Some(1240.0), Some(5000.0), None)),
                None,
            )),
            None,
        ));

        let usage = AccountUsageViewModel::of(&state, &chatgpt_login(), now());

        let title = usage.as_ref().map(AccountUsageViewModel::title);
        let Some(AccountUsageViewModel::Credits(limits)) = usage else {
            panic!("the account is paid for by credits");
        };
        let credits = limits.credits().expect("the credits show");
        assert_eq!(
            credits.value,
            i18n::filled(
                Key::TplAgentsCreditsUsedOf,
                &[("used", "1 240"), ("pool", "5 000")]
            )
        );
        assert_eq!(title, Some(i18n::t(Key::AgentsFieldCredits)));
    }

    #[test]
    fn an_organization_shows_the_money_of_its_bill_this_month() {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            saved_with_given_key(),
        );
        let _ = reduce(&mut state, bill_loaded(Ok(bill_of(40, 2))));

        let usage = AccountUsageViewModel::of(&state, &organization(), now());

        assert_eq!(
            usage,
            Some(AccountUsageViewModel::Money(MoneyViewModel {
                updated: Some(updated_text(now(), now())),
                rows: Vec::new(),
                spent: None,
                spent_at_api_prices: None,
                organization_bill: Some(OrganizationBillViewModel::Read(
                    String::from("$42.00")
                )),
                failure: None,
                spent_freshness: RowFreshness::Current,
            }))
        );
    }

    /// The money of a key that its part counted from the agent's sessions
    /// at API prices, $42.10 this month: $30 of input, $10 written to the
    /// cache and $2.10 read from it.
    fn spent_at_api_prices() -> Balance {
        let micro = otty_agents::Dollars::from_micro_dollars;
        let by_kind = otty_agents::MoneyByKind::new(
            micro(30_000_000),
            micro(10_000_000),
            micro(2_100_000),
            micro(0),
        );

        Balance::new(None, None)
            .with_spent_this_month(Amount::new(42.1, "USD"))
            .with_spent_by_kind(Some(by_kind))
    }

    /// Issue 22 of spec 2026-11-23: a key whose provider tells no spend
    /// shows what its sessions on this computer spent this month at API
    /// prices, marked so, with its kinds for the tooltip and where it was
    /// counted.
    #[test]
    fn a_key_shows_its_spend_at_api_prices_from_its_sessions() {
        let key = crate::testing::found_key("anthropic");
        let usage = otty_agents::AccountUsage::Balance(spent_at_api_prices());
        let mut state = crate::testing::with_key_read(&key, Ok(usage));
        set_prices(&mut state, price_table());

        let usage = AccountUsageViewModel::of(&state, &key, now());

        let Some(AccountUsageViewModel::Money(money)) = usage else {
            panic!("the money of the key: {usage:?}");
        };
        assert_eq!(money.spent, None, "no exact money");
        assert_eq!(money.organization_bill, None, "a key has no bill");
        let spent = money.spent_at_api_prices.expect("the spend at API prices");
        assert_eq!(spent.amount, "~$42.10");
        assert_eq!(
            spent.kinds,
            [
                kind_line(Key::AgentsKindInput, "~$30.00"),
                kind_line(Key::AgentsKindCacheWritten, "~$10.00"),
                kind_line(Key::AgentsKindCached, "~$2.10"),
            ]
        );
        assert_eq!(spent.mark.label, i18n::t(Key::AgentsApiPricesMark));
        let agent = state.agent_name(&crate::testing::claude_id()).to_string();
        assert_eq!(
            spent.source,
            Some(i18n::filled(
                Key::TplAgentsSpentFromSessions,
                &[("agent", &agent)]
            ))
        );
        assert_eq!(money.updated, Some(updated_text(now(), at(10))));
    }

    /// Issue 22: an organization whose bill is read with an admin key
    /// shows its bill, not the spend of its sessions.
    #[test]
    fn the_bill_comes_before_the_spend_at_api_prices() {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            saved_with_given_key(),
        );
        let usage = otty_agents::AccountUsage::Balance(spent_at_api_prices());
        let _ = reduce(
            &mut state,
            usage_loaded(&organization(), Ok(usage), at(10)),
        );
        let _ = reduce(&mut state, bill_loaded(Ok(bill_of(40, 2))));
        set_prices(&mut state, price_table());

        let usage = AccountUsageViewModel::of(&state, &organization(), now());

        let Some(AccountUsageViewModel::Money(money)) = usage else {
            panic!("the money of the organization: {usage:?}");
        };
        assert_eq!(money.spent, None);
        assert_eq!(
            money.organization_bill,
            Some(OrganizationBillViewModel::Read(String::from("$42.00")))
        );
        assert_eq!(money.spent_at_api_prices, None);
    }

    /// Issue 24 of spec 2026-11-23: an organization with no admin key
    /// shows what its sessions spent and the row of its bill, which waits
    /// for an admin key.
    #[test]
    fn an_organization_with_no_admin_key_shows_its_spend_and_waits_for_its_bill()
     {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            AgentsSetup::default(),
        );
        let usage = otty_agents::AccountUsage::Balance(spent_at_api_prices());
        let _ = reduce(
            &mut state,
            usage_loaded(&organization(), Ok(usage), at(10)),
        );
        set_prices(&mut state, price_table());

        let usage = AccountUsageViewModel::of(&state, &organization(), now());

        let Some(AccountUsageViewModel::Money(money)) = usage else {
            panic!("the money of the organization: {usage:?}");
        };
        assert!(money.spent_at_api_prices.is_some(), "{money:?}");
        assert_eq!(
            money.organization_bill,
            Some(OrganizationBillViewModel::WaitsForAdminKey)
        );
    }

    /// Spec 2026-11-23, Decision 1: with no bill, the tokens of the
    /// profiles the organization was found in do not make its money: it
    /// has no usage, and no estimate.
    #[test]
    fn with_no_bill_the_tokens_of_its_profiles_make_no_money() {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            AgentsSetup::default(),
        );
        set_prices(&mut state, price_table());
        let _ = reduce(
            &mut state,
            spend_loaded(
                &claude(),
                SpendCount::Counted(anthropic_spend()),
                at(10),
            ),
        );

        let usage = AccountUsageViewModel::of(&state, &organization(), now());

        assert_eq!(usage, None);
    }

    /// Issue 19 of spec 2026-11-19-agent-plugins: a bill that could not be
    /// read with the admin key says why, with no sum.
    #[test]
    fn a_bill_that_failed_says_why() {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            saved_with_given_key(),
        );
        let _ = reduce(
            &mut state,
            bill_loaded(Err(crate::testing::refused_key_need())),
        );

        let usage = AccountUsageViewModel::of(&state, &organization(), now());

        let Some(AccountUsageViewModel::Money(money)) = usage else {
            panic!("the failure: {usage:?}");
        };
        assert_eq!(money.spent, None);
        assert_eq!(
            money.failure,
            Some(i18n::with_error(
                Key::TplAgentsBillReadFailed,
                "The key was refused"
            ))
        );
    }

    #[test]
    fn an_account_with_nothing_read_has_no_usage() {
        let state = with_accounts(
            &[(codex(), connected(), vec![chatgpt_login()])],
            AgentsSetup::default(),
        );
        let organization_state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            AgentsSetup::default(),
        );

        assert_eq!(
            AccountUsageViewModel::of(&state, &chatgpt_login(), now()),
            None
        );
        assert_eq!(
            AccountUsageViewModel::of(
                &organization_state,
                &organization(),
                now()
            ),
            None
        );
    }

    fn balance(
        left: Option<otty_agents::Amount>,
        key_limit: Option<otty_agents::KeyLimit>,
    ) -> otty_agents::AccountUsage {
        otty_agents::AccountUsage::Balance(Balance::new(left, key_limit))
    }

    fn row(key: Key, used: &str, percent: Option<u8>) -> UsageRowViewModel {
        UsageRowViewModel {
            name: i18n::t(key).to_string(),
            used: String::from(used),
            percent,
            resets: None,
            freshness: RowFreshness::Current,
        }
    }

    /// The owner's check: a Tealcloud key shows Left.
    #[test]
    fn a_key_shows_the_money_left_in_its_currency() {
        let tealcloud = crate::testing::found_key("tealcloud");
        let state = crate::testing::with_key_read(
            &tealcloud,
            Ok(balance(Amount::new(110.0, "CNY"), None)),
        );

        let usage = AccountUsageViewModel::of(&state, &tealcloud, now());

        assert_eq!(
            usage,
            Some(AccountUsageViewModel::Money(MoneyViewModel {
                updated: Some(updated_text(now(), at(10))),
                rows: vec![row(Key::AgentsLeft, "¥110.00", None)],
                spent: None,
                spent_at_api_prices: None,
                organization_bill: None,
                failure: None,
                spent_freshness: RowFreshness::Current,
            }))
        );
    }

    #[test]
    fn an_hopway_key_shows_its_limit_with_a_bar() {
        let hopway = crate::testing::found_key("hopway");
        let limited = otty_agents::KeyLimit::new(
            Amount::new(12.3, "USD").expect("a number"),
            Amount::new(50.0, "USD"),
        );
        let state = crate::testing::with_key_read(
            &hopway,
            Ok(balance(None, Some(limited))),
        );

        let usage = AccountUsageViewModel::of(&state, &hopway, now());

        let Some(AccountUsageViewModel::Money(money)) = usage else {
            panic!("the money of the key: {usage:?}");
        };
        let used = i18n::filled(
            Key::TplAgentsKeyLimitUsed,
            &[("used", "$12.30"), ("limit", "$50.00")],
        );
        assert_eq!(money.rows, [row(Key::AgentsKeyLimit, &used, Some(25))]);
    }

    #[test]
    fn a_failed_read_with_nothing_before_says_why() {
        let hopway = crate::testing::found_key("hopway");
        let state = crate::testing::with_key_read(
            &hopway,
            Err(crate::testing::refused_key_need()),
        );

        let usage = AccountUsageViewModel::of(&state, &hopway, now());

        let Some(AccountUsageViewModel::Money(money)) = usage else {
            panic!("the failure: {usage:?}");
        };
        assert!(money.rows.is_empty());

        assert!(
            money
                .failure
                .as_deref()
                .is_some_and(|failure| failure.contains("Hopway")),
            "{money:?}"
        );
    }

    /// Issue 15 of spec 2026-11-19-agent-plugins: a key whose provider
    /// tells the money spent this month and the credits of the account
    /// shows both, as the provider counted them.
    #[test]
    fn a_key_shows_the_money_spent_this_month_and_its_credits() {
        let tealcloud = crate::testing::found_key("tealcloud");
        let usage = otty_agents::AccountUsage::Balance(
            Balance::new(Amount::new(110.0, "USD"), None)
                .with_spent_this_month(Amount::new(4.2, "USD"))
                .with_credits(Some(Credits::new(
                    Some(3760.0),
                    None,
                    None,
                    None,
                ))),
        );
        let state = crate::testing::with_key_read(&tealcloud, Ok(usage));

        let usage = AccountUsageViewModel::of(&state, &tealcloud, now());

        let Some(AccountUsageViewModel::Money(money)) = usage else {
            panic!("the money of the key: {usage:?}");
        };
        let credits = crate::model::limits::credits_left(&Credits::new(
            Some(3760.0),
            None,
            None,
            None,
        ))
        .expect("credits left");
        assert_eq!(
            money.rows,
            [
                row(Key::AgentsLeft, "$110.00", None),
                row(Key::AgentsFieldCredits, &credits, None),
            ]
        );
        assert_eq!(money.spent, exact("$4.20"));
        assert_eq!(money.updated, Some(updated_text(now(), at(10))));
    }

    /// Only numbers a read gave count as numbers: why a read failed,
    /// with none before it, does not.
    #[test]
    fn only_numbers_read_count_as_numbers() {
        let tealcloud = crate::testing::found_key("tealcloud");
        let hopway = crate::testing::found_key("hopway");
        let subscription = chatgpt_with_limits(five_hour_limits(42.0));
        let key = crate::testing::with_key_read(
            &tealcloud,
            Ok(balance(Amount::new(110.0, "CNY"), None)),
        );
        let failed = crate::testing::with_key_read(
            &hopway,
            Err(crate::testing::refused_key_need()),
        );
        let limits_failed = crate::testing::with_key_read(
            &chatgpt_login(),
            Err(crate::testing::login_expired()),
        );

        let has_numbers = |state: &AgentsState, account: &Account| {
            AccountUsageViewModel::of(state, account, now())
                .map(|usage| usage.has_numbers())
        };

        assert_eq!(has_numbers(&subscription, &chatgpt_login()), Some(true));
        assert_eq!(has_numbers(&key, &tealcloud), Some(true));
        assert_eq!(has_numbers(&failed, &hopway), Some(false));
        assert_eq!(has_numbers(&limits_failed, &chatgpt_login()), Some(false));
    }
}
