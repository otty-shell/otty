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
    Account, AccountKind, AccountUsage, Balance, SourceError, SourceFailure,
    SourceId, Unavailable,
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

    /// Whether a read of the usage is on its way.
    pub(crate) fn is_reading(&self) -> bool {
        self.reads.is_reading()
    }

    /// Whether the latest read started may start the agent's program: it
    /// was asked while Agents mode was on screen.
    pub(crate) fn may_start_programs(&self) -> bool {
        self.may_start_programs
    }

    /// Whether the usage waits for the agent's program: a read while
    /// Agents mode was away gave nothing, and the read on screen may.
    pub(crate) fn waits_for_programs(&self) -> bool {
        self.waits_for_programs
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
    /// could not start the agent's program and gave nothing waits for it:
    /// the provider part may read by asking the agent, such as with
    /// `claude /usage`, once the program may start (issue 29 of spec
    /// 2026-11-19-agent-plugins). Its empty answer tells nothing, so the
    /// last good numbers stay as they are.
    fn apply(
        &mut self,
        usage: Result<AccountUsage, SourceError>,
        read_at: SystemTime,
    ) {
        let gave_something = match &usage {
            Ok(AccountUsage::Limits(answer)) => !answer.is_nothing(),
            Ok(AccountUsage::Balance(balance)) => !balance.is_nothing(),
            Err(_) => false,
        };

        self.reads.end_at(read_at);
        self.waits_for_programs = !gave_something && !self.may_start_programs;

        if self.waits_for_programs && usage.is_ok() {
            return;
        }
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
/// them; `None` for the money of a key or an organization.
fn answered_limits(
    usage: &AccountUsage,
    read_at: SystemTime,
) -> Option<AccountLimits> {
    let AccountUsage::Limits(answer) = usage else {
        return None;
    };

    let read = match answer.is_nothing() {
        true => LimitsRead::NoSources,
        false => LimitsRead::Answered(answer.clone()),
    };
    let mut limits = AccountLimits::default();
    limits.apply(read, read_at);
    Some(limits)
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
        no_limits_usage, organization,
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
            otty_agents::Billing::UsageWindows(
                otty_agents::UsageWindows::default(),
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

    /// Decision 19 of spec 2026-11-16-agents-mode: a reading of only the
    /// parts the part could not read is a reading, not the empty answer:
    /// it is kept with its parts for the limits, and waits for no program.
    #[test]
    fn a_reading_of_only_missing_parts_is_kept_with_its_parts() {
        let mut reads = AccountReads::default();
        let missing_only = otty_agents::Limits::new(
            otty_agents::Billing::UsageWindows(
                otty_agents::UsageWindows::default(),
            ),
            None,
        )
        .with_missing(vec![otty_agents::UsagePart::Window { minutes: 300 }]);

        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        reads.apply(loaded(
            chatgpt_login(),
            Ok(limits_usage(missing_only)),
            at(10),
        ));
        let waits =
            reads.start(vec![chatgpt_login()], Which::WaitingForPrograms, true);
        let kept = reads
            .of(&chatgpt_login())
            .and_then(AccountRead::limits)
            .and_then(|limits| limits.last_good())
            .map(|(limits, _)| limits.missing().to_vec());

        assert!(waits.is_empty(), "the reading needed no program");
        assert_eq!(
            kept,
            Some(vec![otty_agents::UsagePart::Window { minutes: 300 }])
        );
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

    /// The regression of PR #131: a read while Agents mode is away may
    /// not start the agent's program, so an empty answer then tells
    /// nothing. The last good numbers stay, and the account waits for the
    /// program.
    #[test]
    fn an_empty_read_without_programs_keeps_the_last_good_numbers() {
        let mut reads = AccountReads::default();
        let wanted = || vec![chatgpt_login(), tealcloud()];
        let no_balance = AccountUsage::Balance(Balance::new(None, None));

        let _ = reads.start(wanted(), Which::Every, true);
        reads.apply(loaded(
            chatgpt_login(),
            Ok(limits_usage(five_hour_limits(42.0))),
            at(10),
        ));
        reads.apply(loaded(tealcloud(), Ok(left(110.0)), at(10)));
        let _ = reads.start(wanted(), Which::Every, false);
        reads.apply(loaded(chatgpt_login(), Ok(no_limits_usage()), at(20)));
        reads.apply(loaded(tealcloud(), Ok(no_balance), at(20)));

        let login = reads.of(&chatgpt_login()).expect("the login was read");
        let limits = login.limits().expect("the limits stay");
        assert!(limits.has_sources(), "a part still reads them");
        assert_eq!(
            limits.last_good().map(|(_, read_at)| read_at),
            Some(at(10))
        );
        assert!(login.waits_for_programs());
        let key = reads.of(&tealcloud()).expect("the key was read");
        assert_eq!(
            key.balance()
                .map(|(balance, read_at)| (balance.clone(), read_at)),
            Some((Balance::new(Amount::new(110.0, "CNY"), None), at(10)))
        );
        assert!(key.waits_for_programs());
    }

    /// An empty answer on screen is the answer: the programs had their
    /// chance, so nothing waits and nothing reads the limits.
    #[test]
    fn an_empty_read_on_screen_is_the_answer() {
        let mut reads = AccountReads::default();

        let _ = reads.start(vec![chatgpt_login()], Which::Every, true);
        let reading = reads.of(&chatgpt_login()).map(AccountRead::is_reading);
        reads.apply(loaded(chatgpt_login(), Ok(no_limits_usage()), at(10)));

        let read = reads.of(&chatgpt_login()).expect("the login was read");
        assert_eq!(reading, Some(true));
        assert!(!read.is_reading());
        assert!(read.may_start_programs());
        assert!(!read.waits_for_programs());
        assert!(read.limits().is_some_and(|limits| !limits.has_sources()));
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

    /// Limits with the five-hour and the weekly window, as the usage API
    /// of a subscription gives them.
    fn five_hour_and_weekly_limits() -> otty_agents::Limits {
        let windows = vec![
            otty_agents::LimitWindow::new(
                otty_agents::WindowId::hours(5),
                42.0,
                None,
            ),
            otty_agents::LimitWindow::new(
                otty_agents::WindowId::days(7),
                10.0,
                None,
            ),
        ];

        otty_agents::Limits::new(
            otty_agents::Billing::UsageWindows(otty_agents::UsageWindows::new(
                windows, None,
            )),
            None,
        )
    }

    /// Review of PR #140, point 2: an answer with fewer numbers than the
    /// last complete one (here no money spent this month) is partial, not
    /// an update: the last complete balance stays, with its time.
    #[test]
    #[ignore = "PR #140 review, stage 1: fails until stage 2"]
    fn a_partial_balance_does_not_replace_a_complete_one() {
        let mut reads = AccountReads::default();
        let complete = Balance::new(Amount::new(110.0, "CNY"), None)
            .with_spent_this_month(Amount::new(6.0, "CNY"));

        let _ = reads.start(vec![tealcloud()], Which::Every, true);
        let answer = Ok(AccountUsage::Balance(complete.clone()));
        reads.apply(loaded(tealcloud(), answer, at(10)));
        let _ = reads.start(vec![tealcloud()], Which::Every, true);
        reads.apply(loaded(tealcloud(), Ok(left(105.0)), at(20)));

        let read = reads.of(&tealcloud()).expect("the key was read");
        assert_eq!(
            read.balance()
                .map(|(balance, read_at)| (balance.clone(), read_at)),
            Some((complete, at(10)))
        );
    }

    /// Review of PR #140, point 2: limits that miss a window the part
    /// gave before, such as the weekly one, are partial: the last complete
    /// limits stay, with their time.
    #[test]
    #[ignore = "PR #140 review, stage 1: fails until stage 2"]
    fn limits_missing_a_window_do_not_replace_the_complete_ones() {
        let mut reads = AccountReads::default();
        let complete = five_hour_and_weekly_limits();

        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        let answer = Ok(limits_usage(complete.clone()));
        reads.apply(loaded(chatgpt_login(), answer, at(10)));
        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        let partial = Ok(limits_usage(five_hour_limits(50.0)));
        reads.apply(loaded(chatgpt_login(), partial, at(20)));

        let limits = reads.of(&chatgpt_login()).and_then(AccountRead::limits);
        assert_eq!(
            limits.and_then(AccountLimits::last_good),
            Some((&complete, at(10)))
        );
    }

    /// Review of PR #140, point 2: a read on screen whose part found no way
    /// that works answers nothing; that is not an update either, so the
    /// last good limits stay instead of "Numbers not found".
    #[test]
    #[ignore = "PR #140 review, stage 1: fails until stage 2"]
    fn an_empty_read_on_screen_keeps_the_last_good_limits() {
        let mut reads = AccountReads::default();

        let _ = reads.start(vec![chatgpt_login()], Which::Every, true);
        let answer = Ok(limits_usage(five_hour_limits(42.0)));
        reads.apply(loaded(chatgpt_login(), answer, at(10)));
        let _ = reads.start(vec![chatgpt_login()], Which::Every, true);
        reads.apply(loaded(chatgpt_login(), Ok(no_limits_usage()), at(20)));

        let limits = reads.of(&chatgpt_login()).and_then(AccountRead::limits);
        assert_eq!(
            limits
                .and_then(AccountLimits::last_good)
                .map(|(_, read_at)| read_at),
            Some(at(10))
        );
    }

    /// Review of PR #140, points 1 and 4: a bill read that fails keeps the
    /// last good bill, shown as stale, as every other kind does (spec
    /// Decision 5). Today the bill is dropped and the money falls back to
    /// the next source. Owner to confirm: see the draft spec text.
    #[test]
    #[ignore = "PR #140 review, stage 1: fails until stage 2"]
    fn a_failed_bill_read_keeps_the_last_good_bill() {
        let mut reads = AccountReads::default();
        let bill = |bill, read_at| LoadedBill {
            organization: organization(),
            given: Vec::new(),
            bill,
            read_at,
        };

        let _ = reads.start_bills(vec![organization()], Which::Every);
        reads.apply_bill(bill(Ok(bill_of(1, 2)), at(10)));
        let _ = reads.start_bills(vec![organization()], Which::Every);
        let down = SourceError::Network(String::from("down"));
        reads.apply_bill(bill(Err(down), at(20)));

        let kept = reads.of(&organization()).map(AccountRead::bill);
        assert_eq!(kept.and_then(AccountBill::answer), Some(&bill_of(1, 2)));
    }
}
