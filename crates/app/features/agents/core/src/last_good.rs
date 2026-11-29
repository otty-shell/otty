//! The last good answer of something read again and again, by the rules
//! of spec Decision 5: an answer takes the place of the one before and of
//! the failure before it; a failed read keeps the last good answer with
//! its time and says why. The tokens of a profile, the usage of an account
//! and the limits of a subscription keep their answers this way.

use std::time::SystemTime;

/// The last good answer, with when it was read, and why the latest read
/// failed when it did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LastGood<T, F> {
    answer: Option<(T, SystemTime)>,
    failure: Option<F>,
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

    /// Take `answer`, read at `read_at`, in place of the last good one;
    /// the failure before it no longer shows.
    pub(crate) fn answered(&mut self, answer: T, read_at: SystemTime) {
        self.answer = Some((answer, read_at));
        self.failure = None;
    }

    /// Take `failure` as why the latest read failed; the last good answer
    /// stays.
    pub(crate) fn failed(&mut self, failure: F) {
        self.failure = Some(failure);
    }

    /// The latest read found that nothing reads it: the failure before
    /// no longer shows, and the last good answer stays.
    pub(crate) fn forget_failure(&mut self) {
        self.failure = None;
    }
}

impl<T, F> Default for LastGood<T, F> {
    /// Nothing read yet.
    fn default() -> Self {
        Self {
            answer: None,
            failure: None,
        }
    }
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
    fn nothing_to_read_forgets_the_failure_and_keeps_the_answer() {
        let mut last_good = LastGood::<u32, &str>::default();

        last_good.answered(1, at(10));
        last_good.failed("down");
        last_good.forget_failure();

        assert_eq!(last_good.answer(), Some((&1, at(10))));
        assert_eq!(last_good.failure(), None);
    }
}
