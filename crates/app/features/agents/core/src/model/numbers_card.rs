//! The state of a card with numbers, the same on the account page and on
//! the profile page (owner, 2026-12-02): a spinner while the numbers are
//! read and there is nothing to show yet, the numbers once a read gave
//! them, or why the read failed, and "Numbers not found" once a read on
//! screen ended with none. The card never disappears while its page shows.

use std::time::SystemTime;

use otty_agents::{Account, AccountKind};
use otty_app_i18n::{self as i18n, Key};

use super::account_usage::AccountUsageViewModel;
use crate::accounts::account_reads::AccountRead;
use crate::accounts::spent_this_month::SpentThisMonth;
use crate::state::AgentsState;

/// A card with numbers in its state; `T` is what draws the numbers, such
/// as the Limits or Money block of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NumbersCard<T> {
    /// The numbers are being read and there is nothing to show yet: the
    /// card shows a spinner.
    Loading {
        /// The title of the card, such as "Limits".
        title: &'static str,
    },
    /// The numbers, or why the read failed when it gave none.
    Numbers(T),
    /// A read that could start the agent's program ended with no numbers.
    NotFound {
        /// The title of the card, such as "Money".
        title: &'static str,
    },
}

/// The numbers card of `account` at `now`: its usage once anything is
/// known; a spinner before its first read, while a read is on its way,
/// while it waits for the agent's program or for the list prices; else
/// "Numbers not found", as when no plugin reads it.
pub(crate) fn account_card(
    state: &AgentsState,
    account: &Account,
    now: SystemTime,
) -> NumbersCard<AccountUsageViewModel> {
    if let Some(usage) = AccountUsageViewModel::of(state, account, now) {
        return NumbersCard::Numbers(usage);
    }

    let title = account_title(account.kind());
    match are_numbers_on_their_way(state, account) {
        true => NumbersCard::Loading { title },
        false => NumbersCard::NotFound { title },
    }
}

/// The title of the numbers card of an account of `kind` while it has no
/// numbers: "Limits" for a subscription, else "Money".
fn account_title(kind: AccountKind) -> &'static str {
    match kind {
        AccountKind::Subscription => i18n::t(Key::AgentsNumberLimits),
        _ => i18n::t(Key::AgentsNumberMoney),
    }
}

/// Whether the numbers of `account` may still come: a plugin reads it,
/// and it was never read, a read is on its way, or the last read waits
/// for the agent's program or for the list prices.
fn are_numbers_on_their_way(state: &AgentsState, account: &Account) -> bool {
    if state.registry().reader_of(account).is_none() {
        return false;
    }
    let Some(read) = state.accounts().reads().of(account) else {
        return true;
    };

    read.is_reading()
        || read.bill().reads().is_reading()
        || read.waits_for_programs()
        || waits_for_prices(state, read)
}

/// Whether what `read` spent this month is counted at API prices that
/// no read of the list prices answered yet.
fn waits_for_prices(state: &AgentsState, read: &AccountRead) -> bool {
    let at_api_prices = matches!(
        SpentThisMonth::of(read),
        Some(SpentThisMonth::AtApiPrices { .. })
    );

    at_api_prices && state.prices().latest().is_none()
}

#[cfg(test)]
mod tests {
    use otty_agents::{AccountUsage, Amount, Balance};

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::testing::{
        at, chatgpt_login, chatgpt_with_limits, claude, codex, connected,
        five_hour_limits, found_key, input_money, no_limits_usage, now,
        price_table, profiles_with_accounts_loaded, reduce, refused_key_need,
        registry_without_tealcloud, set_prices, usage_loaded, with_accounts,
        with_accounts_in, with_accounts_in_background, with_key_read,
    };

    fn loading(title: Key) -> NumbersCard<AccountUsageViewModel> {
        NumbersCard::Loading {
            title: i18n::t(title),
        }
    }

    fn not_found(title: Key) -> NumbersCard<AccountUsageViewModel> {
        NumbersCard::NotFound {
            title: i18n::t(title),
        }
    }

    /// Codex logged in to the ChatGPT subscription and Claude Code with a
    /// Tealcloud key, both being read on screen.
    fn login_and_key() -> AgentsState {
        with_accounts(
            &[
                (codex(), connected(), vec![chatgpt_login()]),
                (claude(), connected(), vec![found_key("tealcloud")]),
            ],
            AgentsSetup::default(),
        )
    }

    fn is_reading(state: &AgentsState, account: &Account) -> bool {
        state
            .accounts()
            .reads()
            .of(account)
            .is_some_and(AccountRead::is_reading)
    }

    #[test]
    fn an_account_being_read_with_nothing_to_show_loads() {
        let state = login_and_key();

        let login = account_card(&state, &chatgpt_login(), now());
        let key = account_card(&state, &found_key("tealcloud"), now());

        assert!(is_reading(&state, &chatgpt_login()));
        assert_eq!(login, loading(Key::AgentsNumberLimits));
        assert_eq!(key, loading(Key::AgentsNumberMoney));
    }

    /// While Agents mode is away a read may not start the agent's program:
    /// one deferred for it waits, so the card loads until the read on
    /// screen (review of PR #140, point 2).
    #[test]
    fn a_deferred_read_away_loads_until_the_read_on_screen() {
        let mut state = with_accounts_in_background(&[(
            codex(),
            connected(),
            vec![chatgpt_login()],
        )]);
        let _ = reduce(
            &mut state,
            usage_loaded(
                &chatgpt_login(),
                Err(otty_agents::SourceError::NotAvailable(
                    otty_agents::Unavailable::ProgramsNotStartedAway,
                )),
                at(10),
            ),
        );

        let card = account_card(&state, &chatgpt_login(), now());

        let read = state.accounts().reads().of(&chatgpt_login());
        assert!(read.is_some_and(|read| !read.may_start_programs()));
        assert_eq!(card, loading(Key::AgentsNumberLimits));
    }

    /// A read on screen that ended with nothing: the plugin can not read
    /// the limits, or the key told no money.
    #[test]
    fn an_empty_read_on_screen_finds_no_numbers() {
        let mut state = login_and_key();
        let no_balance = AccountUsage::Balance(Balance::new(None, None));
        let _ = reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Ok(no_limits_usage()), at(10)),
        );
        let _ = reduce(
            &mut state,
            usage_loaded(&found_key("tealcloud"), Ok(no_balance), at(10)),
        );

        let login = account_card(&state, &chatgpt_login(), now());
        let key = account_card(&state, &found_key("tealcloud"), now());

        assert_eq!(login, not_found(Key::AgentsNumberLimits));
        assert_eq!(key, not_found(Key::AgentsNumberMoney));
    }

    #[test]
    fn an_account_no_plugin_reads_finds_no_numbers() {
        let key = found_key("tealcloud");
        let state = with_accounts_in(
            registry_without_tealcloud(),
            &[(claude(), connected(), vec![key.clone()])],
            AgentsSetup::default(),
        );

        let card = account_card(&state, &key, now());

        assert_eq!(card, not_found(Key::AgentsNumberMoney));
    }

    /// The spend of a key at API prices waits for the list prices: until
    /// a read of them answers, the card loads.
    #[test]
    fn a_key_whose_spend_waits_for_the_prices_loads() {
        let key = found_key("anthropic");
        let spent = Balance::new(None, None)
            .with_spent_this_month(Amount::new(6.0, "USD"))
            .with_spent_by_kind(Some(input_money(6_000_000)));
        let mut state = with_key_read(&key, Ok(AccountUsage::Balance(spent)));

        let waiting = account_card(&state, &key, now());
        set_prices(&mut state, price_table());
        let priced = account_card(&state, &key, now());

        assert_eq!(waiting, loading(Key::AgentsNumberMoney));
        assert!(
            matches!(
                priced,
                NumbersCard::Numbers(AccountUsageViewModel::Money(_))
            ),
            "{priced:?}"
        );
    }

    /// Refresh with numbers on screen: the old numbers stay, with no
    /// spinner, while the read is on its way.
    #[test]
    fn a_read_again_keeps_the_numbers_shown() {
        let mut state = chatgpt_with_limits(five_hour_limits(42.0));
        let _ = reduce(&mut state, AgentsIntent::Refresh);
        let _ = reduce(
            &mut state,
            profiles_with_accounts_loaded(
                &[(codex(), connected(), vec![chatgpt_login()])],
                AgentsSetup::default(),
            ),
        );

        let card = account_card(&state, &chatgpt_login(), now());

        assert!(is_reading(&state, &chatgpt_login()));
        assert!(
            matches!(
                card,
                NumbersCard::Numbers(AccountUsageViewModel::Limits(_))
            ),
            "{card:?}"
        );
    }

    /// A failed read with no numbers says why, as before, not that no
    /// numbers were found.
    #[test]
    fn a_failed_read_with_no_numbers_says_why() {
        let hopway = found_key("hopway");
        let state = with_key_read(&hopway, Err(refused_key_need()));

        let card = account_card(&state, &hopway, now());

        let NumbersCard::Numbers(AccountUsageViewModel::Money(money)) = card
        else {
            panic!("the failure shows: {card:?}");
        };
        assert!(money.failure.is_some());
    }
}
