//! The writing end of the channel in the plugin process, shared by the
//! threads that answer: one message is written whole before the next, and
//! an answer that can not be sent is refused with why, so OTTY never
//! waits out a deadline for it.

use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use otty_plugin_types::Refusal;

use crate::frame::{MAX_FRAME, write_frame};
use crate::message::FromProcess;

/// Room left in a frame for the rest of an answer's message.
const ANSWER_ROOM: usize = 1024;

/// The channel to OTTY.
#[derive(Clone)]
pub(crate) struct Outbox {
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl Outbox {
    pub(crate) fn new(writer: Box<dyn Write + Send>) -> Self {
        Self {
            writer: Arc::new(Mutex::new(writer)),
        }
    }

    /// Writes `message`; a channel that closed only leaves a warning, as
    /// OTTY is gone or starts another process.
    pub(crate) fn send(&self, message: &FromProcess) {
        let mut writer =
            self.writer.lock().unwrap_or_else(PoisonError::into_inner);

        if let Err(error) = write_frame(&mut *writer, message) {
            log::warn!("the plugin process could not answer OTTY: {error}");
        }
    }

    /// Tells OTTY that the request `id` began now, so its deadline runs.
    pub(crate) fn began(&self, id: u64) {
        self.send(&FromProcess::Began { id });
    }

    /// Answers the request `id` with `answer`, a value of the request or
    /// why it has none.
    pub(crate) fn answer(
        &self,
        id: u64,
        answer: Result<serde_json::Value, Refusal>,
    ) {
        self.send(&answer_message(id, answer, MAX_FRAME as usize));
    }
}

/// The message that answers the request `id` with `answer`: a value whose
/// JSON is longer than `limit` allows is refused as too large.
pub(crate) fn answer_message(
    id: u64,
    answer: Result<serde_json::Value, Refusal>,
    limit: usize,
) -> FromProcess {
    let value = match answer {
        Ok(value) => value,
        Err(reason) => return FromProcess::Refused { id, reason },
    };

    let length = serde_json::to_vec(&value).map(|json| json.len());
    match length {
        Ok(length) if length + ANSWER_ROOM <= limit => {
            FromProcess::Answer { id, value }
        },
        Ok(length) => FromProcess::Refused {
            id,
            reason: Refusal::TooLarge(length),
        },
        Err(error) => FromProcess::Refused {
            id,
            reason: Refusal::Unwritable(error.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_fits_is_sent() {
        let message = answer_message(4, Ok(serde_json::json!("small")), 2048);

        assert_eq!(
            message,
            FromProcess::Answer {
                id: 4,
                value: serde_json::json!("small"),
            }
        );
    }

    /// An answer too large for a frame is refused at once, so the caller
    /// never waits out its deadline.
    #[test]
    fn an_answer_too_large_for_a_frame_is_refused_with_why() {
        let large = serde_json::json!("x".repeat(4096));

        let message = answer_message(4, Ok(large), 2048);

        let FromProcess::Refused { id, reason } = message else {
            panic!("refused");
        };
        assert_eq!(id, 4);
        assert!(matches!(reason, Refusal::TooLarge(_)), "{reason:?}");
    }

    #[test]
    fn a_reason_is_refused_as_it_is() {
        let message = answer_message(4, Err(Refusal::NotLoaded(2)), 2048);

        assert_eq!(
            message,
            FromProcess::Refused {
                id: 4,
                reason: Refusal::NotLoaded(2),
            }
        );
    }
}
