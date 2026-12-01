use otty_app_domain::mode::Mode;
use otty_app_i18n::{self as i18n, Key};

/// Why the pinned modes could not be read at start, with the store's
/// reason; the defaults are pinned then. `otty-app-modes-io` gives it, and
/// its text is built when it is shown: the saved settings applied at start
/// may change the language first.
///
/// # Example
///
/// ```
/// use otty_app_modes::PinnedModesReadFailed;
///
/// let problem = PinnedModesReadFailed::new(String::from("disk full"));
///
/// assert!(problem.text().contains("disk full"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedModesReadFailed {
    reason: String,
}

impl PinnedModesReadFailed {
    /// The problem with the store's `reason`.
    pub fn new(reason: String) -> Self {
        Self { reason }
    }

    /// The text that tells the user, in the active language.
    pub fn text(&self) -> String {
        i18n::with_error(Key::TplPinnedModesReadFailed, &self.reason)
    }
}

/// Most modes that can be pinned besides Terminal (spec Decision 2).
pub(crate) const MAX_PINNED: usize = 4;

/// Modes pinned on first start and whenever the saved ones cannot be read.
pub const DEFAULT_PINNED: [Mode; 2] = [Mode::Containers, Mode::Agents];

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 5: the read at start tells the user its problem in the
    /// language of the app, built here from the store's reason.
    #[test]
    fn a_failed_read_tells_the_reason_in_the_users_language() {
        let problem = PinnedModesReadFailed::new(String::from("page 3"));

        assert_eq!(
            problem.text(),
            i18n::with_error(Key::TplPinnedModesReadFailed, "page 3")
        );
    }
}
