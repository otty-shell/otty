//! The command that starts or continues a session, asked of the agent on
//! a thread of its own (followup 01 of spec
//! 2026-11-27-agents-review-followups): the agent's part runs in the
//! plugin process, so the window never waits for it.

use std::sync::Arc;

use iced::Task;
use otty_agents::{LaunchError, agent_of};
use otty_app_agents::{AgentList, AgentsIntent, LaunchAsk};
use otty_app_background::on_own_thread;

/// Ask the agent of the profile of `ask`, one of `agents`, for its command
/// in the background; the answer comes back as
/// [`AgentsIntent::Launched`]. A thread that stops before it answers
/// gives that the plugin could not be reached, so nothing starts; an agent
/// OTTY does not know is not asked.
///
/// # Example
///
/// ```
/// use std::path::PathBuf;
/// use std::sync::Arc;
///
/// use otty_agents::{AgentId, Profile, ProfileId};
/// use otty_app_agents::{AgentList, LaunchAsk, LaunchThen};
///
/// let agents: AgentList = Arc::from(Vec::new());
/// let ask = LaunchAsk {
///     profile: Profile::added(
///         ProfileId::new("coder"),
///         AgentId::new("coder"),
///         "Coder",
///         PathBuf::from("/home/u/.coder"),
///     ),
///     session: None,
///     then: LaunchThen::Copy,
/// };
///
/// let launch = otty_app_agents_io::launch(&agents, ask);
///
/// assert_eq!(launch.units(), 0);
/// ```
pub fn launch(agents: &AgentList, ask: LaunchAsk) -> Task<AgentsIntent> {
    let agent = ask.profile.agent().clone();
    let Some(part) =
        agent_of(agents, &agent).map(|known| known.entry().part().clone())
    else {
        log::debug!("no agent {} to start", agent.as_str());
        return Task::none();
    };
    let agents = Arc::clone(agents);
    let asked = ask.clone();

    on_own_thread(
        format!("asking {} for its command", agent.as_str()),
        move || {
            let known = agent_of(&agents, &agent)?;
            Some(known.launch(&asked.profile, asked.session.as_ref()))
        },
        || None,
        move |launched| {
            let launched =
                launched.unwrap_or(Err(LaunchError::Unreachable(part)));
            AgentsIntent::Launched { ask, launched }
        },
    )
}
