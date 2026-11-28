//! The walk over the sources of one kind of data (spec Decision 5).
//!
//! The sources are tried best first and the first one that answers wins.
//! Any failure moves on to the next source, and every failure is kept, so
//! the app can tell why no source answered.

use crate::error::SourceError;
use crate::source_id::SourceId;

/// The answer of the first source that answered.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer<T> {
    value: T,
    source: SourceId,
    earlier_failures: Vec<SourceFailure>,
}

impl<T> Answer<T> {
    /// What the source answered.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// The id of the source that answered.
    pub fn source(&self) -> SourceId {
        self.source
    }

    /// The failures of the sources tried before this one, in order. Empty
    /// when the best source answered.
    pub fn earlier_failures(&self) -> &[SourceFailure] {
        &self.earlier_failures
    }

    /// The answer without the source and the failures.
    pub fn into_value(self) -> T {
        self.value
    }

    /// The answer `value` of the source `source`, the first one asked.
    pub(crate) fn first(value: T, source: SourceId) -> Self {
        Self {
            value,
            source,
            earlier_failures: Vec::new(),
        }
    }
}

/// A source that gave no answer, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFailure {
    source: SourceId,
    error: SourceError,
}

impl SourceFailure {
    /// The id of the source.
    pub fn source(&self) -> SourceId {
        self.source
    }

    /// Why it gave no answer.
    pub fn error(&self) -> &SourceError {
        &self.error
    }

    /// The failure of the source `source` with `error`, for a read that
    /// ended before the walk asked the source, such as a read whose thread
    /// stopped.
    ///
    /// ```
    /// use otty_agents::{SourceError, SourceFailure, SourceId, Unavailable};
    ///
    /// let stopped = SourceError::NotAvailable(Unavailable::ReadStopped);
    /// let failure = SourceFailure::new(SourceId::AgentPart, stopped.clone());
    ///
    /// assert_eq!(failure.source(), SourceId::AgentPart);
    /// assert_eq!(failure.error(), &stopped);
    /// ```
    pub fn new(source: SourceId, error: SourceError) -> Self {
        Self { source, error }
    }
}

/// Takes the attempts in order until one answers: the walk of the prices
/// of a [`PriceSource`](crate::PriceSource), from the LiteLLM price table,
/// then from its kept copy.
///
/// `attempts` is lazy: a source is asked only when its attempt is taken, so
/// the sources after the one that answered are never asked.
pub(crate) fn walk<T>(
    attempts: impl Iterator<Item = (SourceId, Result<T, SourceError>)>,
) -> Result<Answer<T>, Vec<SourceFailure>> {
    let mut failures = Vec::new();

    for (source, result) in attempts {
        match result {
            Ok(value) => {
                return Ok(Answer {
                    value,
                    source,
                    earlier_failures: failures,
                });
            },
            Err(error) => failures.push(SourceFailure { source, error }),
        }
    }

    Err(failures)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Unexpected;

    #[test]
    fn the_first_attempt_answers_and_the_rest_are_not_taken() {
        let mut taken = Vec::new();
        let attempts = [SourceId::LiteLlmPrices, SourceId::KeptPrices]
            .into_iter()
            .map(|source| {
                taken.push(source);
                (source, Ok::<_, SourceError>(source))
            });

        let answer = walk(attempts).expect("the first answers");

        assert_eq!(answer.source(), SourceId::LiteLlmPrices);
        assert!(answer.earlier_failures().is_empty());
        assert_eq!(taken, [SourceId::LiteLlmPrices]);
    }

    #[test]
    fn the_second_attempt_answers_when_the_first_fails() {
        let attempts = [
            (
                SourceId::ProviderPart,
                Err(SourceError::NotAvailable(
                    crate::error::Unavailable::NoLogin,
                )),
            ),
            (SourceId::AgentPart, Ok(42)),
        ];

        let answer = walk(attempts.into_iter()).expect("the second answers");

        assert_eq!(answer.source(), SourceId::AgentPart);
        assert_eq!(answer.value(), &42);
        assert_eq!(answer.earlier_failures().len(), 1);
        assert_eq!(
            answer.earlier_failures()[0].source(),
            SourceId::ProviderPart
        );
        assert_eq!(
            answer.earlier_failures()[0].error(),
            &SourceError::NotAvailable(crate::error::Unavailable::NoLogin)
        );
    }

    #[test]
    fn every_failure_is_returned_when_no_attempt_answers() {
        let network = SourceError::Network(String::from("timed out"));
        let unexpected =
            SourceError::UnexpectedAnswer(Unexpected::NotJsonObject);
        let attempts: [(SourceId, Result<u8, SourceError>); 2] = [
            (SourceId::LiteLlmPrices, Err(network.clone())),
            (SourceId::KeptPrices, Err(unexpected.clone())),
        ];

        let failures =
            walk(attempts.into_iter()).expect_err("no attempt answers");

        let reasons: Vec<_> = failures
            .iter()
            .map(|failure| (failure.source(), failure.error()))
            .collect();
        assert_eq!(
            reasons,
            [
                (SourceId::LiteLlmPrices, &network),
                (SourceId::KeptPrices, &unexpected)
            ]
        );
    }
}
