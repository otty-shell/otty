//! The accounts of providers, apart from the profiles (spec
//! 2026-11-23-accounts-apart-from-profiles, Decisions 1, 5 and 8): the
//! accounts the provider parts found and what was read of each, OTTY's own
//! logins with their login tabs, the names they are shown by, and the Add
//! account and key dialogs.
//!
//! The accounts come from the provider parts, each found by one part in
//! the shown profiles of its own plugin and kept by its plugin and id. Two
//! plugins that read one login give two accounts, which OTTY never joins.
//! A profile and an account know nothing of each other: the usage of each
//! account, and the bill of an organization, are read by the provider part
//! that found it, in the folders it was found in, once per account. A
//! hidden account is not read (spec 2026-11-19, Decision 7).

pub(crate) mod account_reads;
pub(crate) mod add_account_dialog;
pub(crate) mod bill;
pub(crate) mod key_dialog;
pub(crate) mod limits;
pub(crate) mod login_tabs;
pub(crate) mod naming;
pub(crate) mod own_login_actions;

use otty_agents::{
    Account, AccountKind, FoundAccounts, GivenKey, PartNeed, Registry,
};

use self::account_reads::AccountReads;
use self::limits::AccountLimits;
use crate::freshness::Which;
use crate::saved_profiles::SavedProfiles;
use crate::types::{LoadedAccountUsage, LoadedBill};

/// The accounts the provider parts found and what was read of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Accounts {
    found: FoundAccounts,
    reads: AccountReads,
}

impl Accounts {
    /// The accounts the provider parts found, hidden ones too, each once
    /// however many profiles it was found in, in the order the parts gave
    /// them.
    pub(crate) fn all(&self) -> Vec<Account> {
        self.found.accounts().to_vec()
    }

    /// The accounts the provider parts found that the user did not hide in
    /// `saved`, the content of `agents.json`, in the order the parts gave
    /// them.
    pub(crate) fn shown(&self, saved: Option<&SavedProfiles>) -> Vec<Account> {
        let mut accounts = self.all();

        accounts.retain(|account| !is_hidden(saved, account));
        accounts
    }

    /// What the provider parts asked the user that belongs to no account.
    pub(crate) fn found_needs(&self) -> &[PartNeed] {
        self.found.needs()
    }

    /// What was read of the accounts.
    pub(crate) fn reads(&self) -> &AccountReads {
        &self.reads
    }

    /// The limits of the subscription `account` as its provider part in
    /// `registry` read them; `None` before a read, or when no part reads
    /// it.
    pub(crate) fn limits(
        &self,
        account: &Account,
        registry: &Registry,
    ) -> Option<&AccountLimits> {
        registry.reader_of(account)?;
        self.reads.of(account)?.limits()
    }

    /// Take `found`, the accounts a read of the profiles found. An account
    /// keeps what was read of it while the keys given for it are the same
    /// in `earlier`, the content of `agents.json` before the read, and in
    /// `saved`, its content now.
    pub(crate) fn apply_found(
        &mut self,
        found: FoundAccounts,
        earlier: Option<&SavedProfiles>,
        saved: Option<&SavedProfiles>,
    ) {
        self.found = found;
        self.forget_reads_with_other_keys(earlier, saved);
    }

    /// Forget what was read of each account whose given keys in `saved`,
    /// the content of `agents.json` now, are not the ones `earlier`, its
    /// content before, held: another key reads other usage, or the bill of
    /// another organization.
    pub(crate) fn forget_reads_with_other_keys(
        &mut self,
        earlier: Option<&SavedProfiles>,
        saved: Option<&SavedProfiles>,
    ) {
        let changed: Vec<Account> = self
            .found
            .accounts()
            .iter()
            .filter(|account| {
                let before = earlier
                    .map(|saved| saved.given_keys_of(account))
                    .unwrap_or_default();
                before != given_keys_of(saved, account).as_slice()
            })
            .cloned()
            .collect();

        for account in &changed {
            self.reads.forget(account);
        }
    }

    /// Start a read of the usage of each account not hidden in `saved`
    /// that a provider part of `registry` reads, that `which` picks and
    /// that has none on its way, and return those accounts with the keys
    /// the user gave for them. The read may start the agent's program when
    /// `may_start_programs`, while the mode is on screen.
    pub(crate) fn start_reads(
        &mut self,
        saved: Option<&SavedProfiles>,
        registry: &Registry,
        which: Which,
        may_start_programs: bool,
    ) -> Vec<(Account, Vec<GivenKey>)> {
        let wanted = self.read_accounts(saved, registry);

        let started = self.reads.start(wanted, which, may_start_programs);
        with_given_keys(saved, started)
    }

    /// Start a read of the usage of each account paid per token that
    /// waits for new list prices and has none on its way, and return those
    /// accounts with the keys the user gave for them in `saved`. The read
    /// may start the agent's program when `may_start_programs`.
    pub(crate) fn start_reads_at_new_prices(
        &mut self,
        saved: Option<&SavedProfiles>,
        may_start_programs: bool,
    ) -> Vec<(Account, Vec<GivenKey>)> {
        let started = self.reads.start_at_new_prices(may_start_programs);

        with_given_keys(saved, started)
    }

    /// Start a read of the bill of each organization not hidden in `saved`
    /// that a provider part of `registry` reads, that `which` picks and
    /// that has none on its way, and return those organizations with the
    /// keys the user gave for them (spec Decision 9). Whether an account
    /// is an organization with a bill is its provider part's call.
    pub(crate) fn start_bill_reads(
        &mut self,
        saved: Option<&SavedProfiles>,
        registry: &Registry,
        which: Which,
    ) -> Vec<(Account, Vec<GivenKey>)> {
        let organizations = self
            .read_accounts(saved, registry)
            .into_iter()
            .filter(|account| account.kind() == AccountKind::Organization)
            .collect();

        let started = self.reads.start_bills(organizations, which);
        with_given_keys(saved, started)
    }

    /// The list prices changed: each account paid per token wants a read
    /// at the new prices.
    pub(crate) fn wait_for_prices(&mut self) {
        self.reads.wait_for_prices();
    }

    /// Forget what was read of `account`, so it is read again at once.
    pub(crate) fn forget_read(&mut self, account: &Account) {
        self.reads.forget(account);
    }

    /// Take the usage of one account.
    pub(crate) fn apply_usage(&mut self, loaded: LoadedAccountUsage) {
        self.reads.apply(loaded);
    }

    /// Take the bill of one organization.
    pub(crate) fn apply_bill(&mut self, loaded: LoadedBill) {
        self.reads.apply_bill(loaded);
    }

    /// The accounts not hidden in `saved` whose usage OTTY reads: each one
    /// a part in `registry` found.
    fn read_accounts(
        &self,
        saved: Option<&SavedProfiles>,
        registry: &Registry,
    ) -> Vec<Account> {
        self.shown(saved)
            .into_iter()
            .filter(|account| registry.reader_of(account).is_some())
            .collect()
    }
}

/// Whether the user hid `account` in `saved`, the content of
/// `agents.json`.
pub(crate) fn is_hidden(
    saved: Option<&SavedProfiles>,
    account: &Account,
) -> bool {
    saved.is_some_and(|saved| saved.is_account_hidden(account))
}

/// The keys the user gave in `saved` for `account` after needs of plugin
/// parts asked for them; none while `agents.json` is not read.
pub(crate) fn given_keys_of(
    saved: Option<&SavedProfiles>,
    account: &Account,
) -> Vec<GivenKey> {
    saved
        .map(|saved| saved.given_keys_of(account).to_vec())
        .unwrap_or_default()
}

/// Each account of `accounts` with the keys the user gave for it in
/// `saved`.
fn with_given_keys(
    saved: Option<&SavedProfiles>,
    accounts: Vec<Account>,
) -> Vec<(Account, Vec<GivenKey>)> {
    accounts
        .into_iter()
        .map(|account| {
            let given = given_keys_of(saved, &account);
            (account, given)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::saved_profiles::SavedProfiles;
    use crate::testing::{
        chatgpt_login, chatgpt_login_in, claude, codex, codex_work, connected,
        organization, with_accounts,
    };

    /// Spec Decision 2: one account, one row, however many profiles it
    /// was found in.
    #[test]
    fn an_account_of_two_profiles_is_listed_once_in_the_order_found() {
        let state = with_accounts(
            &[
                (claude(), connected(), vec![organization()]),
                (
                    codex(),
                    connected(),
                    vec![chatgpt_login_in("/home/user/.codex")],
                ),
                (
                    codex_work(),
                    connected(),
                    vec![chatgpt_login_in("/home/user/.codex-work")],
                ),
            ],
            SavedProfiles::default(),
        );

        let accounts = state.accounts().shown(state.saved());

        assert_eq!(accounts.len(), 2);
        assert!(accounts[0].is_same_account(&organization()));
        assert!(accounts[1].is_same_account(&chatgpt_login()));
        assert_eq!(accounts[1].found_in().len(), 2);
    }
}
