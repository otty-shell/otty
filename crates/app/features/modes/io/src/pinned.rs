//! The pinned modes, kept in OTTY's state database (`otty-app-state`): read
//! once at start and written in the background after each pin or unpin. The
//! binary opens the store once and gives it to every call.

use std::sync::Arc;

use iced::Task;
use otty_app_domain::mode::Mode;
use otty_app_i18n::{self as i18n, Key};
use otty_app_modes::{DEFAULT_PINNED, ModesIntent};
use otty_app_state::{StateError, Store};

/// Read the pinned modes from `store` at start, in their order, with the
/// text that tells the user when they could not be read. Never saved is
/// the first start, which pins the defaults. The pin rules are applied by
/// the modes feature.
///
/// # Examples
///
/// ```
/// use otty_app_state::Store;
///
/// let (pinned, problem) =
///     otty_app_modes_io::load_at_start(&Store::in_memory());
///
/// assert_eq!(pinned, otty_app_modes::DEFAULT_PINNED);
/// assert!(problem.is_none());
/// ```
pub fn load_at_start(store: &Store) -> (Vec<Mode>, Option<String>) {
    pinned_at_start(store.read_pinned_modes())
}

/// Save `pinned` in `store` in the background. The answer comes back as
/// [`ModesIntent::PinnedSaved`] or [`ModesIntent::PinnedSaveFailed`]; a
/// failed save is logged here.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use otty_app_domain::mode::Mode;
/// use otty_app_state::Store;
///
/// let save = otty_app_modes_io::save(
///     &Arc::new(Store::in_memory()),
///     vec![Mode::Containers],
/// );
///
/// assert_eq!(save.units(), 1);
/// ```
pub fn save(store: &Arc<Store>, pinned: Vec<Mode>) -> Task<ModesIntent> {
    let store = Arc::clone(store);

    Task::perform(
        async move { store.write_pinned_modes(&pinned) },
        pinned_saved,
    )
}

/// What the read at start gives: the pinned modes of `read`, the defaults
/// when they were never saved, or the defaults and the text that tells the
/// user when the read failed.
fn pinned_at_start(
    read: Result<Option<Vec<Mode>>, StateError>,
) -> (Vec<Mode>, Option<String>) {
    match read {
        Ok(Some(pinned)) => (pinned, None),
        Ok(None) => (DEFAULT_PINNED.to_vec(), None),
        Err(err) => {
            log::warn!(
                "reading the pinned modes failed: {err}; using the defaults"
            );
            let problem = i18n::with_error(
                Key::TplPinnedModesReadFailed,
                &format!("{err}"),
            );
            (DEFAULT_PINNED.to_vec(), Some(problem))
        },
    }
}

/// What a finished save of the pinned modes tells the modes feature; a
/// failed one is logged here.
fn pinned_saved(result: Result<(), StateError>) -> ModesIntent {
    match result {
        Ok(()) => ModesIntent::PinnedSaved,
        Err(err) => {
            log::warn!("saving the pinned modes failed: {err}");
            ModesIntent::PinnedSaveFailed(format!("{err}"))
        },
    }
}

#[cfg(test)]
mod tests {
    use otty_app_testing::task::task_outputs;

    use super::*;

    /// Never saved is the first start: the defaults, and nothing to tell.
    #[test]
    fn at_start_never_saved_gives_the_defaults_and_tells_nothing() {
        let (pinned, problem) = load_at_start(&Store::in_memory());

        assert_eq!(pinned, vec![Mode::Containers, Mode::Agents]);
        assert!(problem.is_none());
    }

    /// A read that fails gives the default pinned modes, and the user is
    /// told: the next pin or unpin writes over what is saved.
    #[test]
    fn at_start_a_failed_read_gives_the_defaults_and_a_problem() {
        let failed = Err(StateError::Damaged(String::from("page 3")));

        let (pinned, problem) = pinned_at_start(failed);

        let reason = format!("{}", StateError::Damaged(String::from("page 3")));
        let expected = i18n::with_error(Key::TplPinnedModesReadFailed, &reason);
        assert_eq!(pinned, DEFAULT_PINNED.to_vec());
        assert_eq!(problem.as_deref(), Some(expected.as_str()));
    }

    /// The saved modes are read back at the next start; every mode
    /// unpinned stays unpinned.
    #[test]
    fn saved_pinned_modes_load_back() {
        for pinned in [vec![Mode::Plugins, Mode::Containers], Vec::new()] {
            let store = Arc::new(Store::in_memory());

            let saved = task_outputs(save(&store, pinned.clone()));
            let (loaded, problem) = load_at_start(&store);

            assert!(matches!(saved.as_slice(), [ModesIntent::PinnedSaved]));
            assert_eq!(loaded, pinned);
            assert!(problem.is_none());
        }
    }

    #[test]
    fn a_failed_save_reaches_the_feature_with_its_reason() {
        let reason = format!("{}", StateError::ReadOnly);

        assert!(matches!(
            pinned_saved(Err(StateError::ReadOnly)),
            ModesIntent::PinnedSaveFailed(message) if message == reason
        ));
    }
}
