//! The accounts the provider parts find, and the usage of one of them
//! (spec 2026-11-23-accounts-apart-from-profiles, Decisions 5 and 8). Which
//! way a part reads is its business; a reading names the parts it could
//! not read, and a read that failed is an error (spec
//! 2026-11-16-agents-mode, Decision 19). The reads themselves are in
//! `otty-agents-plugins`.

use std::time::SystemTime;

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
    /// for a complete answer.
    ///
    /// ```
    /// use otty_agents::{AccountUsage, Billing, Limits, Subscription, UsagePart};
    ///
    /// let limits =
    ///     Limits::new(Billing::Subscription(Subscription::default()), None)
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

    /// When the reading was true, for one read from an older record such
    /// as a session file; `None` when the provider told it as it is now.
    /// The time OTTY read it is apart from this.
    ///
    /// ```
    /// use std::time::{Duration, SystemTime};
    ///
    /// use otty_agents::{AccountUsage, Balance};
    ///
    /// let at = SystemTime::UNIX_EPOCH + Duration::from_secs(60);
    /// let usage =
    ///     AccountUsage::Balance(Balance::new(None, None).with_recorded_at(at));
    ///
    /// assert_eq!(usage.recorded_at(), Some(at));
    /// ```
    pub fn recorded_at(&self) -> Option<SystemTime> {
        match self {
            AccountUsage::Balance(balance) => balance.recorded_at(),
            AccountUsage::Limits(limits) => limits.recorded_at(),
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
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::balance::Amount;
    use crate::limits::{Billing, Subscription};

    fn windows() -> Limits {
        Limits::new(Billing::Subscription(Subscription::default()), None)
    }

    /// Decision 19 of spec 2026-11-16-agents-mode: usage that names no
    /// missing part is complete.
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

    /// The time a reading was true reaches the usage OTTY takes, for the
    /// limits of a subscription and for the money of a key alike.
    #[test]
    fn the_time_a_reading_was_true_reaches_the_usage() {
        let recorded_at = SystemTime::UNIX_EPOCH + Duration::from_secs(60);

        let limits =
            AccountUsage::Limits(windows().with_recorded_at(recorded_at));
        let balance = AccountUsage::Balance(
            Balance::new(Amount::new(4.2, "USD"), None)
                .with_recorded_at(recorded_at),
        );
        let now = AccountUsage::Limits(windows());

        assert_eq!(limits.recorded_at(), Some(recorded_at));
        assert_eq!(balance.recorded_at(), Some(recorded_at));
        assert_eq!(now.recorded_at(), None);
    }
}
