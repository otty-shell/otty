use otty_app_i18n::{self as i18n, Key};
use thiserror::Error;

/// Why a name typed for a launch or a folder can not be used in its folder.
#[derive(Debug, Error)]
pub(crate) enum TitleError {
    #[error("{}", i18n::t(Key::ErrTitleEmpty))]
    TitleEmpty,
    #[error("{}", i18n::t(Key::ErrTitleDuplicate))]
    TitleDuplicate,
}

/// Errors emitted by quick launch wizard validation.
#[derive(Debug, Error)]
pub(crate) enum QuickLaunchWizardError {
    #[error("{}", i18n::t(Key::ErrTitleRequired))]
    TitleRequired,
    #[error("{}", i18n::t(Key::ErrProgramRequired))]
    ProgramRequired,
    #[error("{}", i18n::t(Key::ErrHostRequired))]
    HostRequired,
    #[error("{}", i18n::t(Key::ErrInvalidPort))]
    InvalidPort,
    #[error("{}", i18n::t(Key::ErrMissingCustomDraft))]
    MissingCustomDraft,
    #[error("{}", i18n::t(Key::ErrMissingSshDraft))]
    MissingSshDraft,
}

/// Why the saved launches could not be read at start, with the store's
/// reason; the tree starts empty then. `otty-app-quick-launch-io` gives
/// it, and its text is built when it is shown: the saved settings applied
/// at start may change the language first.
///
/// # Example
///
/// ```
/// use otty_app_quick_launch::LaunchesReadFailed;
///
/// let problem = LaunchesReadFailed::new(String::from("disk full"));
///
/// assert!(problem.text().contains("disk full"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchesReadFailed {
    reason: String,
}

impl LaunchesReadFailed {
    /// The problem with the store's `reason`.
    pub fn new(reason: String) -> Self {
        Self { reason }
    }

    /// The text that tells the user, in the active language.
    pub fn text(&self) -> String {
        i18n::with_error(Key::TplLaunchesReadFailed, &self.reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 5: the read at start tells the user its problem in the
    /// language of the app, built here from the store's reason.
    #[test]
    fn a_failed_read_tells_the_reason_in_the_users_language() {
        let problem = LaunchesReadFailed::new(String::from("page 3"));

        assert_eq!(
            problem.text(),
            i18n::with_error(Key::TplLaunchesReadFailed, "page 3")
        );
    }
}
