//! What was read of each account (spec
//! 2026-11-23-accounts-apart-from-profiles, Decisions 1, 5 and 8): its
//! usage, the limits of a subscription or the money of a key or an
//! organization, and the bill of an organization. The provider part that
//! found the account reads them, in the folders it found it in; no profile
//! takes part. Each account is read once, and the last good numbers stay,
//! with their time, when a later read fails. The limits of a subscription
//! are kept as each read leaves them, not made again when they are
//! shown.

use std::time::SystemTime;

use otty_agents::{
    Account, AccountKind, AccountUsage, Balance, Billing, Limits, SourceError,
    SourceFailure, SourceId, Unavailable,
};

use crate::accounts::bill::AccountBill;
use crate::accounts::limits::AccountLimits;
use crate::freshness::{ReadState, Which};
use crate::last_good::LastGood;
use crate::types::{LimitsRead, LoadedAccountUsage, LoadedBill};

/// What was read of one account.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AccountRead {
    account: Account,
    usage: LastGood<AccountUsage, SourceError>,
    limits: Option<AccountLimits>,
    reads: ReadState,
    may_start_programs: bool,
    waits_for_programs: bool,
    /// Whether the list prices changed since the read on its way or the
    /// last one started: the provider part of an account paid per token
    /// prices what the agent's sessions spent at them (issue 22).
    waits_for_prices: bool,
    bill: AccountBill,
}

impl AccountRead {
    /// Why the latest read of the usage failed, when it did.
    pub(crate) fn failure(&self) -> Option<&SourceError> {
        self.usage.failure()
    }

    /// The last good money left or key limit and when it was read.
    pub(crate) fn balance(&self) -> Option<(&Balance, SystemTime)> {
        match self.usage.answer() {
            Some((AccountUsage::Balance(balance), read_at)) => {
                Some((balance, read_at))
            },
            _ => None,
        }
    }

    /// The limits of a subscription its provider part read; `None` before
    /// any read that told of them. A part with no way to read the limits,
    /// or no part that reads the account, is nothing to show.
    pub(crate) fn limits(&self) -> Option<&AccountLimits> {
        self.limits.as_ref()
    }

    /// What was read of the bill of the organization the account is.
    pub(crate) fn bill(&self) -> &AccountBill {
        &self.bill
    }

    /// Nothing read yet of `account`.
    fn new(account: Account) -> Self {
        Self {
            account,
            usage: LastGood::default(),
            limits: None,
            reads: ReadState::default(),
            may_start_programs: true,
            waits_for_programs: false,
            waits_for_prices: false,
            bill: AccountBill::default(),
        }
    }

    /// Whether the usage needs a read for `which`: unlike
    /// [`ReadState::is_wanted`], usage that waits for the agent's program
    /// are stale whatever their time.
    fn is_wanted(&self, which: Which) -> bool {
        match which {
            Which::WaitingForPrograms => self.waits_for_programs,
            Which::Stale(_) => {
                self.waits_for_programs || self.reads.is_wanted(which)
            },
            Which::Every => true,
        }
    }

    /// Start a read, which may start the agent's program when
    /// `may_start_programs`; `false` when one is on its way.
    fn start(&mut self, may_start_programs: bool) -> bool {
        if !self.reads.start() {
            return false;
        }

        self.may_start_programs = may_start_programs;
        true
    }

    /// Take the answer of a read that ended at `read_at`: usage replaces
    /// the last good ones, a failure keeps them and says why. A read that
    /// could not start the agent's program and gave no value, only the
    /// parts it could not read at most, waits for it:
    /// the provider part may read by asking the agent, such as with
    /// `claude /usage`, once the program may start (issue 29 of spec
    /// 2026-11-19-agent-plugins).
    fn apply(
        &mut self,
        usage: Result<AccountUsage, SourceError>,
        read_at: SystemTime,
    ) {
        let gave_something = match &usage {
            Ok(AccountUsage::Limits(answer)) => limits_hold_a_value(answer),
            Ok(AccountUsage::Balance(balance)) => {
                balance_holds_a_value(balance)
            },
            Err(_) => false,
        };

        self.reads.end_at(read_at);
        self.waits_for_programs = !gave_something && !self.may_start_programs;

        match usage {
            Ok(usage) => {
                self.limits = answered_limits(&usage, read_at);
                self.usage.answered(usage, read_at);
            },
            Err(failure) => {
                let limits = self.limits.get_or_insert_default();
                limits.apply(failed_limits(&failure), read_at);
                self.usage.failed(failure);
            },
        }
    }
}

#[cfg(test)]
impl AccountRead {
    /// Whether a read is on its way and when the latest one ended.
    fn reads(&self) -> &ReadState {
        &self.reads
    }
}

/// What was read of every account.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct AccountReads {
    reads: Vec<AccountRead>,
}

impl AccountReads {
    /// What was read of `account`, if it was asked for.
    pub(crate) fn of(&self, account: &Account) -> Option<&AccountRead> {
        self.reads
            .iter()
            .find(|read| read.account.is_same_account(account))
    }

    /// Start a read of the usage of each account of `wanted` that
    /// `which` picks and that has no read on its way, and return those.
    /// The read may start the agent's program when `may_start_programs`.
    /// What was read of an account no longer wanted, such as one hidden,
    /// is forgotten.
    pub(crate) fn start(
        &mut self,
        wanted: Vec<Account>,
        which: Which,
        may_start_programs: bool,
    ) -> Vec<Account> {
        self.reads.retain(|read| {
            wanted
                .iter()
                .any(|account| account.is_same_account(&read.account))
        });

        let mut started = Vec::new();
        for account in wanted {
            let read = self.read_mut(&account);
            if read.is_wanted(which) && read.start(may_start_programs) {
                started.push(account);
            }
        }

        started
    }

    /// Start a read of the bill of each organization of `wanted` that
    /// `which` picks and that has no read of its bill on its way, and
    /// return those.
    pub(crate) fn start_bills(
        &mut self,
        wanted: Vec<Account>,
        which: Which,
    ) -> Vec<Account> {
        let mut started = Vec::new();

        for organization in wanted {
            let bill = &mut self.read_mut(&organization).bill;
            if bill.reads().is_wanted(which) && bill.start_reading() {
                started.push(organization);
            }
        }

        started
    }

    /// The list prices changed: the usage of each account paid per token
    /// that was read or is being read want a read at the new prices. The
    /// limits of a subscription have no price.
    pub(crate) fn wait_for_prices(&mut self) {
        for read in &mut self.reads {
            read.waits_for_prices =
                read.account.kind() != AccountKind::Subscription;
        }
    }

    /// Start a read of the usage of each account that waits for new list
    /// prices and has no read on its way, and return those. The read may
    /// start the agent's program when `may_start_programs`.
    pub(crate) fn start_at_new_prices(
        &mut self,
        may_start_programs: bool,
    ) -> Vec<Account> {
        let mut started = Vec::new();

        for read in &mut self.reads {
            if read.waits_for_prices && read.start(may_start_programs) {
                read.waits_for_prices = false;
                started.push(read.account.clone());
            }
        }

        started
    }

    /// Forget what was read of `account`, so it is read again at once,
    /// such as after the user gave a key a part asked for.
    pub(crate) fn forget(&mut self, account: &Account) {
        self.reads
            .retain(|read| !read.account.is_same_account(account));
    }

    /// Take the answer of the read of the usage of one account; an
    /// answer of an account no longer read is dropped.
    pub(crate) fn apply(&mut self, loaded: LoadedAccountUsage) {
        let Some(read) = self.asked_mut(&loaded.account) else {
            return;
        };

        read.apply(loaded.usage, loaded.read_at);
    }

    /// Take the answer of the read of the bill of one organization; an
    /// answer of an organization no longer read is dropped.
    pub(crate) fn apply_bill(&mut self, loaded: LoadedBill) {
        let Some(read) = self.asked_mut(&loaded.organization) else {
            return;
        };

        read.bill.apply(loaded.bill, loaded.read_at);
    }

    /// What was read of `account`, if it was asked for, to change it.
    fn asked_mut(&mut self, account: &Account) -> Option<&mut AccountRead> {
        self.reads
            .iter_mut()
            .find(|read| read.account.is_same_account(account))
    }

    /// What was read of `account`, made empty when it was never asked
    /// for.
    fn read_mut(&mut self, account: &Account) -> &mut AccountRead {
        let position = self
            .reads
            .iter()
            .position(|read| read.account.is_same_account(account));

        match position {
            Some(position) => &mut self.reads[position],
            None => {
                self.reads.push(AccountRead::new(account.clone()));
                let last = self.reads.len() - 1;
                &mut self.reads[last]
            },
        }
    }
}

/// The limits an answer of the usage read at `read_at` leaves: those of
/// a subscription, with nothing to show when its part had no way to read
/// them or read no value, only the parts it could not read, which the
/// screen does not show yet (PR #140); `None` for the money of a key or an
/// organization.
fn answered_limits(
    usage: &AccountUsage,
    read_at: SystemTime,
) -> Option<AccountLimits> {
    let AccountUsage::Limits(answer) = usage else {
        return None;
    };

    let read = match limits_hold_a_value(answer) {
        true => LimitsRead::Answered(answer.clone()),
        false => LimitsRead::NoSources,
    };
    let mut limits = AccountLimits::default();
    limits.apply(read, read_at);
    Some(limits)
}

/// Whether `limits` hold a value: a window, credits or extra usage of a
/// subscription. The parts the part could not read are no value.
fn limits_hold_a_value(limits: &Limits) -> bool {
    match limits.billing() {
        Billing::Subscription(subscription) => {
            !subscription.windows().is_empty()
                || subscription.credits().is_some()
                || subscription.extra_usage().is_some()
        },
        _ => true,
    }
}

/// Whether `balance` holds a value: the money left, the key's limit, the
/// money spent this month or the credits. The parts the part could not
/// read are no value.
fn balance_holds_a_value(balance: &Balance) -> bool {
    balance.left().is_some()
        || balance.key_limit().is_some()
        || balance.spent_this_month().is_some()
        || balance.credits().is_some()
}

/// What a failed read of the usage tells of the limits: nothing reads
/// them when no source of the account is there, else the provider part
/// failed with `failure`.
fn failed_limits(failure: &SourceError) -> LimitsRead {
    match failure {
        SourceError::NotAvailable(Unavailable::NoAccountSource) => {
            LimitsRead::NoSources
        },
        _ => LimitsRead::Failed(vec![SourceFailure::new(
            SourceId::ProviderPart,
            failure.clone(),
        )]),
    }
}

#[cfg(test)]
mod tests {
    use otty_agents::Amount;

    use super::*;
    use crate::testing::{
        at, bill_of, chatgpt_login, five_hour_limits, limits_usage,
        organization,
    };

    /// A made-up Tealcloud key found in the Claude Code folder.
    fn tealcloud() -> Account {
        crate::testing::found_key("tealcloud")
    }

    fn left(value: f64) -> AccountUsage {
        AccountUsage::Balance(Balance::new(Amount::new(value, "CNY"), None))
    }

    fn loaded(
        account: Account,
        usage: Result<AccountUsage, SourceError>,
        read_at: SystemTime,
    ) -> LoadedAccountUsage {
        LoadedAccountUsage {
            account,
            usage,
            read_at,
        }
    }

    #[test]
    fn an_account_is_read_once_until_its_read_ends() {
        let mut reads = AccountReads::default();
        let wanted = vec![tealcloud()];

        let first = reads.start(wanted.clone(), Which::Every, true);
        let again = reads.start(wanted.clone(), Which::Every, true);
        reads.apply(loaded(tealcloud(), Ok(left(110.0)), at(10)));
        let after = reads.start(wanted, Which::Stale(at(20)), true);

        assert_eq!(first, [tealcloud()]);
        assert!(again.is_empty(), "a read is on its way");
        assert!(after.is_empty(), "the read is fresh");
        let read = reads.of(&tealcloud()).map(AccountRead::reads);
        assert!(read.is_some_and(|read| !read.is_reading()));
    }

    #[test]
    fn a_failed_read_keeps_the_last_good_numbers_and_says_why() {
        let mut reads = AccountReads::default();
        let _ = reads.start(vec![tealcloud()], Which::Every, true);
        reads.apply(loaded(tealcloud(), Ok(left(110.0)), at(10)));
        let _ = reads.start(vec![tealcloud()], Which::Every, true);
        reads.apply(loaded(
            tealcloud(),
            Err(crate::testing::refused_key_need()),
            at(20),
        ));

        let read = reads.of(&tealcloud()).expect("the account was read");

        assert_eq!(
            read.balance().map(|(balance, at)| (balance.clone(), at)),
            Some((Balance::new(Amount::new(110.0, "CNY"), None), at(10)))
        );
        assert_eq!(read.failure(), Some(&crate::testing::refused_key_need()));
        assert_eq!(read.reads().read_at(), Some(at(20)));
    }

    /// An account no longer wanted is no longer read, and a late answer of
    /// it is dropped.
    #[test]
    fn an_account_no_longer_wanted_is_forgotten() {
        let mut reads = AccountReads::default();
        let _ = reads.start(vec![tealcloud()], Which::Every, true);

        let _ = reads.start(Vec::new(), Which::Every, true);
        reads.apply(loaded(tealcloud(), Ok(left(1.0)), at(10)));

        assert_eq!(reads.of(&tealcloud()), None);
    }

    #[test]
    fn the_limits_of_a_login_stay_when_a_later_read_fails() {
        let mut reads = AccountReads::default();
        let _ = reads.start(vec![chatgpt_login()], Which::Every, true);
        reads.apply(loaded(
            chatgpt_login(),
            Ok(limits_usage(five_hour_limits(42.0))),
            at(10),
        ));
        let answered = reads
            .of(&chatgpt_login())
            .and_then(AccountRead::limits)
            .cloned();
        reads.apply(loaded(
            chatgpt_login(),
            Err(crate::testing::login_expired()),
            at(20),
        ));
        let expired = reads
            .of(&chatgpt_login())
            .and_then(AccountRead::limits)
            .cloned();

        assert!(
            answered
                .as_ref()
                .is_some_and(|limits| limits.last_good().is_some())
        );
        let expired = expired.expect("the limits were read");
        assert_eq!(expired.needs().len(), 1);
        assert!(expired.last_good().is_some(), "the last good limits stay");
    }

    /// No part that reads the account, or a key, has no limits to draw.
    #[test]
    fn an_account_no_part_reads_or_a_key_has_no_limits_to_draw() {
        let mut reads = AccountReads::default();
        let wanted = vec![chatgpt_login(), tealcloud()];
        let _ = reads.start(wanted, Which::Every, true);
        reads.apply(loaded(
            chatgpt_login(),
            Err(SourceError::NotAvailable(Unavailable::NoAccountSource)),
            at(10),
        ));
        reads.apply(loaded(tealcloud(), Ok(left(1.0)), at(10)));

        let unread = reads.of(&chatgpt_login()).and_then(AccountRead::limits);
        let key = reads.of(&tealcloud()).and_then(AccountRead::limits);

        assert!(unread.is_some_and(|limits| !limits.has_sources()));
        assert_eq!(key, None);
    }

    /// A read while Agents mode was away did not start the agent's
    /// program; when it gave nothing, the program may answer on screen,
    /// so the usage waits for it although the read is fresh.
    #[test]
    fn a_read_that_gave_nothing_without_programs_waits_for_them() {
        let mut reads = AccountReads::default();
        let now = at(10_000);
        let wanted = || vec![chatgpt_login()];
        let stopped =
            || Err(SourceError::NotAvailable(Unavailable::ReadStopped));

        let _ = reads.start(wanted(), Which::Every, false);
        reads.apply(loaded(chatgpt_login(), stopped(), now));
        let waits = reads.start(wanted(), Which::Stale(now), true);
        reads.apply(loaded(chatgpt_login(), stopped(), now));
        let tried = reads.start(wanted(), Which::WaitingForPrograms, true);

        assert_eq!(waits, [chatgpt_login()]);
        assert!(tried.is_empty(), "on screen the programs had their chance");
    }

    /// Issue 29: an answer with nothing in it, read without the
    /// program, waits for it too; a real answer does not.
    #[test]
    fn only_an_empty_answer_without_programs_waits_for_them() {
        let mut reads = AccountReads::default();
        let nothing = otty_agents::Limits::new(
            otty_agents::Billing::Subscription(
                otty_agents::Subscription::default(),
            ),
            None,
        );

        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        reads.apply(loaded(chatgpt_login(), Ok(limits_usage(nothing)), at(10)));
        let waits =
            reads.start(vec![chatgpt_login()], Which::WaitingForPrograms, true);
        reads.apply(loaded(
            chatgpt_login(),
            Ok(limits_usage(five_hour_limits(10.0))),
            at(20),
        ));
        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        reads.apply(loaded(
            chatgpt_login(),
            Ok(limits_usage(five_hour_limits(10.0))),
            at(30),
        ));
        let answered =
            reads.start(vec![chatgpt_login()], Which::WaitingForPrograms, true);

        assert_eq!(waits, [chatgpt_login()]);
        assert!(answered.is_empty(), "the part needed no program");
    }

    /// The review of PR #147: a reading of only the parts the part could
    /// not read holds no value. Read without the program, it waits for
    /// it, as an empty answer does, and until the screen shows missing
    /// parts (PR #140) its limits are drawn as not read.
    #[test]
    fn a_reading_of_only_missing_parts_waits_for_programs_and_shows_no_limits()
    {
        let mut reads = AccountReads::default();
        let missing_only = otty_agents::Limits::new(
            otty_agents::Billing::Subscription(
                otty_agents::Subscription::default(),
            ),
            None,
        )
        .with_missing(vec![otty_agents::UsagePart::Window { minutes: 300 }]);
        let key_missing_only = AccountUsage::Balance(
            Balance::new(None, None)
                .with_missing(vec![otty_agents::UsagePart::MoneyLeft]),
        );

        let _ = reads.start(
            vec![chatgpt_login(), tealcloud()],
            Which::Every,
            false,
        );
        reads.apply(loaded(
            chatgpt_login(),
            Ok(limits_usage(missing_only)),
            at(10),
        ));
        reads.apply(loaded(tealcloud(), Ok(key_missing_only), at(10)));
        let waits = reads.start(
            vec![chatgpt_login(), tealcloud()],
            Which::WaitingForPrograms,
            true,
        );
        let limits = reads.of(&chatgpt_login()).and_then(AccountRead::limits);

        assert_eq!(waits, [chatgpt_login(), tealcloud()]);
        assert!(limits.is_some_and(|limits| !limits.has_sources()));
        assert!(limits.is_some_and(|limits| limits.last_good().is_none()));
    }

    /// A balance with nothing in it, read without the program, waits for
    /// it, as empty limits do: the part may read the key by asking the
    /// agent once the program may start.
    #[test]
    fn an_empty_balance_without_programs_waits_for_them() {
        let mut reads = AccountReads::default();
        let nothing = AccountUsage::Balance(Balance::new(None, None));

        let _ = reads.start(vec![tealcloud()], Which::Every, false);
        reads.apply(loaded(tealcloud(), Ok(nothing), at(10)));
        let waits =
            reads.start(vec![tealcloud()], Which::WaitingForPrograms, true);

        assert_eq!(waits, [tealcloud()]);
    }

    /// A real balance read without the program does not wait for it: the
    /// part needed no program.
    #[test]
    fn a_balance_without_programs_does_not_wait_for_them() {
        let mut reads = AccountReads::default();

        let _ = reads.start(vec![tealcloud()], Which::Every, false);
        reads.apply(loaded(tealcloud(), Ok(left(110.0)), at(10)));
        let answered =
            reads.start(vec![tealcloud()], Which::WaitingForPrograms, true);

        assert!(answered.is_empty(), "the part needed no program");
    }

    /// An empty balance read on screen does not wait: the programs had
    /// their chance.
    #[test]
    fn an_empty_balance_on_screen_does_not_wait() {
        let mut reads = AccountReads::default();
        let nothing = AccountUsage::Balance(Balance::new(None, None));

        let _ = reads.start(vec![tealcloud()], Which::Every, true);
        reads.apply(loaded(tealcloud(), Ok(nothing), at(10)));
        let tried =
            reads.start(vec![tealcloud()], Which::WaitingForPrograms, true);

        assert!(tried.is_empty(), "on screen the programs had their chance");
    }

    #[test]
    fn the_bill_of_an_organization_is_read_once_and_kept_with_it() {
        let mut reads = AccountReads::default();
        let wanted = || vec![organization()];

        let first = reads.start_bills(wanted(), Which::Every);
        let again = reads.start_bills(wanted(), Which::Every);
        reads.apply_bill(LoadedBill {
            organization: organization(),
            given: Vec::new(),
            bill: Ok(bill_of(1, 2)),
            read_at: at(10),
        });
        let bill = reads.of(&organization()).map(AccountRead::bill);

        assert_eq!(first, [organization()]);
        assert!(again.is_empty(), "a read is on its way");
        assert_eq!(bill.and_then(AccountBill::answer), Some(&bill_of(1, 2)));
    }
}
