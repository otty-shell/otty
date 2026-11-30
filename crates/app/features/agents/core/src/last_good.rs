//! The last good answer of something read again and again, by the rules
//! of spec Decision 5: an answer takes the place of the one before and of
//! the failure before it; a failed read keeps the last good answer with
//! its time and says why. The tokens of a profile, the usage of an account
//! and the limits of a subscription keep their answers this way. A read
//! may also find that nothing reads it, such as an agent that can not
//! count tokens: the mode then draws nothing of it.

use std::time::SystemTime;

/// The last good answer, with when it was read, why the latest read
/// failed when it did, and whether anything reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LastGood<T, F> {
    answer: Option<(T, SystemTime)>,
    failure: Option<F>,
    has_reader: bool,
}

impl<T, F> LastGood<T, F> {
    /// The last good answer and when it was read; it stays when a later
    /// read fails.
    pub(crate) fn answer(&self) -> Option<(&T, SystemTime)> {
        self.answer
            .as_ref()
            .map(|(answer, read_at)| (answer, *read_at))
    }

    /// Why the latest read failed, when it did.
    pub(crate) fn failure(&self) -> Option<&F> {
        self.failure.as_ref()
    }

    /// Whether anything reads it. `false` once a read found that nothing
    /// does: the mode then draws nothing of it.
    pub(crate) fn has_reader(&self) -> bool {
        self.has_reader
    }

    /// What a block of the dashboard draws of it: nothing before any read
    /// ended, why the reads failed while none gave an answer, or the last
    /// good answer with why the latest read failed when it did.
    pub(crate) fn kept(&self) -> KeptAnswer<'_, T, F> {
        match (&self.answer, &self.failure) {
            (Some((value, read_at)), failure) => KeptAnswer::Answer {
                value,
                read_at: *read_at,
                failure: failure.as_ref(),
            },
            (None, Some(failure)) => KeptAnswer::OnlyFailure(failure),
            (None, None) => KeptAnswer::Nothing,
        }
    }

    /// Take `answer`, read at `read_at`, in place of the last good one;
    /// the failure before it no longer shows.
    pub(crate) fn answered(&mut self, answer: T, read_at: SystemTime) {
        self.answer = Some((answer, read_at));
        self.failure = None;
        self.has_reader = true;
    }

    /// Take `failure` as why the latest read failed; the last good answer
    /// stays.
    pub(crate) fn failed(&mut self, failure: F) {
        self.failure = Some(failure);
        self.has_reader = true;
    }

    /// The latest read found that nothing reads it: the failure before
    /// no longer shows, and the last good answer stays.
    pub(crate) fn found_no_reader(&mut self) {
        self.failure = None;
        self.has_reader = false;
    }
}

impl<T, F> Default for LastGood<T, F> {
    /// Nothing read yet, of something that may be read.
    fn default() -> Self {
        Self {
            answer: None,
            failure: None,
            has_reader: true,
        }
    }
}

/// What a block draws of one kind read again and again: nothing, why the
/// reads failed while none gave an answer, or the last good answer,
/// greyed with why the latest read failed when it did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum KeptAnswer<'a, T, F> {
    /// Nothing to draw: no read ended yet.
    Nothing,
    /// No read gave an answer; the latest failed for this reason.
    OnlyFailure(&'a F),
    /// The last good answer and when it was read, with why the latest
    /// read failed when it did: the answer is then drawn greyed.
    Answer {
        value: &'a T,
        read_at: SystemTime,
        failure: Option<&'a F>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::at;

    #[test]
    fn a_failure_keeps_the_last_good_answer_and_the_next_answer_clears_it() {
        let mut last_good = LastGood::<u32, &str>::default();

        last_good.answered(1, at(10));
        last_good.failed("down");
        let kept = last_good
            .answer()
            .map(|(answer, read_at)| (*answer, read_at));
        let failure = last_good.failure().copied();
        last_good.answered(2, at(30));

        assert_eq!(kept, Some((1, at(10))));
        assert_eq!(failure, Some("down"));
        assert_eq!(last_good.answer(), Some((&2, at(30))));
        assert_eq!(last_good.failure(), None);
    }

    #[test]
    fn a_block_draws_nothing_the_failure_alone_or_the_kept_answer() {
        let mut last_good = LastGood::<u32, &str>::default();

        assert_eq!(last_good.kept(), KeptAnswer::Nothing);
        last_good.failed("down");
        assert_eq!(last_good.kept(), KeptAnswer::OnlyFailure(&"down"));
        last_good.answered(42, at(10));
        last_good.failed("down again");
        assert_eq!(
            last_good.kept(),
            KeptAnswer::Answer {
                value: &42,
                read_at: at(10),
                failure: Some(&"down again"),
            }
        );
    }

    #[test]
    fn nothing_to_read_forgets_the_failure_and_keeps_the_answer() {
        let mut last_good = LastGood::<u32, &str>::default();
        let had_reader = last_good.has_reader();

        last_good.answered(1, at(10));
        last_good.failed("down");
        last_good.found_no_reader();

        assert!(had_reader, "something may read it before any read");
        assert!(!last_good.has_reader());
        assert_eq!(last_good.answer(), Some((&1, at(10))));
        assert_eq!(last_good.failure(), None);
    }

    #[test]
    fn an_answer_or_a_failure_after_no_reader_has_a_reader_again() {
        let mut answered = LastGood::<u32, &str>::default();
        let mut failed = LastGood::<u32, &str>::default();

        answered.found_no_reader();
        answered.answered(1, at(10));
        failed.found_no_reader();
        failed.failed("down");

        assert!(answered.has_reader());
        assert!(failed.has_reader());
    }
}
