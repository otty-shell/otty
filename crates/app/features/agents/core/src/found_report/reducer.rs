use super::event::FoundReportIntent;
use crate::event::AgentsOutcome;
use crate::need::{self, NeedAction};
use crate::state::AgentsState;

/// Open the report after a read of the profiles when it was never shown:
/// an agent part of a plugin is on, the agents setup was read and does not
/// say it was shown, the read found a profile, and the report did not open
/// before in this run.
pub(crate) fn open_on_first_start(state: &mut AgentsState) {
    let has_agent_part = !state.agents().is_empty();
    let profiles = state.profiles();
    let is_never_shown = state
        .saved()
        .is_some_and(|saved| !saved.is_found_report_shown());
    let has_profiles = !profiles.shown().is_empty();

    if has_agent_part && is_never_shown && has_profiles {
        state.dialogs_mut().open_found_report();
    }
}

/// Reduce what the user did in the report.
pub(crate) fn reduce(
    state: &mut AgentsState,
    intent: FoundReportIntent,
) -> Vec<AgentsOutcome> {
    match intent {
        FoundReportIntent::Closed => close(state),
        FoundReportIntent::Need(action) => act(state, action),
    }
}

/// Close the report and save in the agents setup that it was shown, unless
/// they say so already: the user opened it again. Nothing happens
/// while it is closed.
fn close(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    if !state.dialogs_mut().close_found_report() {
        return Vec::new();
    }
    let was_shown = state
        .saved()
        .is_some_and(|saved| saved.is_found_report_shown());
    if was_shown {
        return Vec::new();
    }

    state
        .change_saved(|_, saved| saved.with_found_report_shown())
        .into_iter()
        .collect()
}

/// Close the report, then do what the need's button asks.
fn act(state: &mut AgentsState, action: NeedAction) -> Vec<AgentsOutcome> {
    let mut outcomes = close(state);

    outcomes.extend(need::act(state, action));
    outcomes
}

#[cfg(test)]
mod tests {
    use otty_agents::AgentCommand;

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::found_report::FoundReportIntent;
    use crate::reducer::reduce;
    use crate::testing::{
        claude, codex, connected, open_fix_tab, organization,
        profiles_loaded_from, profiles_loaded_with_problem, report_shown,
        with_accounts, with_agents_setup,
    };

    fn save_shown() -> AgentsOutcome {
        AgentsOutcome::SaveProfiles {
            saved: report_shown(),
            create_dir: None,
        }
    }

    #[test]
    fn the_report_opens_after_the_first_read_that_found_profiles() {
        let state = with_agents_setup(
            &[(claude(), connected())],
            AgentsSetup::default(),
        );

        assert!(state.dialogs().is_found_report_open());
    }

    /// Issue 28: on a start with no agent part there is nothing to read,
    /// so the report waits for a start that has one, and the agents setup
    /// does not say it was shown.
    #[test]
    fn the_report_waits_for_an_agent_part() {
        let mut state = AgentsState::new(
            crate::testing::no_agents(),
            crate::testing::registry(),
            crate::testing::env(),
        );
        let _ = reduce(&mut state, AgentsIntent::Enter);

        let _ = reduce(
            &mut state,
            profiles_loaded_from(
                &[(claude(), connected())],
                AgentsSetup::default(),
            ),
        );
        let closed = reduce(
            &mut state,
            AgentsIntent::FoundReport(FoundReportIntent::Closed),
        );

        assert!(!state.dialogs().is_found_report_open());
        assert!(closed.is_empty());
        assert_eq!(state.saved(), Some(&AgentsSetup::default()));
    }

    #[test]
    fn the_report_does_not_open_when_the_agents_setup_says_it_was_shown() {
        let state =
            with_agents_setup(&[(claude(), connected())], report_shown());

        assert!(!state.dialogs().is_found_report_open());
    }

    #[test]
    fn the_report_waits_for_a_profile_and_a_readable_agents_setup() {
        let mut state = with_agents_setup(&[], AgentsSetup::default());
        let none_found = state.dialogs().is_found_report_open();

        // The read of agents setup that could not be read hands on no content.
        let AgentsIntent::ProfilesLoaded(mut broken) =
            profiles_loaded_with_problem(
                &[(claude(), connected())],
                Some("database is locked"),
            )
        else {
            panic!("a profiles read is given");
        };
        broken.saved = None;
        let _ = reduce(&mut state, AgentsIntent::ProfilesLoaded(broken));
        let unreadable = state.dialogs().is_found_report_open();

        assert!(!none_found);
        assert!(!unreadable);
    }

    #[test]
    fn closing_the_report_saves_that_it_was_shown() {
        let mut state = with_agents_setup(
            &[(claude(), connected())],
            AgentsSetup::default(),
        );

        let closed = reduce(
            &mut state,
            AgentsIntent::FoundReport(FoundReportIntent::Closed),
        );
        let again = reduce(
            &mut state,
            AgentsIntent::FoundReport(FoundReportIntent::Closed),
        );

        assert_eq!(closed, vec![save_shown()]);
        assert!(again.is_empty());
        assert!(!state.dialogs().is_found_report_open());
        assert_eq!(state.saved(), Some(&report_shown()));
    }

    /// A read that started before the save may still find the old file:
    /// the report does not open twice in one run.
    #[test]
    fn a_closed_report_does_not_open_again_in_the_same_run() {
        let mut state = with_agents_setup(
            &[(claude(), connected())],
            AgentsSetup::default(),
        );
        let _ = reduce(
            &mut state,
            AgentsIntent::FoundReport(FoundReportIntent::Closed),
        );

        let _ = reduce(
            &mut state,
            profiles_loaded_from(
                &[(claude(), connected())],
                AgentsSetup::default(),
            ),
        );

        assert!(!state.dialogs().is_found_report_open());
    }

    #[test]
    fn run_of_a_need_closes_the_report_and_opens_the_login_tab() {
        let mut state = with_agents_setup(
            &[(codex(), crate::testing::not_logged_in(&codex()))],
            AgentsSetup::default(),
        );

        let outcomes = reduce(
            &mut state,
            AgentsIntent::FoundReport(FoundReportIntent::Need(
                NeedAction::Run {
                    title: String::from("Codex"),
                    command: AgentCommand::new("codex").with_arg("login"),
                },
            )),
        );

        assert_eq!(
            outcomes,
            vec![
                save_shown(),
                open_fix_tab(
                    "Codex",
                    "/home/user",
                    AgentCommand::new("codex").with_arg("login")
                ),
            ]
        );
        assert!(!state.dialogs().is_found_report_open());
    }

    #[test]
    fn ask_key_of_a_need_closes_the_report_and_opens_the_key_dialog() {
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            AgentsSetup::default(),
        );

        let outcomes = reduce(
            &mut state,
            AgentsIntent::FoundReport(FoundReportIntent::Need(
                NeedAction::AskKey {
                    account: Box::new(organization()),
                    plugin: String::from("Anthropic"),
                    ask: crate::testing::key_ask(),
                },
            )),
        );

        assert_eq!(outcomes, vec![save_shown()]);
        assert!(!state.dialogs().is_found_report_open());
        assert!(state.dialogs().key().is_some());
    }
}
