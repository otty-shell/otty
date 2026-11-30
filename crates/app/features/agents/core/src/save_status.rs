//! How the save of the saved profiles a dialog waits for goes: the profile
//! dialog, the Rename dialog and the key dialog stay open while their save
//! is on its way, close once it answers, and show why when it failed.

/// How the save of a dialog goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum SaveStatus {
    /// No save is on its way and none failed.
    #[default]
    Idle,
    /// The dialog waits for its save.
    Saving,
    /// The save failed, or could not start, with why, ready to show.
    Failed(String),
}

impl SaveStatus {
    /// Whether the dialog waits for its save.
    pub(crate) fn is_saving(&self) -> bool {
        matches!(self, Self::Saving)
    }

    /// Why the save failed, ready to show.
    pub(crate) fn error(&self) -> Option<&str> {
        match self {
            Self::Failed(text) => Some(text),
            _ => None,
        }
    }

    /// Wait for a save; an earlier failure no longer shows.
    pub(crate) fn start(&mut self) {
        *self = Self::Saving;
    }

    /// Show `text` as why the save failed, and let the dialog save again.
    pub(crate) fn fail(&mut self, text: String) {
        *self = Self::Failed(text);
    }

    /// The user changed what the dialog saves: an earlier failure no
    /// longer shows, and a save on its way still waits.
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
        let mut status = SaveStatus::default();

        status.start();
        let saving = status.is_saving();
        status.fail(String::from("disk full"));
        let error = status.error().map(String::from);
        status.forget_failure();

        assert!(saving);
        assert_eq!(error.as_deref(), Some("disk full"));
        assert_eq!(status, SaveStatus::Idle);
    }

    #[test]
    fn a_change_while_saving_still_waits() {
        let mut status = SaveStatus::Saving;

        status.forget_failure();

        assert!(status.is_saving());
        assert_eq!(status.error(), None);
    }
}
