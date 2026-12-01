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

/// Why a launch can not run, found by the check before it runs in
/// `otty-app-quick-launch-io`. Its text is built here, in the user's
/// language, when the failure is told.
///
/// # Example
///
/// ```
/// use otty_app_quick_launch::LaunchError;
///
/// let error = LaunchError::ProgramNotFound(String::from("/opt/tool"));
///
/// assert!(error.to_string().contains("/opt/tool"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LaunchError {
    /// A custom command has no program.
    #[error("{}", i18n::t(Key::ErrProgramRequired))]
    ProgramRequired,
    /// An SSH command has no host.
    #[error("{}", i18n::t(Key::ErrHostRequired))]
    HostRequired,
    /// An SSH command uses port zero.
    #[error("{}", i18n::t(Key::ErrSshPortPositive))]
    SshPortNotPositive,
    /// An SSH connection attempt failed, with the reason of the session.
    #[error("{}", i18n::with_error(Key::TplSshConnectionFailed, .0))]
    SshConnectionFailed(String),
    /// A configured working directory does not exist.
    #[error("{}", i18n::filled(Key::TplWorkingDirectoryNotFound, &[("path", .0)]))]
    WorkingDirectoryNotFound(String),
    /// A configured working path is not a directory.
    #[error("{}", i18n::filled(Key::TplWorkingDirectoryNotDirectory, &[("path", .0)]))]
    WorkingDirectoryNotDirectory(String),
    /// A configured SSH identity file does not exist.
    #[error("{}", i18n::filled(Key::TplIdentityFileNotFound, &[("path", .0)]))]
    IdentityFileNotFound(String),
    /// A configured SSH identity path is not a file.
    #[error("{}", i18n::filled(Key::TplIdentityFileNotFile, &[("path", .0)]))]
    IdentityFileNotFile(String),
    /// A program name could not be resolved through `PATH`.
    #[error("{}", i18n::filled(Key::TplProgramNotFoundInPath, &[("program", .0)]))]
    ProgramNotFoundInPath(String),
    /// An explicit program path does not exist.
    #[error("{}", i18n::filled(Key::TplProgramNotFound, &[("program", .0)]))]
    ProgramNotFound(String),
    /// An explicit program path points to a directory.
    #[error("{}", i18n::filled(Key::TplProgramIsDirectory, &[("program", .0)]))]
    ProgramIsDirectory(String),
    /// An explicit program path is not executable.
    #[error("{}", i18n::filled(Key::TplProgramNotExecutable, &[("program", .0)]))]
    ProgramNotExecutable(String),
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

    /// Review 5: a launch that can not run tells why in the user's
    /// language, built here and not in the io crate that found it.
    #[test]
    fn a_launch_error_tells_its_reason_in_the_users_language() {
        let error =
            LaunchError::ProgramNotFoundInPath(String::from("no-such-tool"));

        assert_eq!(
            error.to_string(),
            i18n::filled(
                Key::TplProgramNotFoundInPath,
                &[("program", "no-such-tool")]
            )
        );
    }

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
