//! Money as the pages show it. The Money block of an account page holds
//! what its provider told, which is exact. The money of the tokens of a
//! profile is of a [`MoneyKind`]: at API prices, the tokens priced at the
//! LiteLLM list prices, on a subscription too, or exact, the cost the
//! agent wrote (spec 2026-11-23-accounts-apart-from-profiles, Decision 3).
//! The mark "at API prices" and its tooltip come out of it.
//! [`money_cell_text`] is the one rule of a sum: "…" before the prices
//! are read, "—" with no price, else the dollars; [`is_priced_estimate`]
//! tells whether a sum gets the mark or a "~", and [`money_line_text`]
//! writes a sum with its mark in one line. Only the sums that are
//! estimates by their nature, such as the spend at API prices of an
//! account, write their "~" by hand.

use jiff::tz::TimeZone;
use otty_agents::{FetchedPrices, MoneyByKind, MoneyTotal, TokenCount};
use otty_app_i18n::{self as i18n, Key};

use super::breakdown::{Breakdown, BreakdownLine};
use super::limits::{RowFreshness, UsageRowViewModel};
use super::time_text::date_time_text;
use super::{NOT_READ_YET, UNKNOWN};

/// The Money block of an account page (spec 2026-11-19, Decision 5): when
/// the money was read, then its rows like the usage windows of a
/// subscription, and the money spent this month, as the provider told
/// them. There is no budget: OTTY only shows. The last good money stays,
/// greyed, when a later read fails.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MoneyViewModel {
    /// When the money was read, such as "Updated 2 min ago".
    pub(crate) updated: Option<String>,
    /// What the key of the account told: Left, Key limit, Credits.
    pub(crate) rows: Vec<UsageRowViewModel>,
    /// The money spent this month, such as "$42.00": the bill or the
    /// provider's count; `None` when the provider told none.
    pub(crate) spent: Option<String>,
    /// What the agent's sessions on this computer spent this month at API
    /// prices, as the provider part counted it, for an account with no
    /// bill and no count of its provider (issue 22 of spec
    /// 2026-11-23-accounts-apart-from-profiles).
    pub(crate) spent_at_api_prices: Option<SpentAtApiPricesViewModel>,
    /// The row "Organization bill" of an organization (issue 24 of spec
    /// 2026-11-23-accounts-apart-from-profiles); `None` for an account that
    /// is not one, or whose bill could not be read, which `failure` tells.
    pub(crate) organization_bill: Option<OrganizationBillViewModel>,
    /// Whether the money spent this month that shows, the provider's
    /// count, the spend at API prices or the bill, is current, stale or
    /// could not be retrieved.
    pub(crate) spent_freshness: RowFreshness,
    /// Why the latest read failed, or why the bill could not be read.
    pub(crate) failure: Option<String>,
}

/// The bill of an organization this month, as its row shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OrganizationBillViewModel {
    /// The bill read with the admin key, such as "$42.00".
    Read(String),
    /// No bill yet: "—", it shows once OTTY has an admin key.
    WaitsForAdminKey,
}

/// "Your spend this month" of an account: what the agent's own sessions
/// on this computer spent through it this month, priced at API prices by
/// its provider part, with the mark, its kinds on hover and where it was
/// counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpentAtApiPricesViewModel {
    /// The sum, an estimate: "~$42.10".
    pub(crate) amount: String,
    /// What the sum is made of, kind by kind, for its tooltip.
    pub(crate) kinds: Vec<BreakdownLine>,
    /// The mark "at API prices" with its tooltip.
    pub(crate) mark: ApiPricesMarkViewModel,
    /// Where it was counted, "From your Claude Code sessions on this
    /// computer"; `None` when the account names no profile of an agent.
    pub(crate) source: Option<String>,
}

impl SpentAtApiPricesViewModel {
    /// `amount` spent at API prices, made of `by_kind`, counted from the
    /// sessions of the agent named `agent`, priced at `prices`, fetched
    /// at a time told in the user's `time_zone`.
    pub(crate) fn of(
        amount: &str,
        by_kind: &MoneyByKind,
        agent: Option<&str>,
        prices: &FetchedPrices,
        time_zone: Option<&TimeZone>,
    ) -> Self {
        let money = MoneyTotal::at_api_prices(*by_kind, 1);
        let kinds =
            Breakdown::of(&TokenCount::default(), &money, Some(prices)).money;
        let source = agent.map(|agent| {
            i18n::filled(Key::TplAgentsSpentFromSessions, &[("agent", agent)])
        });

        Self {
            amount: i18n::estimate(amount),
            kinds,
            mark: ApiPricesMarkViewModel::of(prices, time_zone),
            source,
        }
    }
}

/// What a shown sum of money of tokens is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MoneyKind {
    /// The cost the agent wrote, such as OpenCode does for each answer:
    /// exact, with no mark.
    Exact,
    /// Tokens priced at the LiteLLM list prices, with the mark "at API
    /// prices" and its tooltip.
    AtApiPrices(ApiPricesMarkViewModel),
}

impl MoneyKind {
    /// The mark of money at API prices; `None` for exact money.
    pub(crate) fn mark(&self) -> Option<&ApiPricesMarkViewModel> {
        match self {
            Self::AtApiPrices(mark) => Some(mark),
            _ => None,
        }
    }

    /// The kind of money counted at `prices`: at API prices when
    /// `is_at_api_prices` (some tokens were priced at the list prices),
    /// else exact. The tooltip tells when the prices were fetched, in the
    /// user's `time_zone`.
    pub(crate) fn at_prices(
        is_at_api_prices: bool,
        prices: &FetchedPrices,
        time_zone: Option<&TimeZone>,
    ) -> Self {
        if !is_at_api_prices {
            return Self::Exact;
        }

        Self::AtApiPrices(ApiPricesMarkViewModel::of(prices, time_zone))
    }
}

/// The short mark next to money at API prices (spec
/// 2026-11-23-accounts-apart-from-profiles, Decision 3): "at API prices",
/// with a tooltip that says the tokens are priced at the API list prices
/// fetched at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApiPricesMarkViewModel {
    /// The mark: "at API prices".
    pub(crate) label: &'static str,
    /// Its tooltip: the tokens priced at the API list prices fetched at a
    /// time.
    pub(crate) tip: String,
}

impl ApiPricesMarkViewModel {
    /// The mark of money at `prices`, its tooltip with when the prices
    /// were fetched, in the user's `time_zone`.
    fn of(prices: &FetchedPrices, time_zone: Option<&TimeZone>) -> Self {
        let time = date_time_text(prices.fetched_at(), time_zone);

        Self {
            label: i18n::t(Key::AgentsApiPricesMark),
            tip: i18n::filled(
                Key::TplAgentsMoneyAtApiPrices,
                &[("time", &time)],
            ),
        }
    }

    /// `amount` followed by the mark: "$42.10, at API prices".
    fn after(&self, amount: &str) -> String {
        i18n::filled(
            Key::TplAgentsAmountAtApiPrices,
            &[("amount", amount), ("mark", self.label)],
        )
    }
}

/// `money` as a cell of a Money column writes it: "$3.40", "—" when none
/// of it has a price, such as a model the price list does not name, and
/// "…" while the `prices` are not read. Every other text of money builds
/// on it.
pub(crate) fn money_cell_text(
    money: &MoneyTotal,
    prices: Option<&FetchedPrices>,
) -> String {
    if prices.is_none() {
        return String::from(NOT_READ_YET);
    }
    if !money.has_price() {
        return String::from(UNKNOWN);
    }

    i18n::dollars(money.cost().cents())
}

/// Whether `money` is a sum with a price that is an estimate: some of its
/// requests were priced at API prices. Only such a sum carries the mark
/// "at API prices" or a "~"; money with no price at all is "—", with no
/// mark.
pub(crate) fn is_priced_estimate(money: &MoneyTotal) -> bool {
    money.has_price() && money.is_estimate()
}

/// The money of `total` in one line, where there is room for the mark
/// but no place for it under the sum, such as the Cost of a project:
/// [`money_cell_text`], followed by the mark "at API prices" when some of
/// its requests were priced at the list prices `prices`, fetched at a time
/// the mark tells in the user's `time_zone`: "$42.10, at API prices".
pub(crate) fn money_line_text(
    total: &MoneyTotal,
    prices: Option<&FetchedPrices>,
    time_zone: Option<&TimeZone>,
) -> String {
    let amount = money_cell_text(total, prices);
    let Some(prices) = prices else {
        return amount;
    };

    match MoneyKind::at_prices(is_priced_estimate(total), prices, time_zone) {
        MoneyKind::AtApiPrices(mark) => mark.after(&amount),
        _ => amount,
    }
}

#[cfg(test)]
mod tests {
    use otty_agents::{Dollars, ModelTokens, TokenCount};

    use super::*;
    use crate::testing::{at, fetched_prices, input_money};

    /// The tooltip of the mark for prices fetched at `at(10)`.
    fn tip() -> String {
        let time = date_time_text(at(10), None);
        i18n::filled(Key::TplAgentsMoneyAtApiPrices, &[("time", &time)])
    }

    fn with_mark(amount: &str) -> String {
        i18n::filled(
            Key::TplAgentsAmountAtApiPrices,
            &[
                ("amount", amount),
                ("mark", i18n::t(Key::AgentsApiPricesMark)),
            ],
        )
    }

    /// One million input tokens of gpt-5 that cost `money` as their agent
    /// part priced them.
    fn gpt_5(money: MoneyTotal) -> ModelTokens {
        ModelTokens::new(Some("gpt-5"), TokenCount::new(1_000_000, 0, 0), 1)
            .with_money(money)
    }

    /// Spec 2026-11-23, Decision 3: tokens the agent part priced at API
    /// prices carry the mark "at API prices", under the sum or after it in one line,
    /// and its tooltip tells when the prices were fetched.
    #[test]
    fn money_at_api_prices_shows_its_mark() {
        let prices = fetched_prices(at(10));
        let listed = MoneyTotal::at_api_prices(input_money(1_250_000), 1);
        let total = MoneyTotal::of_models(&[gpt_5(listed)]);

        let kind = MoneyKind::at_prices(total.is_estimate(), &prices, None);
        let line = money_line_text(&total, Some(&prices), None);

        let mark = kind.mark().expect("the money has its mark");
        assert_eq!(mark.label, i18n::t(Key::AgentsApiPricesMark));
        assert_eq!(mark.tip, tip());
        assert_eq!(line, with_mark("$1.25"), "no \"~\" in the sum");
    }

    /// Issue 01 of spec 2026-11-23 keeps it: the cost the agent wrote is
    /// exact, with no mark.
    #[test]
    fn the_cost_the_agent_wrote_is_exact() {
        let prices = fetched_prices(at(10));
        let written = MoneyTotal::written(Dollars::from_micro_dollars(500_000));
        let total = MoneyTotal::of_models(&[gpt_5(written)]);

        let kind = MoneyKind::at_prices(total.is_estimate(), &prices, None);

        assert_eq!(kind, MoneyKind::Exact);
        assert_eq!(money_line_text(&total, Some(&prices), None), "$0.50");
    }

    #[test]
    fn money_is_at_api_prices_only_when_told_so() {
        let prices = fetched_prices(at(10));

        assert_eq!(
            MoneyKind::at_prices(false, &prices, None),
            MoneyKind::Exact
        );
        assert!(MoneyKind::at_prices(true, &prices, None).mark().is_some());
    }

    /// A model the price list does not name has no money: the line is
    /// "—", not "$0.00, at API prices".
    #[test]
    fn a_line_of_money_with_no_price_is_a_dash_with_no_mark() {
        let prices = fetched_prices(at(10));
        let total = MoneyTotal::of_models(&[gpt_5(MoneyTotal::unpriced(1))]);

        let line = money_line_text(&total, Some(&prices), None);

        assert_eq!(line, "—");
    }

    #[test]
    fn a_line_before_the_prices_are_read_is_dots() {
        let listed = MoneyTotal::at_api_prices(input_money(1_250_000), 1);
        let total = MoneyTotal::of_models(&[gpt_5(listed)]);

        assert_eq!(money_line_text(&total, None, None), "…");
    }
}
