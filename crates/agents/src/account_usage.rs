//! The accounts the provider parts find, and the usage of one of them
//! (spec 2026-11-23-accounts-apart-from-profiles, Decisions 5 and 8). Which
//! way a part reads is its business, and with no way that works it answers
//! nothing; the reads themselves are in `plugin/account_usage.rs`.

use crate::account::Account;
use crate::balance::Balance;
use crate::limits::Limits;
use crate::part_need::PartNeed;

/// What OTTY read of an account.
#[derive(Debug, Clone, PartialEq)]
pub enum AccountUsage {
    /// What a key told of its money: the money left, the limit of the
    /// key, the money spent this month and the credits.
    Balance(Balance),
    /// The limits of a subscription, as its provider part read them.
    Limits(Limits),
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
