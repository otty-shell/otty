//! Made-up spend, bills and list prices.

use std::path::PathBuf;
use std::time::SystemTime;

use jiff::ToSpan;
use otty_agents::{
    Answer, Bill, DayCost, DaySpend, Dollars, FetchedPrices, HourSpend,
    ModelPrice, ModelTokens, MoneyByKind, MoneyTotal, PriceTable, Profile,
    ProjectModelTokens, ProviderRef, SourceError, SourceFailure, SourceId,
    Spend, TokenCount, TokenPrices,
};

use super::accounts::{
    given_key, organization, profiles_with_accounts_loaded,
    saved_with_given_key,
};
use super::profiles::{claude, connected};
use super::{agents, at, env, now};
use crate::event::{AgentsIntent, AgentsOutcome};
use crate::model::MoneyKind;
use crate::reducer::reduce;
use crate::state::AgentsState;
use crate::types::{LoadedBill, LoadedPrices, LoadedSpend, SpendCount};

/// Tokens spent: `today` input tokens today, 2026-11-16, and `earlier`
/// input tokens five days before.
pub(crate) fn spend_of(today: u64, earlier: u64) -> Spend {
    let day = |day: i8, input: u64| {
        let tokens = TokenCount::new(input, 0, 0);
        DaySpend::new(
            jiff::civil::date(2026, 11, day),
            vec![ModelTokens::new(Some("gpt-5"), tokens, 1)],
        )
    };

    Spend::new(vec![day(11, earlier), day(16, today)], Vec::new())
}

/// 2026-11-01 to 2026-11-16: `day` tokens of opus in otty on each day,
/// and 100 of sonnet in docs today, each made by `part` from its folder,
/// model and input tokens; today by the hour, 16 of opus in otty at 09:00
/// and `at_one_pm` at 13:00.
pub(crate) fn sixteen_days_spend(
    part: impl Fn(&str, &str, u64) -> ProjectModelTokens,
    at_one_pm: ProjectModelTokens,
) -> Spend {
    let days = (1..=16)
        .map(|day| {
            let mut parts = vec![part("/home/user/otty", "opus", day)];
            if day == 16 {
                parts.push(part("/home/user/docs", "sonnet", 100));
            }
            DaySpend::new(jiff::civil::date(2026, 11, day as i8), Vec::new())
                .with_parts(parts)
        })
        .collect();
    let mut at_one_pm = Some(at_one_pm);
    let hours = (0..24)
        .map(|hour| {
            let parts = match hour {
                9 => vec![part("/home/user/otty", "opus", 16)],
                13 => at_one_pm.take().into_iter().collect(),
                _ => Vec::new(),
            };
            HourSpend::new(hour, parts)
        })
        .collect();

    Spend::new(days, Vec::new()).with_hours(hours)
}

/// The tokens of a month as a count of the session files gives them:
/// 100 000 input tokens of gpt-5 through OpenAI in `/work/otty` on each
/// of the 30 days from 2026-10-18 to today, 2026-11-16, and today's at
/// 09:00 in the hours of today. The Codex part priced the tokens of each
/// day at the made-up list prices of [`price_table`]: $0.125.
pub(crate) fn month_spend() -> Spend {
    let tokens =
        ModelTokens::new(Some("gpt-5"), TokenCount::new(100_000, 0, 0), 1)
            .with_provider(Some(ProviderRef::of_id("openai")))
            .with_money(at_list_prices(100_000));
    let parts = || {
        vec![ProjectModelTokens::new(
            Some(PathBuf::from("/work/otty")),
            tokens.clone(),
        )]
    };

    let days = jiff::civil::date(2026, 10, 18)
        .series(1.day())
        .take(30)
        .map(|date| {
            DaySpend::new(date, vec![tokens.clone()]).with_parts(parts())
        })
        .collect();
    let hours = (0..24)
        .map(|hour| match hour {
            9 => HourSpend::new(hour, parts()),
            _ => HourSpend::new(hour, Vec::new()),
        })
        .collect();

    Spend::new(days, Vec::new()).with_hours(hours)
}

/// The answer of a count of the tokens of `profile` that ended at
/// `counted_at`.
pub(crate) fn spend_loaded(
    profile: &Profile,
    spend: SpendCount,
    counted_at: SystemTime,
) -> AgentsIntent {
    AgentsIntent::SpendLoaded(LoadedSpend {
        profile: profile.clone(),
        spend,
        counted_at,
    })
}

/// The default Claude Code profile with the [`organization`] found in its
/// folder, with its [`given_key`] saved, as a profiles read found it.
pub(crate) fn billed_claude_loaded() -> AgentsIntent {
    profiles_with_accounts_loaded(
        &[(claude(), connected(), vec![organization()])],
        saved_with_given_key(),
    )
}

/// Agents mode entered, with [`billed_claude_loaded`] read.
pub(crate) fn with_billed_claude() -> AgentsState {
    let mut state =
        AgentsState::new(agents(), crate::testing::registry(), env());
    let _ = reduce(&mut state, AgentsIntent::Enter);
    let _ = reduce(&mut state, billed_claude_loaded());

    state
}

/// The read of the bill of the [`organization`] with its [`given_key`].
pub(crate) fn load_bill() -> AgentsOutcome {
    AgentsOutcome::LoadBill {
        organization: organization(),
        given: vec![given_key()],
    }
}

/// The organization of a read of a bill, `None` for any other outcome.
pub(crate) fn bill_read_of(
    outcome: &AgentsOutcome,
) -> Option<otty_agents::AccountKey> {
    match outcome {
        AgentsOutcome::LoadBill { organization, .. } => {
            Some(organization.key().clone())
        },
        _ => None,
    }
}

/// `amount` whole dollars.
pub(crate) fn dollars(amount: u64) -> Dollars {
    Dollars::from_micro_dollars(amount * 1_000_000)
}

/// A bill of `today` dollars today, 2026-11-16, and `earlier` dollars
/// five days before.
pub(crate) fn bill_of(today: u64, earlier: u64) -> Bill {
    Bill::new(vec![
        DayCost::new(jiff::civil::date(2026, 11, 11), dollars(earlier)),
        DayCost::new(jiff::civil::date(2026, 11, 16), dollars(today)),
    ])
}

/// The answer of a read of the bill of the [`organization`] with the
/// [`given_key`], that ended at [`now`].
pub(crate) fn bill_loaded(bill: Result<Bill, SourceError>) -> AgentsIntent {
    AgentsIntent::BillLoaded(LoadedBill {
        organization: organization(),
        given: vec![given_key()],
        bill,
        read_at: now(),
    })
}

/// Made-up list prices per million tokens: `gpt-5` costs $1.25 per
/// million input tokens and $10 per million output tokens,
/// `claude-sonnet-4-5` $3 and $15.
pub(crate) fn price_table() -> PriceTable {
    let gpt_5 = TokenPrices {
        input: Dollars::from_micro_dollars(1_250_000),
        cached: Dollars::from_micro_dollars(125_000),
        cache_written: Dollars::from_micro_dollars(1_250_000),
        output: Dollars::from_micro_dollars(10_000_000),
    };
    let sonnet = TokenPrices {
        input: Dollars::from_micro_dollars(3_000_000),
        cached: Dollars::from_micro_dollars(300_000),
        cache_written: Dollars::from_micro_dollars(3_750_000),
        output: Dollars::from_micro_dollars(15_000_000),
    };

    PriceTable::new(vec![
        ModelPrice::new("gpt-5", gpt_5),
        ModelPrice::new("claude-sonnet-4-5", sonnet),
    ])
}

/// The money of one request of `input` input tokens of gpt-5, as an
/// agent part prices it at the made-up list prices of [`price_table`]:
/// $1.25 a million, at API prices.
pub(crate) fn at_list_prices(input: u64) -> MoneyTotal {
    MoneyTotal::at_api_prices(input_money(input * 5 / 4), 1)
}

/// `micro_dollars` at API prices, all of it the money of input tokens.
pub(crate) fn input_money(micro_dollars: u64) -> MoneyByKind {
    MoneyByKind::new(
        Dollars::from_micro_dollars(micro_dollars),
        Dollars::default(),
        Dollars::default(),
        Dollars::default(),
    )
}

/// The made-up prices of [`price_table`], fetched at `fetched_at`.
pub(crate) fn fetched_prices(fetched_at: SystemTime) -> FetchedPrices {
    FetchedPrices::new(price_table(), fetched_at)
}

/// Money at API prices, with the mark of the made-up list prices fetched
/// at `at(10)`.
pub(crate) fn at_api_prices_kind() -> MoneyKind {
    MoneyKind::at_prices(true, &fetched_prices(at(10)), None)
}

/// What a walk over the price sources gave: the sources of `failures`
/// failed in order, then `prices` answered, from LiteLLM when nothing
/// failed before, else from the kept prices.
pub(crate) fn prices_answer(
    failures: &[(SourceId, SourceError)],
    prices: Option<FetchedPrices>,
) -> Result<Answer<FetchedPrices>, Vec<SourceFailure>> {
    let answering = if failures.is_empty() {
        SourceId::LiteLlmPrices
    } else {
        SourceId::KeptPrices
    };
    let failed = failures
        .iter()
        .map(|(source, error)| (*source, Err(error.clone())));
    let answered = prices.map(|prices| (answering, Ok(prices)));

    otty_agents::fixtures::walked(failed.chain(answered))
}

/// The answer of a read of the prices that ended at `read_at`.
pub(crate) fn prices_loaded(
    prices: Result<Answer<FetchedPrices>, Vec<SourceFailure>>,
    read_at: SystemTime,
) -> AgentsIntent {
    AgentsIntent::PricesLoaded(LoadedPrices { prices, read_at })
}

/// Count the money in `state` at `prices`, as if LiteLLM gave them
/// just now.
pub(crate) fn set_prices(state: &mut AgentsState, prices: PriceTable) {
    let fetched = FetchedPrices::new(prices, SystemTime::now());
    let answer = std::iter::once((SourceId::LiteLlmPrices, Ok(fetched)));

    state.apply_prices(LoadedPrices {
        prices: otty_agents::fixtures::walked(answer),
        read_at: SystemTime::now(),
    });
}
