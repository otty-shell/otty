//! The checks of what the user typed for a profile: its name and its
//! config folder.

use std::path::Path;

use crate::agent::AgentId;
use crate::profile::Profile;

/// What is wrong with the name or the config folder the user typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProfileInputError {
    /// The name is empty or only spaces.
    #[error("the name is empty")]
    EmptyName,
    /// Another profile already has this name.
    #[error("another profile already has this name")]
    NameTaken,
    /// Another profile of the same agent already uses this folder.
    #[error("another profile of this agent already uses this folder")]
    ConfigDirTaken,
}

/// Checks the name typed for a profile: it is not empty and no other
/// profile has it. Spaces at the ends do not count.
///
/// `editing` is the profile being edited, if any; its own name is not
/// "another profile's".
///
/// ```
/// use otty_agents::{ProfileInputError, check_profile_name};
///
/// assert_eq!(
///     check_profile_name("  ", None, &[]),
///     Err(ProfileInputError::EmptyName)
/// );
/// assert_eq!(check_profile_name("Semrush", None, &[]), Ok(()));
/// ```
pub fn check_profile_name(
    name: &str,
    editing: Option<&Profile>,
    profiles: &[&Profile],
) -> Result<(), ProfileInputError> {
    let name = name.trim();

    if name.is_empty() {
        return Err(ProfileInputError::EmptyName);
    }

    let is_taken =
        other_profiles(profiles, editing).any(|profile| profile.name() == name);
    if is_taken {
        return Err(ProfileInputError::NameTaken);
    }

    Ok(())
}

/// Checks the config folder typed for a profile of `agent`: no other
/// profile of the same agent uses it.
///
/// `editing` is the profile being edited, if any; its own folder is not
/// "another profile's".
pub fn check_profile_config_dir(
    agent: &AgentId,
    config_dir: &Path,
    editing: Option<&Profile>,
    profiles: &[&Profile],
) -> Result<(), ProfileInputError> {
    let is_taken = other_profiles(profiles, editing)
        .any(|profile| profile.is_at(agent, config_dir));

    if is_taken {
        return Err(ProfileInputError::ConfigDirTaken);
    }

    Ok(())
}

/// The profiles of `profiles` other than the one being edited, found by
/// its id.
fn other_profiles<'a>(
    profiles: &'a [&'a Profile],
    editing: Option<&'a Profile>,
) -> impl Iterator<Item = &'a Profile> {
    profiles.iter().copied().filter(move |profile| {
        !editing.is_some_and(|editing| editing.is_same_profile(profile))
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::profile::ProfileId;

    fn claude_id() -> AgentId {
        AgentId::new("claude-code")
    }

    fn codex_id() -> AgentId {
        AgentId::new("codex")
    }

    fn profiles() -> [Profile; 3] {
        [
            Profile::default_for(
                claude_id(),
                "Claude Code",
                PathBuf::from("/home/user/.claude"),
            ),
            Profile::added(
                ProfileId::new("semrush"),
                claude_id(),
                "Semrush",
                PathBuf::from("/home/user/.claude-semrush"),
            ),
            Profile::default_for(
                codex_id(),
                "Codex",
                PathBuf::from("/home/user/.codex"),
            ),
        ]
    }

    #[test]
    fn an_empty_name_is_refused() {
        let profiles = profiles();
        let profiles: Vec<&Profile> = profiles.iter().collect();

        assert_eq!(
            check_profile_name("", None, &profiles),
            Err(ProfileInputError::EmptyName)
        );
        assert_eq!(
            check_profile_name(" \t ", None, &profiles),
            Err(ProfileInputError::EmptyName)
        );
    }

    #[test]
    fn the_name_of_another_profile_is_refused() {
        let profiles = profiles();
        let profiles: Vec<&Profile> = profiles.iter().collect();

        assert_eq!(
            check_profile_name("Semrush", None, &profiles),
            Err(ProfileInputError::NameTaken)
        );
        assert_eq!(
            check_profile_name("  Codex ", None, &profiles),
            Err(ProfileInputError::NameTaken)
        );
    }

    #[test]
    fn a_new_name_or_the_edited_profiles_own_name_is_fine() {
        let profiles = profiles();
        let profiles: Vec<&Profile> = profiles.iter().collect();

        assert_eq!(check_profile_name("Work", None, &profiles), Ok(()));
        assert_eq!(
            check_profile_name("Semrush", Some(profiles[1]), &profiles),
            Ok(())
        );
        assert_eq!(
            check_profile_name("Codex", Some(profiles[1]), &profiles),
            Err(ProfileInputError::NameTaken)
        );
    }

    #[test]
    fn the_folder_of_another_profile_of_the_same_agent_is_refused() {
        let profiles = profiles();
        let profiles: Vec<&Profile> = profiles.iter().collect();

        let taken = check_profile_config_dir(
            &claude_id(),
            Path::new("/home/user/.claude-semrush"),
            None,
            &profiles,
        );

        assert_eq!(taken, Err(ProfileInputError::ConfigDirTaken));
    }

    #[test]
    fn a_new_folder_or_one_of_another_agent_or_the_own_folder_is_fine() {
        let profiles = profiles();
        let profiles: Vec<&Profile> = profiles.iter().collect();

        let new = check_profile_config_dir(
            &claude_id(),
            Path::new("/home/user/.claude-work"),
            None,
            &profiles,
        );
        let other_agent = check_profile_config_dir(
            &codex_id(),
            Path::new("/home/user/.claude-semrush"),
            None,
            &profiles,
        );
        let own = check_profile_config_dir(
            &claude_id(),
            Path::new("/home/user/.claude-semrush"),
            Some(profiles[1]),
            &profiles,
        );

        assert_eq!(new, Ok(()));
        assert_eq!(other_agent, Ok(()));
        assert_eq!(own, Ok(()));
    }

    /// The profile being edited is found by its id: a copy from before a
    /// rename, with the old name, is still the profile itself.
    #[test]
    fn the_edited_profile_under_its_old_name_is_no_other_profile() {
        let profiles = profiles();
        let profiles: Vec<&Profile> = profiles.iter().collect();
        let before_rename = Profile::added(
            ProfileId::new("semrush"),
            claude_id(),
            "Semrush (Old)",
            PathBuf::from("/home/user/.claude-semrush"),
        );

        let name =
            check_profile_name("Semrush", Some(&before_rename), &profiles);
        let folder = check_profile_config_dir(
            &claude_id(),
            Path::new("/home/user/.claude-semrush"),
            Some(&before_rename),
            &profiles,
        );

        assert_eq!(name, Ok(()));
        assert_eq!(folder, Ok(()));
    }
}
