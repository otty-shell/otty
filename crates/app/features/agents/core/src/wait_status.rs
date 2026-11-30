//! How the work a dialog waits for goes: the profile dialog, the Rename
//! dialog and the key dialog stay open while their save of the agents
//! setup is on its way, close once it answers, and show why when it
//! failed; the Add account dialog waits the same way while the folder of a
//! new own login is made.

/// How the work a dialog waits for goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum WaitStatus {
    /// Nothing is on its way and nothing failed.
    #[default]
    Idle,
    /// The dialog waits for its work to end.
    Waiting,
    /// The work failed, or could not start, with why, ready to show.
    Failed(String),
}

impl WaitStatus {
    /// Whether the dialog waits for its work to end.
    pub(crate) fn is_waiting(&self) -> bool {
        matches!(self, Self::Waiting)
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
    fn a_change_while_waiting_still_waits() {
        let mut status = WaitStatus::Waiting;

        status.forget_failure();

        assert!(status.is_waiting());
        assert_eq!(status.error(), None);
    }
}
