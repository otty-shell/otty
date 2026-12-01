//! The config folder typed in the profile dialog, and what is wrong with it.

use std::path::Path;

use otty_agents::{
    AgentId, Profile, ProfileInputError, check_profile_config_dir,
    is_own_login_folder,
};
use thiserror::Error;

use crate::folder_field::PathProblem;

/// What is wrong with the config folder of the profile dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub(crate) enum FolderProblem {
    /// No path was typed or picked.
    #[error("no config folder was typed")]
    Empty,
    /// The path is not a full path, such as `work/.coder`.
    #[error("the config folder is not a full path")]
    NotFull,
    /// Another profile of the same agent already uses the folder.
    #[error("another profile of the agent uses the config folder")]
    Taken,
    /// The folder is inside OTTY's own login folders of a plugin, which
    /// Remove of an own login deletes (issue 13 of spec
    /// 2026-11-23-accounts-apart-from-profiles).
    #[error("the config folder is inside OTTY's own login folders")]
    OwnLogin,
}

impl From<PathProblem> for FolderProblem {
    fn from(problem: PathProblem) -> Self {
        match problem {
            PathProblem::Empty => Self::Empty,
            PathProblem::NotFull => Self::NotFull,
        }
    }
}

/// Checks that `folder` is no other profile's config folder of `agent`,
/// and not inside OTTY's own login folders in `plugins_folder`.
pub(crate) fn check_folder(
    agent: &AgentId,
    folder: &Path,
    editing: Option<&Profile>,
    profiles: &[&Profile],
    plugins_folder: Option<&Path>,
) -> Result<(), FolderProblem> {
    let is_own_login = plugins_folder
        .is_some_and(|plugins| is_own_login_folder(folder, plugins));
    if is_own_login {
        return Err(FolderProblem::OwnLogin);
    }

    match check_profile_config_dir(agent, folder, editing, profiles) {
        Err(ProfileInputError::ConfigDirTaken) => Err(FolderProblem::Taken),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::ProfileId;

    use super::*;
    use crate::folder_field::full_folder;

    /// Issue 09 of spec 2026-11-25-agents-review: a folder typed with
    /// `..` that leads into the own login folders of a plugin is caught
    /// as one.
    #[test]
    fn a_typed_folder_into_an_own_login_folder_through_dot_dot_is_caught() {
        let agent = AgentId::new("codex");
        let plugins = Path::new("/data/otty/plugins");
        let typed = "/data/otty/plugins/openai/../openai/accounts/a";
        let folder =
            full_folder(typed, Path::new("/home/user")).expect("a full path");

        let checked = check_folder(&agent, &folder, None, &[], Some(plugins));

        assert_eq!(checked, Err(FolderProblem::OwnLogin));
    }

    #[test]
    fn the_folder_of_another_profile_of_the_agent_is_taken() {
        let agent = AgentId::new("codex");
        let other = Profile::added(
            ProfileId::new("codex-work"),
            agent.clone(),
            "Codex (Work)",
            PathBuf::from("/home/user/.codex-work"),
        );
        let folder = Path::new("/home/user/.codex-work");

        let taken = check_folder(&agent, folder, None, &[&other], None);
        let own = check_folder(&agent, folder, Some(&other), &[&other], None);

        assert_eq!(taken, Err(FolderProblem::Taken));
        assert_eq!(own, Ok(()));
    }
}
