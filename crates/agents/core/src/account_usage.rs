//! The accounts the provider parts find, and the usage of one of them
//! (spec 2026-11-23-accounts-apart-from-profiles, Decisions 5 and 8). Which
//! way a part reads is its business, and with no way that works it answers
//! nothing; the reads themselves are in `otty-agents-plugins`.

use crate::account::Account;
use crate::balance::Balance;
use crate::limits::Limits;
use crate::part_need::PartNeed;
use crate::usage_part::UsagePart;

/// What OTTY read of an account.
#[derive(Debug, Clone, PartialEq)]
pub enum AccountUsage {
    /// What a key told of its money: the money left, the limit of the
    /// key, the money spent this month and the credits.
    Balance(Balance),
    /// The limits of a subscription, as its provider part read them.
    Limits(Limits),
}

impl AccountUsage {
    /// The parts the provider part could not read in this answer, from
    /// OTTY's fixed list (spec 2026-11-16-agents-mode, Decision 19). Empty
    /// for a complete answer, and for every answer of a plugin built for
    /// the provider contract 0.1, which can not name them.
    ///
    /// ```
    /// use otty_agents::{AccountUsage, Billing, Limits, UsagePart, UsageWindows};
    ///
    /// let limits =
    ///     Limits::new(Billing::UsageWindows(UsageWindows::default()), None)
    ///         .with_missing(vec![UsagePart::ExtraUsage]);
    ///
    /// assert_eq!(
    ///     AccountUsage::Limits(limits).missing(),
    ///     [UsagePart::ExtraUsage]
    /// );
    /// ```
    pub fn missing(&self) -> &[UsagePart] {
        match self {
            AccountUsage::Balance(balance) => balance.missing(),
            AccountUsage::Limits(limits) => limits.missing(),
        }
    }
}

/// The accounts the provider parts found, and their needs that belong to
/// no account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoundAccounts {
    accounts: Vec<Account>,
    needs: Vec<PartNeed>,
}

impl FoundAccounts {
    /// The accounts, part by part in the order of the parts, each in the
    /// order its part gave.
    pub fn accounts(&self) -> &[Account] {
        &self.accounts
    }

    /// What the parts asked the user that belongs to no account, such as
    /// a login file a part does not understand.
    pub fn needs(&self) -> &[PartNeed] {
        &self.needs
    }

    /// The accounts `accounts` with the needs `needs`.
    pub fn new(accounts: Vec<Account>, needs: Vec<PartNeed>) -> Self {
        Self { accounts, needs }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balance::Amount;
    use crate::limits::{Billing, UsageWindows};

    fn windows() -> Limits {
        Limits::new(Billing::UsageWindows(UsageWindows::default()), None)
    }

    /// Decision 19 of spec 2026-11-16-agents-mode: usage that names no
    /// missing part is complete, as every answer of a plugin built for
    /// the provider contract 0.1 is.
    #[test]
    fn usage_that_names_no_missing_part_is_complete() {
        let limits = AccountUsage::Limits(windows());
        let balance =
            AccountUsage::Balance(Balance::new(Amount::new(4.2, "USD"), None));

        assert!(limits.missing().is_empty());
        assert!(balance.missing().is_empty());
    }

    /// The parts the provider part could not read reach the usage OTTY
    /// takes, for the limits of a subscription and for the money of a key.
    #[test]
    fn the_missing_parts_reach_the_usage() {
        let limits = AccountUsage::Limits(
            windows().with_missing(vec![UsagePart::ExtraUsage]),
        );
        let balance = AccountUsage::Balance(
            Balance::new(None, None)
                .with_missing(vec![UsagePart::SpentThisMonth]),
        );

        assert_eq!(limits.missing(), [UsagePart::ExtraUsage]);
        assert_eq!(balance.missing(), [UsagePart::SpentThisMonth]);
    }
}
