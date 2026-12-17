//! What was read of each account (spec
//! 2026-11-23-accounts-apart-from-profiles, Decisions 1, 5 and 8): its
//! usage, metric by metric ([`UsageReadings`]), and the bill of an
//! organization. The provider part that found the account reads them, in
//! the folders it found it in; no profile takes part.
//!
//! One read of an account runs at a time (review of PR #140, point 4).
//! Its answer is one of:
//!
//! - a reading, partial, of only missing parts or complete: each metric
//!   is taken on its own;
//! - a genuine empty answer, no value and nothing missing: the account has
//!   no usage to show, and every number is gone;
//! - a failure: every value stays with its time, marked stale, and the
//!   card says why;
//! - a deferral: a read while Agents mode was away that failed, or gave
//!   no value, only because OTTY started no program for it. Nothing
//!   changes, not even the time of the latest read, and the account waits
//!   for a read on screen.
//!
//! A reading away that gave values although OTTY refused to start a
//! program for it is taken as a reading, and the account also waits for
//! one read on screen that catches up the rest (owner, 2026-12-17).
//!
//! A read asked for but not started, such as one asked while another is
//! on its way or while the numbers are fresh, changes nothing either. A
//! Refresh pressed while a read the user did not ask for is on its way
//! gets one read on screen after it; more presses add none.

use std::time::SystemTime;

use otty_agents::{
    Account, AccountKind, AccountUsage, PartNeed, SourceError, Unavailable,
};

use crate::accounts::bill::AccountBill;
use crate::accounts::usage_readings::UsageReadings;
use crate::freshness::{ReadState, Which};
use crate::types::{LoadedAccountUsage, LoadedBill};

/// What was read of one account.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AccountRead {
    account: Account,
    readings: UsageReadings,
    failure: Option<SourceError>,
    has_reader: bool,
    reads: ReadState,
    may_start_programs: bool,
    is_asked: bool,
    waits_for_programs: bool,
    /// Whether the list prices changed since the read on its way or the
    /// last one started: the provider part of an account paid per token
    /// prices what the agent's sessions spent at them (issue 22).
    waits_for_prices: bool,
    /// Whether a read on screen follows the one on its way: the user
    /// pressed Refresh during a read they did not ask for, or a key was
    /// given during it.
    wants_read_after: bool,
    /// Whether the answer of the read on its way is dropped: what was read
    /// was forgotten during it, such as when the user gave a key.
    drops_answer: bool,
    bill: AccountBill,
}

impl AccountRead {
    /// The numbers of the account, metric by metric.
    pub(crate) fn readings(&self) -> &UsageReadings {
        &self.readings
    }

    /// Why the latest read of the usage failed, when it did.
    pub(crate) fn failure(&self) -> Option<&SourceError> {
        self.failure.as_ref()
    }

    /// What the provider part asks the user to do after the latest read,
    /// such as log in again or give a key (spec 2026-11-19-agent-plugins,
    /// issue 20).
    pub(crate) fn need(&self) -> Option<&PartNeed> {
        self.failure.as_ref()?.need()
    }

    /// Whether a provider part reads the usage. `false` once a read found
    /// that none reads it: the mode then draws no numbers.
    pub(crate) fn has_reader(&self) -> bool {
        self.has_reader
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
    /// Agents mode was away was deferred, or gave values although OTTY
    /// refused to start a program for it, and the read on screen may start
    /// it.
    pub(crate) fn waits_for_programs(&self) -> bool {
        self.waits_for_programs
    }

    /// Nothing read yet of `account`.
    fn new(account: Account) -> Self {
        Self {
            account,
            readings: UsageReadings::default(),
            failure: None,
            has_reader: true,
            reads: ReadState::default(),
            may_start_programs: true,
            is_asked: false,
            waits_for_programs: false,
            waits_for_prices: false,
            wants_read_after: false,
            drops_answer: false,
            bill: AccountBill::default(),
        }
    }

    /// Whether the usage needs a read for `which`: unlike
    /// [`ReadState::is_wanted`], usage that waits for the agent's program
    /// or for the end of the read before are stale whatever their time.
    fn is_wanted(&self, which: Which) -> bool {
        let waits = self.waits_for_programs || self.wants_read_after;

        match which {
            Which::Waiting => waits,
            Which::Stale(_) => waits || self.reads.is_wanted(which),
            Which::Every | Which::Asked => true,
        }
    }

    /// Start a read for `which`, which may start the agent's program when
    /// `may_start_programs`; `false` when one is on its way. A Refresh,
    /// [`Which::Asked`], during a read the user did not ask for gets one
    /// read after it; during one they asked for it is the same read.
    fn start(&mut self, which: Which, may_start_programs: bool) -> bool {
        if self.reads.is_reading() {
            if which == Which::Asked && !self.is_asked {
                self.wants_read_after = true;
            }
            return false;
        }
        if !self.reads.start() {
            return false;
        }

        self.is_asked = which == Which::Asked
            || (which == Which::Waiting && self.wants_read_after);
        self.wants_read_after = false;
        self.may_start_programs = may_start_programs;
        true
    }

    /// Take the answer of a read that ended at `read_at`, by its kind:
    /// a deferral changes nothing and waits for the agent's program; no
    /// part that reads the account draws nothing; a failure keeps every
    /// value stale and says why; a genuine empty answer clears the
    /// numbers; a reading is taken metric by metric. A reading away during
    /// which OTTY refused to start a program, `waits_for_screen`, also
    /// waits for one read on screen to catch up the rest.
    fn apply(
        &mut self,
        usage: Result<AccountUsage, SourceError>,
        read_at: SystemTime,
        waits_for_screen: bool,
    ) {
        if self.drops_answer {
            self.drops_answer = false;
            self.reads.end();
            return;
        }

        match usage {
            Err(SourceError::NotAvailable(
                Unavailable::ProgramsNotStartedAway,
            )) => {
                self.reads.end();
                self.waits_for_programs = true;
                return;
            },
            Err(SourceError::NotAvailable(Unavailable::NoAccountSource)) => {
                self.readings.clear();
                self.failure = None;
                self.has_reader = false;
            },
            Err(failure) => {
                self.readings.mark_stale();
                self.failure = Some(failure);
                self.has_reader = true;
            },
            Ok(usage) if is_genuine_empty(&usage) => {
                self.readings.clear();
                self.failure = None;
                self.has_reader = true;
            },
            Ok(usage) => {
                self.readings.apply(&usage, read_at);
                self.failure = None;
                self.has_reader = true;
            },
        }

        self.reads.end_at(read_at);
        self.waits_for_programs = waits_for_screen;
    }

    /// Forget what was read, its bill too, so the account is read again
    /// at once, such as after the user gave a key a part asked for. A read
    /// of the usage on its way keeps going, its answer is dropped, and a
    /// read follows it, so the usage is never read twice at once.
    fn forget(&mut self) {
        let is_reading = self.reads.is_reading();
        let mut forgotten = Self::new(self.account.clone());
        if is_reading {
            let _ = forgotten.reads.start();
            forgotten.may_start_programs = self.may_start_programs;
            forgotten.drops_answer = true;
            forgotten.wants_read_after = true;
        }

        *self = forgotten;
    }
}

#[cfg(test)]
impl AccountRead {
    /// Whether a read is on its way and when the latest one ended.
    pub(crate) fn reads(&self) -> &ReadState {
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
            if read.is_wanted(which) && read.start(which, may_start_programs) {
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
            if read.waits_for_prices
                && read.start(Which::Every, may_start_programs)
            {
                read.waits_for_prices = false;
                started.push(read.account.clone());
            }
        }

        started
    }

    /// Forget what was read of `account`, so it is read again at once,
    /// such as after the user gave a key a part asked for. A read on its
    /// way is followed by a new one instead.
    pub(crate) fn forget(&mut self, account: &Account) {
        if let Some(read) = self.asked_mut(account) {
            read.forget();
        }
    }

    /// Take the answer of the read of the usage of one account; an
    /// answer of an account no longer read is dropped.
    pub(crate) fn apply(&mut self, loaded: LoadedAccountUsage) {
        let Some(read) = self.asked_mut(&loaded.account) else {
            return;
        };

        read.apply(loaded.usage, loaded.read_at, loaded.waits_for_screen);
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

/// Whether `usage` is the genuine empty answer of an account with no
/// usage to show: no value and no part named missing (spec
/// 2026-11-16-agents-mode, Decision 19). A reading of only missing parts
/// is not.
fn is_genuine_empty(usage: &AccountUsage) -> bool {
    match usage {
        AccountUsage::Limits(limits) => limits.is_nothing(),
        AccountUsage::Balance(balance) => balance.is_nothing(),
    }
}

#[cfg(test)]
mod tests {
    use otty_agents::{Amount, Balance, UsagePart, WindowId};

    use super::*;
    use crate::accounts::usage_readings::Metric;
    use crate::testing::{
        at, bill_of, chatgpt_login, five_hour_limits, limits_usage,
        no_limits_usage, organization, subscription_reading,
    };

    const FIVE_HOURS: UsagePart = UsagePart::Window { minutes: 300 };
    const WEEKLY: UsagePart = UsagePart::Window { minutes: 10_080 };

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
            waits_for_screen: false,
        }
    }

    /// The deferral of a read while Agents mode was away: OTTY started no
    /// program for it.
    fn deferred() -> Result<AccountUsage, SourceError> {
        Err(SourceError::NotAvailable(
            Unavailable::ProgramsNotStartedAway,
        ))
    }

    /// One row of the card as a test reads it: its value and whether it
    /// is stale with its time, or that it could not be retrieved.
    #[derive(Debug, PartialEq)]
    enum Row {
        Current(String),
        Stale(String, SystemTime),
        NotRetrieved,
    }

    fn row_of<T>(metric: &Metric<T>, text: impl Fn(&T) -> String) -> Row {
        match metric.observed() {
            None => Row::NotRetrieved,
            Some(observed) if observed.is_stale() => {
                Row::Stale(text(observed.value()), observed.observed_at())
            },
            Some(observed) => Row::Current(text(observed.value())),
        }
    }

    /// The five-hour row, the weekly row and the extra usage of the
    /// login, as the readings left them; `None` for a row that is gone.
    fn rows(reads: &AccountReads) -> [Option<Row>; 3] {
        let readings = reads
            .of(&chatgpt_login())
            .map(AccountRead::readings)
            .cloned()
            .unwrap_or_default();
        let window = |id: WindowId| {
            let window = readings
                .windows()
                .iter()
                .find(|window| *window.id() == id)?;
            Some(row_of(window.metric(), |value| {
                format!("{}%", value.window().percent_used().rounded())
            }))
        };
        let extra = readings.extra_usage().map(|extra| {
            row_of(extra, |extra| format!("${:?}", extra.spent()))
        });

        [window(WindowId::hours(5)), window(WindowId::days(7)), extra]
    }

    fn current(text: &str) -> Option<Row> {
        Some(Row::Current(text.to_string()))
    }

    fn stale(text: &str, observed_at: SystemTime) -> Option<Row> {
        Some(Row::Stale(text.to_string(), observed_at))
    }

    fn dollars(spent: f64) -> String {
        format!("${:?}", Some(spent))
    }

    /// Read the login once on screen at `read_at` with `usage`.
    fn read(
        reads: &mut AccountReads,
        usage: Result<AccountUsage, SourceError>,
        read_at: SystemTime,
    ) {
        let _ = reads.start(vec![chatgpt_login()], Which::Every, true);
        reads.apply(loaded(chatgpt_login(), usage, read_at));
    }

    /// The login read through steps 1 to 5 of the review of PR #140.
    fn through_step_five() -> AccountReads {
        let mut reads = AccountReads::default();
        read(
            &mut reads,
            subscription_reading(Some(30.0), None, Some(10.0), vec![WEEKLY]),
            at(10),
        );
        read(
            &mut reads,
            subscription_reading(
                Some(40.0),
                Some(60.0),
                None,
                vec![UsagePart::ExtraUsage],
            ),
            at(20),
        );
        read(
            &mut reads,
            subscription_reading(
                None,
                Some(65.0),
                Some(15.0),
                vec![FIVE_HOURS],
            ),
            at(30),
        );
        read(
            &mut reads,
            subscription_reading(
                None,
                None,
                None,
                vec![FIVE_HOURS, WEEKLY, UsagePart::ExtraUsage],
            ),
            at(40),
        );
        read(
            &mut reads,
            subscription_reading(
                Some(55.0),
                Some(70.0),
                Some(18.0),
                Vec::new(),
            ),
            at(50),
        );
        reads
    }

    /// Review of PR #140, point 5: one account through seven readings.
    /// Each row is taken on its own; no reading held every number before
    /// step 5. The notifications of step 6 are checked by
    /// `real_failures::tests::the_review_sequence_tells_numbers_not_found_once`.
    #[test]
    fn the_review_sequence_of_one_account() {
        let mut reads = AccountReads::default();
        let mut steps = Vec::new();

        read(
            &mut reads,
            subscription_reading(Some(30.0), None, Some(10.0), vec![WEEKLY]),
            at(10),
        );
        steps.push(rows(&reads));
        read(
            &mut reads,
            subscription_reading(
                Some(40.0),
                Some(60.0),
                None,
                vec![UsagePart::ExtraUsage],
            ),
            at(20),
        );
        steps.push(rows(&reads));
        read(
            &mut reads,
            subscription_reading(
                None,
                Some(65.0),
                Some(15.0),
                vec![FIVE_HOURS],
            ),
            at(30),
        );
        steps.push(rows(&reads));
        read(
            &mut reads,
            subscription_reading(
                None,
                None,
                None,
                vec![FIVE_HOURS, WEEKLY, UsagePart::ExtraUsage],
            ),
            at(40),
        );
        steps.push(rows(&reads));
        read(
            &mut reads,
            subscription_reading(
                Some(55.0),
                Some(70.0),
                Some(18.0),
                Vec::new(),
            ),
            at(50),
        );
        steps.push(rows(&reads));
        read(
            &mut reads,
            subscription_reading(None, None, None, Vec::new()),
            at(60),
        );
        steps.push(rows(&reads));
        let emptied = reads
            .of(&chatgpt_login())
            .map(|read| read.readings().is_empty());
        read(
            &mut reads,
            subscription_reading(
                Some(60.0),
                Some(75.0),
                Some(20.0),
                Vec::new(),
            ),
            at(70),
        );
        steps.push(rows(&reads));

        assert_eq!(
            steps,
            [
                [
                    current("30%"),
                    Some(Row::NotRetrieved),
                    current(&dollars(10.0))
                ],
                [
                    current("40%"),
                    current("60%"),
                    stale(&dollars(10.0), at(10))
                ],
                [
                    stale("40%", at(20)),
                    current("65%"),
                    current(&dollars(15.0))
                ],
                [
                    stale("40%", at(20)),
                    stale("65%", at(30)),
                    stale(&dollars(15.0), at(30))
                ],
                [current("55%"), current("70%"), current(&dollars(18.0))],
                [None, None, None],
                [current("60%"), current("75%"), current(&dollars(20.0))],
            ]
        );
        assert_eq!(emptied, Some(true));
    }

    /// Review of PR #140, point 5, a branch from step 5: a failed read
    /// keeps the three values, stale, with the time of step 5, and says
    /// why.
    #[test]
    fn a_failed_read_after_step_five_keeps_the_three_values_stale() {
        let mut reads = through_step_five();

        let down = SourceError::Network(String::from("down"));
        read(&mut reads, Err(down.clone()), at(60));

        assert_eq!(
            rows(&reads),
            [
                stale("55%", at(50)),
                stale("70%", at(50)),
                stale(&dollars(18.0), at(50))
            ]
        );
        let login = reads.of(&chatgpt_login());
        assert_eq!(login.and_then(AccountRead::failure), Some(&down));
    }

    /// Review of PR #140, point 5, a branch from step 5: a read while
    /// Agents mode was away that was deferred changes nothing, not even
    /// the time of the latest read, and waits for the read on screen.
    #[test]
    fn a_deferred_read_after_step_five_changes_nothing() {
        let mut reads = through_step_five();
        let before = reads.of(&chatgpt_login()).cloned();

        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        reads.apply(loaded(chatgpt_login(), deferred(), at(60)));

        let after = reads.of(&chatgpt_login()).expect("the login was read");
        assert_eq!(
            rows(&reads),
            [current("55%"), current("70%"), current(&dollars(18.0))]
        );
        assert_eq!(
            Some(after.readings()),
            before.as_ref().map(AccountRead::readings)
        );
        assert_eq!(after.reads().read_at(), Some(at(50)));
        assert!(after.waits_for_programs());
        let waits = reads.start(vec![chatgpt_login()], Which::Waiting, true);
        assert_eq!(waits, [chatgpt_login()]);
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
        let money_left = read
            .readings()
            .money_left()
            .map(|left| row_of(left, |left| format!("{}", left.value())));

        assert_eq!(money_left, Some(Row::Stale(String::from("110"), at(10))));
        assert_eq!(read.failure(), Some(&crate::testing::refused_key_need()));
        assert!(read.need().is_some(), "the part asks for the key");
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

    /// Review of PR #140, point 1: the account read is replaced while its
    /// read is on its way, such as by another login: the late answer of
    /// the one before is dropped, and the new login inherits no number.
    #[test]
    fn an_account_switch_during_a_read_drops_its_late_answer() {
        let mut reads = AccountReads::default();
        let other = crate::testing::claude_login();
        let _ = reads.start(vec![chatgpt_login()], Which::Every, true);

        let started = reads.start(vec![other.clone()], Which::Every, true);
        reads.apply(loaded(
            chatgpt_login(),
            Ok(limits_usage(five_hour_limits(42.0))),
            at(10),
        ));

        assert_eq!(started, std::slice::from_ref(&other));
        assert_eq!(reads.of(&chatgpt_login()), None);
        let new = reads.of(&other).expect("the new login is read");
        assert!(new.readings().is_empty());
        assert!(new.is_reading());
    }

    #[test]
    fn the_limits_of_a_login_stay_stale_when_a_later_read_fails() {
        let mut reads = AccountReads::default();
        read(&mut reads, Ok(limits_usage(five_hour_limits(42.0))), at(10));
        read(&mut reads, Err(crate::testing::login_expired()), at(20));

        let login = reads.of(&chatgpt_login()).expect("the login was read");
        assert!(login.need().is_some(), "the expired login asks the user");
        assert_eq!(rows(&reads)[0], stale("42%", at(10)));
    }

    /// No part that reads the account has no numbers to draw, and a key
    /// has no windows.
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

        let unread = reads.of(&chatgpt_login()).expect("the login was read");
        let key = reads.of(&tealcloud()).expect("the key was read");

        assert!(!unread.has_reader());
        assert!(unread.readings().is_empty());
        assert!(key.readings().windows().is_empty());
    }

    /// Only a deferral waits for the agent's program: a read away that
    /// failed for another reason, such as one that stopped, is a failure.
    #[test]
    fn only_a_deferred_read_without_programs_waits_for_them() {
        let mut reads = AccountReads::default();
        let now = at(10_000);
        let wanted = || vec![chatgpt_login()];
        let stopped =
            || Err(SourceError::NotAvailable(Unavailable::ReadStopped));

        let _ = reads.start(wanted(), Which::Every, false);
        reads.apply(loaded(chatgpt_login(), deferred(), now));
        let waits = reads.start(wanted(), Which::Stale(now), true);
        reads.apply(loaded(chatgpt_login(), stopped(), now));
        let _ = reads.start(wanted(), Which::Every, false);
        reads.apply(loaded(chatgpt_login(), stopped(), now));
        let tried = reads.start(wanted(), Which::Waiting, true);

        assert_eq!(waits, [chatgpt_login()]);
        assert!(tried.is_empty(), "a failure is no deferral");
    }

    /// A genuine empty answer away is the answer, not a deferral: under
    /// the v1 contract a part that could not read fails (Decision 19).
    #[test]
    fn a_genuine_empty_answer_without_programs_does_not_wait() {
        let mut reads = AccountReads::default();
        let nothing = AccountUsage::Balance(Balance::new(None, None));

        let _ = reads.start(vec![tealcloud()], Which::Every, false);
        reads.apply(loaded(tealcloud(), Ok(nothing), at(10)));
        let tried = reads.start(vec![tealcloud()], Which::Waiting, true);

        assert!(tried.is_empty());
    }

    /// Decision 19 of spec 2026-11-16-agents-mode: a reading of only the
    /// parts the part could not read is a reading, not the empty answer:
    /// its rows could not be retrieved, and it waits for no program.
    #[test]
    fn a_reading_of_only_missing_parts_is_kept_with_its_parts() {
        let mut reads = AccountReads::default();

        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        reads.apply(loaded(
            chatgpt_login(),
            subscription_reading(None, None, None, vec![FIVE_HOURS]),
            at(10),
        ));
        let waits = reads.start(vec![chatgpt_login()], Which::Waiting, true);

        assert!(waits.is_empty(), "the reading needed no program");
        assert_eq!(rows(&reads), [Some(Row::NotRetrieved), None, None]);
    }

    /// The regression of PR #131: a read while Agents mode is away may
    /// not start the agent's program. Its deferral keeps the numbers as
    /// they are, current, and the account waits for the program.
    #[test]
    fn a_deferred_read_keeps_the_numbers_as_they_are() {
        let mut reads = AccountReads::default();
        let wanted = || vec![chatgpt_login(), tealcloud()];

        let _ = reads.start(wanted(), Which::Every, true);
        reads.apply(loaded(
            chatgpt_login(),
            Ok(limits_usage(five_hour_limits(42.0))),
            at(10),
        ));
        reads.apply(loaded(tealcloud(), Ok(left(110.0)), at(10)));
        let _ = reads.start(wanted(), Which::Every, false);
        reads.apply(loaded(chatgpt_login(), deferred(), at(20)));
        reads.apply(loaded(tealcloud(), deferred(), at(20)));

        let login = reads.of(&chatgpt_login()).expect("the login was read");
        assert_eq!(rows(&reads)[0], current("42%"));
        assert_eq!(login.readings().read_at(), Some(at(10)));
        assert!(login.waits_for_programs());
        let key = reads.of(&tealcloud()).expect("the key was read");
        let money_left = key
            .readings()
            .money_left()
            .map(|left| row_of(left, |left| format!("{}", left.value())));
        assert_eq!(money_left, Some(Row::Current(String::from("110"))));
        assert!(key.waits_for_programs());
    }

    /// A genuine empty answer on screen is the answer: nothing waits, and
    /// the numbers are gone.
    #[test]
    fn a_genuine_empty_read_on_screen_is_the_answer() {
        let mut reads = AccountReads::default();
        read(&mut reads, Ok(limits_usage(five_hour_limits(42.0))), at(10));

        let _ = reads.start(vec![chatgpt_login()], Which::Every, true);
        let reading = reads.of(&chatgpt_login()).map(AccountRead::is_reading);
        reads.apply(loaded(chatgpt_login(), Ok(no_limits_usage()), at(20)));

        let read = reads.of(&chatgpt_login()).expect("the login was read");
        assert_eq!(reading, Some(true));
        assert!(!read.is_reading());
        assert!(read.may_start_programs());
        assert!(!read.waits_for_programs());
        assert!(read.has_reader());
        assert!(read.readings().is_empty());
    }

    /// Review of PR #140, point 4: a Refresh during an automatic read is
    /// one read after it; more presses add none, and a Refresh during the
    /// user's own read is that read.
    #[test]
    fn a_refresh_during_another_read_is_one_read_after_it() {
        let mut reads = AccountReads::default();
        let wanted = || vec![chatgpt_login()];
        let answer = || Ok(limits_usage(five_hour_limits(10.0)));

        let _ = reads.start(wanted(), Which::Every, true);
        let pressed = reads.start(wanted(), Which::Asked, true);
        let pressed_again = reads.start(wanted(), Which::Asked, true);
        reads.apply(loaded(chatgpt_login(), answer(), at(10)));
        let after = reads.start(wanted(), Which::Waiting, true);
        let during_own = reads.start(wanted(), Which::Asked, true);
        reads.apply(loaded(chatgpt_login(), answer(), at(20)));
        let after_own = reads.start(wanted(), Which::Waiting, true);

        assert!(pressed.is_empty() && pressed_again.is_empty());
        assert_eq!(after, [chatgpt_login()]);
        assert!(during_own.is_empty());
        assert!(after_own.is_empty(), "the clicks were one read");
    }

    /// A key given during a read: the answer of that read, with the key
    /// before, is dropped, and one read follows it; the account is never
    /// read twice at once.
    #[test]
    fn what_is_forgotten_during_a_read_is_read_once_after_it() {
        let mut reads = AccountReads::default();
        let _ = reads.start(vec![tealcloud()], Which::Every, true);

        reads.forget(&tealcloud());
        let during = reads.start(vec![tealcloud()], Which::Every, true);
        reads.apply(loaded(tealcloud(), Ok(left(1.0)), at(10)));
        let dropped = reads
            .of(&tealcloud())
            .map(|read| read.readings().is_empty());
        let after = reads.start(vec![tealcloud()], Which::Waiting, true);

        assert!(during.is_empty(), "a read is on its way");
        assert_eq!(dropped, Some(true));
        assert_eq!(after, [tealcloud()]);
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

    /// Review of PR #140, point 1, reworded in stage 2 to the rule of
    /// each metric: a balance that read the money left but named the
    /// money spent missing updates the money left and keeps the money
    /// spent, stale, with its time.
    #[test]
    fn a_partial_balance_updates_what_it_read_and_keeps_the_rest_stale() {
        let mut reads = AccountReads::default();
        let complete = Balance::new(Amount::new(110.0, "CNY"), None)
            .with_spent_this_month(Amount::new(6.0, "CNY"));
        let partial = Balance::new(Amount::new(105.0, "CNY"), None)
            .with_missing(vec![UsagePart::SpentThisMonth]);

        let _ = reads.start(vec![tealcloud()], Which::Every, true);
        reads.apply(loaded(
            tealcloud(),
            Ok(AccountUsage::Balance(complete)),
            at(10),
        ));
        let _ = reads.start(vec![tealcloud()], Which::Every, true);
        reads.apply(loaded(
            tealcloud(),
            Ok(AccountUsage::Balance(partial)),
            at(20),
        ));

        let readings =
            reads.of(&tealcloud()).expect("the key was read").readings();
        let money_left = readings
            .money_left()
            .map(|left| row_of(left, |left| format!("{}", left.value())));
        let spent = readings.spent_this_month().map(|spent| {
            row_of(spent, |spent| format!("{}", spent.amount().value()))
        });
        assert_eq!(money_left, Some(Row::Current(String::from("105"))));
        assert_eq!(spent, Some(Row::Stale(String::from("6"), at(10))));
    }

    /// Review of PR #140, point 1, reworded in stage 2 to the rule of
    /// each metric: limits that name the weekly window missing update the
    /// five-hour one and keep the weekly one, stale, with its time.
    #[test]
    fn limits_missing_a_window_update_the_others_and_keep_it_stale() {
        let mut reads = AccountReads::default();
        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        reads.apply(loaded(
            chatgpt_login(),
            subscription_reading(Some(42.0), Some(10.0), None, Vec::new()),
            at(10),
        ));
        let _ = reads.start(vec![chatgpt_login()], Which::Every, false);
        reads.apply(loaded(
            chatgpt_login(),
            subscription_reading(Some(50.0), None, None, vec![WEEKLY]),
            at(20),
        ));

        assert_eq!(rows(&reads), [current("50%"), stale("10%", at(10)), None]);
    }

    /// Review of PR #140, point 2, reworded in stage 2: under the v1
    /// contract a part that found no way that works fails instead of
    /// answering nothing (Decision 19), so the last limits stay, stale
    /// with their time, in place of "Numbers not found".
    #[test]
    fn a_failed_read_on_screen_keeps_the_last_limits_stale() {
        let mut reads = AccountReads::default();
        read(&mut reads, Ok(limits_usage(five_hour_limits(42.0))), at(10));
        let down = SourceError::Network(String::from("no way that works"));
        read(&mut reads, Err(down), at(20));

        assert_eq!(rows(&reads)[0], stale("42%", at(10)));
    }

    /// Review of PR #140, points 1 and 4, and the owner's choice of
    /// 2026-12-14: a bill read that fails keeps the last good bill, shown
    /// stale, as every other kind does (spec Decision 5).
    #[test]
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
        assert!(kept.is_some_and(AccountBill::is_stale));
    }
}
