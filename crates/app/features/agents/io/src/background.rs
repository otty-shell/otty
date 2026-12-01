//! The reads and writes of Agents mode run on a thread of their own
//! (`otty-app-background`), so a slow disk, server or shell never holds up
//! the window. A read that stopped before it answered gives what is here.

use otty_agents::{SourceError, SourceFailure, SourceId, Unavailable};

/// Why a read that stopped before it answered gave nothing.
pub(crate) fn read_stopped() -> SourceError {
    SourceError::NotAvailable(Unavailable::ReadStopped)
}

/// What a read from `sources` that stopped before it answered gives: each
/// of them failed because the read stopped, so what was read before stays
/// and the user sees why.
pub(crate) fn failed_because_stopped(
    sources: &[SourceId],
) -> Vec<SourceFailure> {
    sources
        .iter()
        .map(|source| SourceFailure::new(*source, read_stopped()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_source_fails_because_the_read_stopped() {
        let failures = failed_because_stopped(&[
            SourceId::LiteLlmPrices,
            SourceId::KeptPrices,
        ]);

        assert_eq!(
            failures,
            [
                SourceFailure::new(SourceId::LiteLlmPrices, read_stopped()),
                SourceFailure::new(SourceId::KeptPrices, read_stopped()),
            ]
        );
    }
}
