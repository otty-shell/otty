//! What was read of the real bill of one organization (spec Decision 9).
//! The bill is the first source of the money of the organization: when its
//! latest read failed, the last bill stays, stale, with when it was read,
//! and the money shows why (spec Decision 5; owner, 2026-12-14).

use std::time::SystemTime;

use otty_agents::{Bill, SourceError};

use crate::freshness::ReadState;

/// The bill of one organization: the last bill read, with when, why the
/// latest read failed when it did, and the bookkeeping of its reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AccountBill {
    answer: Option<(Bill, SystemTime)>,
    failure: Option<SourceError>,
    reads: ReadState,
}

impl AccountBill {
    /// The last bill read; it stays, stale, when a later read fails
    /// (owner, 2026-12-14).
    pub(crate) fn answer(&self) -> Option<&Bill> {
        self.answer.as_ref().map(|(bill, _)| bill)
    }

    /// When the last bill was read.
    pub(crate) fn answered_at(&self) -> Option<SystemTime> {
        self.answer.as_ref().map(|(_, read_at)| *read_at)
    }

    /// Why the latest read failed, when it did.
    pub(crate) fn failure(&self) -> Option<&SourceError> {
        self.failure.as_ref()
    }

    /// Whether the bill shown is older: a later read failed.
    pub(crate) fn is_stale(&self) -> bool {
        self.answer.is_some() && self.failure.is_some()
    }

    /// Whether a read is on its way and when the latest one ended.
    pub(crate) fn reads(&self) -> &ReadState {
        &self.reads
    }

    /// Start a read; `false` when one is on its way.
    pub(crate) fn start_reading(&mut self) -> bool {
        self.reads.start()
    }

    /// Take the answer of a read that ended at `read_at`: a bill replaces
    /// the one before, a failure keeps it and says why.
    pub(crate) fn apply(
        &mut self,
        bill: Result<Bill, SourceError>,
        read_at: SystemTime,
    ) {
        self.reads.end_at(read_at);

        match bill {
            Ok(bill) => {
                self.answer = Some((bill, read_at));
                self.failure = None;
            },
            Err(failure) => self.failure = Some(failure),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{at, bill_of};

    /// Owner, 2026-12-14: a failed read keeps the last bill, stale, with
    /// when it was read, and says why; the next bill is current again.
    #[test]
    fn a_failed_read_keeps_the_last_bill_stale_and_says_why() {
        let mut bill = AccountBill::default();

        bill.apply(Ok(bill_of(1, 2)), at(10));
        bill.apply(Err(crate::testing::refused_key_need()), at(20));
        let failed = (
            bill.answer().cloned(),
            bill.answered_at(),
            bill.is_stale(),
            bill.failure().cloned(),
        );
        bill.apply(Ok(bill_of(3, 4)), at(30));

        assert_eq!(
            failed,
            (
                Some(bill_of(1, 2)),
                Some(at(10)),
                true,
                Some(crate::testing::refused_key_need())
            )
        );
        assert_eq!(bill.reads().read_at(), Some(at(30)));
        assert_eq!(bill.answer(), Some(&bill_of(3, 4)));
        assert!(!bill.is_stale());
    }

    #[test]
    fn nothing_is_known_before_the_first_read() {
        let bill = AccountBill::default();

        assert_eq!(bill.answer(), None);
        assert_eq!(bill.failure(), None);
        assert_eq!(bill.reads().read_at(), None);
    }
}
