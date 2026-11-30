//! How the work a dialog waits for goes: the profile dialog, the Rename
//! dialog and the key dialog stay open while their save of the agents
//! setup is on its way, close once the write that holds their change
//! answers, and show why when it failed; the Add account dialog waits the
//! same way while the folder of a new own login is made.

/// How the work a dialog waits for goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum WaitStatus {
    /// Nothing is on its way and nothing failed.
    #[default]
    Idle,
    /// The dialog waits for its work to end.
    Waiting,
    /// The dialog waits for the write of its change of the agents setup,
    /// the edit with this number
    /// ([`SavingLane`](crate::saving::SavingLane)).
    Saving(u64),
    /// The work failed, or could not start, with why, ready to show.
    Failed(String),
}

impl WaitStatus {
    /// Whether the dialog waits for its work to end.
    pub(crate) fn is_waiting(&self) -> bool {
        matches!(self, Self::Waiting | Self::Saving(_))
    }

    /// Whether the dialog waits for the write of its change and the
    /// write that answered, of the edits up to `written`, held it.
    pub(crate) fn is_answered_by(&self, written: u64) -> bool {
        matches!(self, Self::Saving(edit) if *edit <= written)
    }

    /// Why the work failed, ready to show.
    pub(crate) fn error(&self) -> Option<&str> {
        match self {
            Self::Failed(text) => Some(text),
            _ => None,
        }
    }

    /// Wait for the work; an earlier failure no longer shows.
    pub(crate) fn start(&mut self) {
        *self = Self::Waiting;
    }

    /// Wait for the write of the change of the agents setup numbered
    /// `edit`; an earlier failure no longer shows.
    pub(crate) fn start_save(&mut self, edit: u64) {
        *self = Self::Saving(edit);
    }

    /// Show `text` as why the work failed, and let the dialog try again.
    pub(crate) fn fail(&mut self, text: String) {
        *self = Self::Failed(text);
    }

    /// The user changed what the dialog does: an earlier failure no
    /// longer shows, and work on its way still waits.
    pub(crate) fn forget_failure(&mut self) {
        if let Self::Failed(_) = self {
            *self = Self::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_shows_until_the_next_save_or_a_change() {
        let mut status = WaitStatus::default();

        status.start();
        let waiting = status.is_waiting();
        status.fail(String::from("disk full"));
        let error = status.error().map(String::from);
        status.forget_failure();

        assert!(waiting);
        assert_eq!(error.as_deref(), Some("disk full"));
        assert_eq!(status, WaitStatus::Idle);
    }

    #[test]
    fn a_save_is_answered_by_a_write_that_held_its_edit() {
        let status = WaitStatus::Saving(2);

        assert!(status.is_waiting());
        assert!(!status.is_answered_by(1));
        assert!(status.is_answered_by(2));
        assert!(!WaitStatus::Waiting.is_answered_by(2));
    }

    #[test]
    fn a_change_while_waiting_still_waits() {
        let mut status = WaitStatus::Waiting;

        status.forget_failure();

        assert!(status.is_waiting());
        assert_eq!(status.error(), None);
    }
}
