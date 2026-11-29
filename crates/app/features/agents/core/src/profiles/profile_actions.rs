//! What the buttons of a profile do: log it in. Its removal is asked in
//! the remove dialog.

use otty_agents::{PartNeedAction, Profile, ProfileStatus};

use crate::event::AgentsOutcome;
use crate::state::AgentsState;

/// The terminal tab that logs `profile` in, with the command the need of
/// its agent part runs (spec 2026-11-19-agent-plugins, issue 20). A
/// profile that is not shown, whose program is not found, or whose part
/// gave no command to run gives none.
pub(crate) fn log_in(
    state: &AgentsState,
    profile: &Profile,
) -> Vec<AgentsOutcome> {
    let profiles = state.profiles();
    if !profiles.can_start(profile) || !profiles.can_log_in(profile) {
        return Vec::new();
    }
    let Some(shown) = profiles.get(profile) else {
        return Vec::new();
    };
    let ProfileStatus::NotLoggedIn(Some(need)) = shown.status() else {
        return Vec::new();
    };
    let PartNeedAction::Run(command) = need.action() else {
        return Vec::new();
    };

    vec![AgentsOutcome::OpenFixTab {
        title: profile.name().to_string(),
        folder: state.env().home().to_path_buf(),
        command: command.clone(),
    }]
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::{AgentCommand, ProfileStatus};

    use crate::event::AgentsIntent;
    use crate::reducer::reduce;
    use crate::saved_profiles::SavedProfiles;
    use crate::testing::{
        claude, codex, codex_work, connected, open_fix_tab, with_saved_profiles,
    };

    #[test]
    fn log_in_runs_the_login_of_a_default_and_an_added_profile() {
        let mut state = with_saved_profiles(
            &[
                (claude(), crate::testing::not_logged_in(&claude())),
                (codex_work(), crate::testing::not_logged_in(&codex_work())),
            ],
            SavedProfiles::default().with_added(codex_work()),
        );

        let default = reduce(&mut state, AgentsIntent::LogIn(claude()));
        let added = reduce(&mut state, AgentsIntent::LogIn(codex_work()));

        assert_eq!(
            default,
            vec![open_fix_tab(
                "Claude Code",
                "/home/user",
                AgentCommand::new("claude")
            )]
        );
        assert_eq!(
            added,
            vec![open_fix_tab(
                "Codex (Work)",
                "/home/user",
                AgentCommand::new("codex")
                    .with_arg("login")
                    .with_env("CODEX_HOME", "/home/user/.codex-work"),
            )]
        );
    }

    #[test]
    fn a_profile_whose_program_is_not_found_can_not_log_in() {
        let mut state = with_saved_profiles(
            &[(claude(), ProfileStatus::ProgramNotFound)],
            SavedProfiles::default(),
        );

        let outcomes = reduce(&mut state, AgentsIntent::LogIn(claude()));
        let unknown = reduce(&mut state, AgentsIntent::LogIn(codex()));

        assert!(outcomes.is_empty());
        assert!(unknown.is_empty());
    }

    #[test]
    fn a_selected_profile_shows_until_a_project_is_selected() {
        let mut state = with_saved_profiles(
            &[(claude(), connected()), (codex(), connected())],
            SavedProfiles::default(),
        );

        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));
        let selected = state
            .selected_profile()
            .map(|shown| shown.profile().clone());
        let _ = reduce(
            &mut state,
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
        );

        assert_eq!(selected, Some(codex()));
        assert!(state.selected_profile().is_none());
        assert_eq!(
            state.selected_folder(),
            Some(std::path::Path::new("/work/otty"))
        );
    }
}
