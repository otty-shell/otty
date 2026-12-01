//! The writes of Agents mode: the config folders of new profiles and what
//! the mode keeps in OTTY's state database. They touch files, so each runs
//! on a thread of its own; the feature sends one at a time. A config
//! folder is never deleted.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use otty_agents::CreateConfigDirError;
use otty_app_agents::{AgentsIntent, AgentsSetup, SaveError};
use otty_app_background::on_own_thread;
use otty_app_state::Store;

use crate::saved::write_saved;

/// Create the folders `create_dirs`, then save `saved` in `store`, in the
/// background. The answer comes back as [`AgentsIntent::ProfilesSaved`]
/// with why it failed, when it did.
///
/// # Example
///
/// ```
/// use std::sync::Arc;
///
/// use otty_app_agents::AgentsSetup;
/// use otty_app_state::Store;
///
/// let save = otty_app_agents_io::save_profiles(
///     &Arc::new(Store::in_memory()),
///     AgentsSetup::default(),
///     Vec::new(),
/// );
///
/// assert_eq!(save.units(), 1);
/// ```
pub fn save_profiles(
    store: &Arc<Store>,
    saved: AgentsSetup,
    create_dirs: Vec<PathBuf>,
) -> Task<AgentsIntent> {
    let store = Arc::clone(store);

    on_own_thread(
        String::from("saving the agent profiles"),
        move || save(&store, &saved, &create_dirs),
        || Err(SaveError::Stopped),
        AgentsIntent::ProfilesSaved,
    )
}

/// Create the folders of new profiles, if asked, and save the profiles.
/// When a folder can not be created, nothing is saved.
fn save(
    store: &Store,
    saved: &AgentsSetup,
    create_dirs: &[PathBuf],
) -> Result<(), SaveError> {
    for folder in create_dirs {
        otty_agents::create_config_dir(folder).map_err(|err| {
            log::warn!("the config folder of a new profile: {err}");
            folder_error(err)
        })?;
    }

    write_saved(store, saved).map_err(SaveError::NotWritten)
}

/// Why the config folder of a new profile could not be created or used,
/// as the feature takes it.
fn folder_error(error: CreateConfigDirError) -> SaveError {
    match error {
        CreateConfigDirError::NotAFolder(path) => SaveError::NotAFolder(path),
        CreateConfigDirError::NotEmpty(path) => SaveError::FolderNotEmpty(path),
        CreateConfigDirError::Io { path, source } => {
            SaveError::FolderNotCreated {
                path,
                reason: format!("{source}"),
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use otty_agents::{AgentId, Profile, ProfileId};
    use otty_app_testing::task::task_outputs;
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::saved::read_saved;

    fn semrush(folder: &Path) -> AgentsSetup {
        AgentsSetup::default().with_added(Profile::added(
            ProfileId::new("semrush"),
            AgentId::new("claude-code"),
            "Semrush",
            folder.to_path_buf(),
        ))
    }

    #[test]
    fn a_new_folder_is_created_and_the_profile_saved() {
        let home = TempDir::new("agents-save-new");
        let store = Store::in_memory();
        let folder = home.path().join(".claude-semrush");

        let result =
            save(&store, &semrush(&folder), std::slice::from_ref(&folder));

        assert!(result.is_ok(), "{result:?}");
        assert!(folder.is_dir());
        let (saved, problem) = read_saved(&store);
        assert_eq!(problem, None);
        assert_eq!(saved, semrush(&folder));
    }

    #[test]
    fn a_folder_with_files_is_refused_and_nothing_is_saved() {
        let home = TempDir::new("agents-save-refused");
        let store = Store::in_memory();
        let folder = home.path().join(".claude-semrush");
        std::fs::create_dir_all(&folder).expect("the folder is made");
        std::fs::write(folder.join("settings.json"), "{}").expect("a file");

        let result =
            save(&store, &semrush(&folder), std::slice::from_ref(&folder));

        let error = result.expect_err("the folder has files");
        assert_eq!(error, SaveError::FolderNotEmpty(folder.clone()));
        assert_eq!(read_saved(&store).0, AgentsSetup::default());
        assert!(folder.join("settings.json").exists());
    }

    #[test]
    fn a_change_without_a_new_folder_only_saves_the_profiles() {
        let home = TempDir::new("agents-save-plain");
        let store = Store::in_memory();
        let folder = home.path().join("elsewhere");

        let result = save(&store, &semrush(&folder), &[]);

        assert!(result.is_ok(), "{result:?}");
        assert!(!folder.exists());
        assert_eq!(read_saved(&store).0, semrush(&folder));
    }

    #[test]
    fn the_save_runs_in_the_background_and_answers_with_an_intent() {
        let answers = task_outputs(save_profiles(
            &Arc::new(Store::in_memory()),
            AgentsSetup::default(),
            Vec::new(),
        ));

        assert_eq!(answers, [AgentsIntent::ProfilesSaved(Ok(()))]);
    }
}
