//! The saved launches, kept in OTTY's state database (`otty-app-state`):
//! read once at start and written when the tree changes. Each finished
//! write comes back as a quick launch intent. The binary opens the store
//! once and gives it to every call.

use std::sync::Arc;

use iced::Task;
use otty_app_i18n::{self as i18n, Key};
use otty_app_quick_launch::{QuickLaunchFile, QuickLaunchIntent};
use otty_app_state::{StateError, Store};

/// Read the saved launches from `store` at start. Nothing saved is the
/// first start and gives an empty tree; a read that fails gives an empty
/// tree too, and the text that tells the user (the next change writes
/// over what is saved).
///
/// # Examples
///
/// ```
/// use otty_app_state::Store;
///
/// let (launches, problem) =
///     otty_app_quick_launch_io::load_at_start(&Store::in_memory());
///
/// assert_eq!(launches.launch_count(), 0);
/// assert!(problem.is_none());
/// ```
pub fn load_at_start(store: &Store) -> (QuickLaunchFile, Option<String>) {
    launches_at_start(store.read_quick_launches())
}

/// Save the launches `data` in `store` in the background; the answer comes
/// back as [`QuickLaunchIntent::PersistCompleted`] or
/// [`QuickLaunchIntent::PersistFailed`].
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
///
/// use otty_app_quick_launch::QuickLaunchFile;
/// use otty_app_state::Store;
///
/// let save = otty_app_quick_launch_io::save(
///     &Arc::new(Store::in_memory()),
///     QuickLaunchFile::default(),
/// );
///
/// assert_eq!(save.units(), 1);
/// ```
pub fn save(
    store: &Arc<Store>,
    data: QuickLaunchFile,
) -> Task<QuickLaunchIntent> {
    let store = Arc::clone(store);

    Task::perform(
        async move { store.write_quick_launches(&data) },
        save_finished,
    )
}

/// What the read at start gives: the launches of `read`, or an empty tree
/// and the text that tells the user.
fn launches_at_start(
    read: Result<QuickLaunchFile, StateError>,
) -> (QuickLaunchFile, Option<String>) {
    let error = match read {
        Ok(data) => return (data, None),
        Err(err) => format!("{err}"),
    };

    log::warn!("Failed to load quick launches, using defaults: {error}");
    let problem = i18n::with_error(Key::TplLaunchesReadFailed, &error);

    (QuickLaunchFile::default(), Some(problem))
}

fn save_finished(result: Result<(), StateError>) -> QuickLaunchIntent {
    match result {
        Ok(()) => QuickLaunchIntent::PersistCompleted,
        Err(err) => QuickLaunchIntent::PersistFailed(format!("{err}")),
    }
}

#[cfg(test)]
mod tests {
    use otty_app_testing::task::task_outputs;

    use super::*;

    /// A tree with one launch of `bash`.
    fn one_launch() -> QuickLaunchFile {
        serde_json::from_value(serde_json::json!({
            "version": 1,
            "root": {"title": "Root", "expanded": true, "children": [{
                "kind": "Command", "title": "Run",
                "spec": {"type": "Custom", "custom": {"program": "bash",
                    "args": [], "env": [], "working_directory": null}}
            }]}
        }))
        .expect("the launches should parse")
    }

    /// Nothing saved is the first start: an empty tree, nothing to tell.
    #[test]
    fn at_start_nothing_saved_gives_an_empty_tree_and_tells_nothing() {
        let (data, problem) = load_at_start(&Store::in_memory());

        assert_eq!(data.launch_count(), 0);
        assert!(problem.is_none());
    }

    /// A read that fails starts with an empty tree, and the user is told:
    /// the next edit writes over what is saved.
    #[test]
    fn at_start_a_failed_read_gives_an_empty_tree_and_a_problem() {
        let failed = Err(StateError::Damaged(String::from("page 3")));

        let (data, problem) = launches_at_start(failed);

        let reason = format!("{}", StateError::Damaged(String::from("page 3")));
        let expected = i18n::with_error(Key::TplLaunchesReadFailed, &reason);
        assert_eq!(data.launch_count(), 0);
        assert_eq!(problem.as_deref(), Some(expected.as_str()));
    }

    /// The saved launches are read back at the next start.
    #[test]
    fn saved_launches_are_read_back() {
        let store = Arc::new(Store::in_memory());

        let saved = task_outputs(save(&store, one_launch()));
        let (read, problem) = load_at_start(&store);

        assert!(matches!(
            saved.as_slice(),
            [QuickLaunchIntent::PersistCompleted]
        ));
        assert_eq!(read.launch_count(), 1);
        assert!(problem.is_none());
    }

    #[test]
    fn a_failed_save_reaches_the_feature_with_its_reason() {
        let reason = format!("{}", StateError::ReadOnly);

        assert!(matches!(
            save_finished(Err(StateError::ReadOnly)),
            QuickLaunchIntent::PersistFailed(message) if message == reason
        ));
    }
}
