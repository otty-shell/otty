//! The money an account paid per token spent this month (issue 22 of spec
//! 2026-11-23-accounts-apart-from-profiles): the bill of the organization
//! when it was read, else what the provider counted for the account's
//! key, else what the agent's sessions spent through it at API prices,
//! which is an estimate. The Money block of the account page and the short
//! number of the lists both take it from here.

use std::time::SystemTime;

use otty_agents::{Amount, Bill, MoneyByKind};

use crate::accounts::account_reads::AccountRead;

/// What an account spent this month, by the first source that tells it,
/// with when that source observed it and whether a later read could not
/// read it again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SpentThisMonth<'a> {
    /// The bill of the organization, read with its admin key.
    Bill {
        /// The bill read.
        bill: &'a Bill,
        /// When the bill was read.
        observed_at: SystemTime,
        /// Whether a later read of the bill failed.
        is_stale: bool,
    },
    /// What the provider counted for the account's key.
    Counted {
        /// The money the provider counted.
        amount: &'a Amount,
        /// When the money was observed.
        observed_at: SystemTime,
        /// Whether a later read could not read it again.
        is_stale: bool,
    },
    /// What the agent's sessions spent through the account at API prices,
    /// as its provider part counted them: an estimate.
    AtApiPrices {
        /// The sum at API prices.
        amount: &'a Amount,
        /// What the sum is made of, kind by kind.
        by_kind: &'a MoneyByKind,
        /// When the money was observed.
        observed_at: SystemTime,
        /// Whether a later read could not read it again.
        is_stale: bool,
    },
}

impl<'a> SpentThisMonth<'a> {
    /// When the source observed the money.
    pub(crate) fn observed_at(&self) -> SystemTime {
        match self {
            Self::Bill { observed_at, .. }
            | Self::Counted { observed_at, .. }
            | Self::AtApiPrices { observed_at, .. } => *observed_at,
        }
    }

    /// Whether a later read could not read the money again: it is shown
    /// stale.
    pub(crate) fn is_stale(&self) -> bool {
        match self {
            Self::Bill { is_stale, .. }
            | Self::Counted { is_stale, .. }
            | Self::AtApiPrices { is_stale, .. } => *is_stale,
        }
    }

    /// What `read` tells the account spent this month; `None` when no
    /// source told it.
    pub(crate) fn of(read: &'a AccountRead) -> Option<Self> {
        let bill = read.bill();
        if let Some((answer, observed_at)) =
            bill.answer().zip(bill.answered_at())
        {
            return Some(Self::Bill {
                bill: answer,
                observed_at,
                is_stale: bill.is_stale(),
            });
        }

        let spent = read.readings().spent_this_month()?.observed()?;
        let amount = spent.value().amount();
        let observed_at = spent.observed_at();
        let is_stale = spent.is_stale();

        match spent.value().by_kind() {
            Some(by_kind) => Some(Self::AtApiPrices {
                amount,
                by_kind,
                observed_at,
                is_stale,
            }),
            None => Some(Self::Counted {
                amount,
                observed_at,
                is_stale,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use otty_agents::{Account, AccountUsage, Balance, SourceError};

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::state::AgentsState;
    use crate::testing::{
        at, bill_loaded, bill_of, claude, connected, found_key, input_money,
        now, organization, reduce, saved_with_given_key, with_accounts,
        with_key_read,
    };
    use crate::types::LoadedAccountUsage;

    fn spent_of<'a>(
        state: &'a AgentsState,
        account: &Account,
    ) -> Option<SpentThisMonth<'a>> {
        SpentThisMonth::of(state.accounts().reads().of(account)?)
    }

    fn counted(dollars: f64) -> Balance {
        Balance::new(None, None)
            .with_spent_this_month(Amount::new(dollars, "USD"))
    }

    /// The organization with its bill read at `now()` and its key read at
    /// `at(10)`, telling `balance`.
    fn organization_with_bill(balance: Balance) -> AgentsState {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            saved_with_given_key(),
        );
        let _ = reduce(
            &mut state,
            AgentsIntent::AccountUsageLoaded(LoadedAccountUsage {
                account: organization(),
                usage: Ok(AccountUsage::Balance(balance)),
                read_at: at(10),
                waits_for_screen: false,
            }),
        );
        let _ = reduce(&mut state, bill_loaded(Ok(bill_of(40, 2))));

        state
    }

    #[test]
    fn the_bill_comes_before_what_the_provider_counted() {
        let state = organization_with_bill(counted(4.2));

        let bill = bill_of(40, 2);
        assert_eq!(
            spent_of(&state, &organization()),
            Some(SpentThisMonth::Bill {
                bill: &bill,
                observed_at: now(),
                is_stale: false,
            })
        );
    }

    #[test]
    fn with_no_bill_the_provider_count_tells_it() {
        let account = found_key("tealcloud");
        let state =
            with_key_read(&account, Ok(AccountUsage::Balance(counted(4.2))));

        let amount = Amount::new(4.2, "USD").expect("a number");
        assert_eq!(
            spent_of(&state, &account),
            Some(SpentThisMonth::Counted {
                amount: &amount,
                observed_at: at(10),
                is_stale: false,
            })
        );
    }

    /// A count made of the kinds of money of the agent's sessions is what
    /// they spent at API prices, an estimate.
    #[test]
    fn a_count_by_kind_is_the_spend_at_api_prices() {
        let account = found_key("anthropic");
        let balance = counted(42.1).with_spent_by_kind(Some(input_money(1)));
        let state = with_key_read(&account, Ok(AccountUsage::Balance(balance)));

        let amount = Amount::new(42.1, "USD").expect("a number");
        let by_kind = input_money(1);
        let spent = spent_of(&state, &account);
        assert_eq!(
            spent,
            Some(SpentThisMonth::AtApiPrices {
                amount: &amount,
                by_kind: &by_kind,
                observed_at: at(10),
                is_stale: false,
            })
        );
        assert_eq!(spent.map(|spent| spent.observed_at()), Some(at(10)));
    }

    #[test]
    fn a_key_that_told_no_spend_has_none() {
        let account = found_key("tealcloud");
        let state = with_key_read(
            &account,
            Ok(AccountUsage::Balance(Balance::new(None, None))),
        );
        let unread = with_accounts(
            &[(claude(), connected(), vec![account.clone()])],
            AgentsSetup::default(),
        );

        assert_eq!(spent_of(&state, &account), None);
        assert_eq!(spent_of(&unread, &account), None);
    }

    /// Owner, 2026-12-14: a failed read of the bill keeps the last bill,
    /// stale, with when it was read; the price-based count does not take
    /// its place.
    #[test]
    fn a_failed_bill_read_keeps_the_bill_stale() {
        let mut state = organization_with_bill(counted(4.2));
        let down = SourceError::Network(String::from("down"));
        let _ = reduce(&mut state, bill_loaded(Err(down)));

        let bill = bill_of(40, 2);
        assert_eq!(
            spent_of(&state, &organization()),
            Some(SpentThisMonth::Bill {
                bill: &bill,
                observed_at: now(),
                is_stale: true,
            })
        );
    }
}
