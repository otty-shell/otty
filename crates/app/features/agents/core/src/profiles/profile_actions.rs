//! What the buttons of a profile do: log it in. Its removal is asked in
//! the remove dialog.

use otty_agents::Profile;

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
    if !profiles.can_start(profile) {
        return Vec::new();
    }
    let Some(command) = profiles
        .get(profile)
        .and_then(|shown| shown.status().login_command())
    else {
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
    use otty_agents::{AgentCommand, ProfileStatus};

    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::reducer::reduce;
    use crate::testing::{
        claude, codex, codex_work, open_fix_tab, with_agents_setup,
    };

    #[test]
    fn log_in_runs_the_login_of_a_default_and_an_added_profile() {
        let mut state = with_agents_setup(
            &[
                (claude(), crate::testing::not_logged_in(&claude())),
                (codex_work(), crate::testing::not_logged_in(&codex_work())),
            ],
            AgentsSetup::default().with_added(codex_work()),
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
        let mut state = with_agents_setup(
            &[(claude(), ProfileStatus::ProgramNotFound)],
            AgentsSetup::default(),
        );

        let outcomes = reduce(&mut state, AgentsIntent::LogIn(claude()));
        let unknown = reduce(&mut state, AgentsIntent::LogIn(codex()));

        assert!(outcomes.is_empty());
        assert!(unknown.is_empty());
    }
}
