//! The rules of a profile's name and its config folder: the checks of what
//! the user typed, and the free name OTTY gives a profile it names on its
//! own. No two profiles have one name, in any letter case: the sessions
//! table tells them apart by their names only.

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
/// profile has it. Spaces at the ends and letter case do not count, so
/// "work" is the name "Work".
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

    let is_taken = other_profiles(profiles, editing)
        .any(|profile| is_same_name(profile.name(), name));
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

/// `base`, when no name of `taken` is the same, or else `base` with the
/// first number from 2 that makes it free: "Claude Code 2", "Claude Code
/// 3", and so on. Names are the same as [`check_profile_name`] sees them.
pub(crate) fn free_profile_name(base: &str, taken: &[&str]) -> String {
    let is_free =
        |name: &str| !taken.iter().any(|other| is_same_name(other, name));

    if is_free(base) {
        return base.to_string();
    }

    let mut number = 2;
    loop {
        let name = format!("{base} {number}");
        if is_free(&name) {
            return name;
        }
        number += 1;
    }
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

/// Whether `one` and `other` are one name: spaces at the ends and letter
/// case do not count.
fn is_same_name(one: &str, other: &str) -> bool {
    let one = one.trim().chars().flat_map(char::to_lowercase);
    let other = other.trim().chars().flat_map(char::to_lowercase);

    one.eq(other)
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

    /// The owner's rule of 2026-12-01: the sessions table tells two
    /// profiles apart by their names only, so "work" is the name "Work".
    #[test]
    fn the_name_of_another_profile_in_other_letter_case_is_refused() {
        let profiles = profiles();
        let profiles: Vec<&Profile> = profiles.iter().collect();

        assert_eq!(
            check_profile_name("semrush", None, &profiles),
            Err(ProfileInputError::NameTaken)
        );
        assert_eq!(
            check_profile_name(" CLAUDE CODE ", None, &profiles),
            Err(ProfileInputError::NameTaken)
        );
    }

    #[test]
    fn the_edited_profile_may_change_only_the_letter_case_of_its_name() {
        let profiles = profiles();
        let profiles: Vec<&Profile> = profiles.iter().collect();

        assert_eq!(
            check_profile_name("SEMRUSH", Some(profiles[1]), &profiles),
            Ok(())
        );
        assert_eq!(
            check_profile_name("codex", Some(profiles[1]), &profiles),
            Err(ProfileInputError::NameTaken)
        );
    }

    #[test]
    fn a_free_name_is_kept_as_it_is() {
        let name = free_profile_name("Claude Code", &["Codex", "Semrush"]);

        assert_eq!(name, "Claude Code");
    }

    #[test]
    fn a_taken_name_gets_the_first_free_number_from_two() {
        let second = free_profile_name("Claude Code", &["Claude Code"]);
        let third = free_profile_name(
            "Claude Code",
            &["claude code", "CLAUDE CODE 2", "Claude Code 4"],
        );

        assert_eq!(second, "Claude Code 2");
        assert_eq!(third, "Claude Code 3");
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
