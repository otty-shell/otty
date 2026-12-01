//! The command that starts or continues a session, asked of the agent off
//! the UI thread (followup 01 of spec 2026-11-27-agents-review-followups):
//! the agent's part runs in the plugin process, so the feature reports
//! [`AgentsOutcome::Launch`], the io crate asks the agent on a thread of
//! its own and answers with [`AgentsIntent::Launched`], and only then does
//! the feature open the tab, the split or copy the command.
//!
//! [`AgentsIntent::Launched`]: crate::AgentsIntent::Launched

use std::path::PathBuf;

use otty_agents::{AgentCommand, LaunchError, Profile, SessionId};
use otty_app_i18n::{self as i18n, Key};

use crate::event::AgentsOutcome;
use crate::failure_text::plugin_failed_text;

/// What to ask the agent of a profile for, and what to do with the
/// command. A plain bag: the io crate passes it back with the command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchAsk {
    /// The profile that starts the session.
    pub profile: Profile,
    /// The session to continue; `None` for a new one.
    pub session: Option<SessionId>,
    /// What the command is for.
    pub then: LaunchThen,
}

/// What a command that starts or continues a session is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchThen {
    /// A terminal tab named `title` in `folder`.
    Tab {
        /// The title of the tab: the session title or the profile name.
        title: String,
        /// The project folder the agent works in.
        folder: PathBuf,
    },
    /// A new pane named `title` next to the focused pane of the tab in
    /// front.
    Split {
        /// The name of the pane: the session title, as the tab of
        /// [`LaunchThen::Tab`] has.
        title: String,
        /// The project folder the agent works in.
        folder: PathBuf,
    },
    /// The clipboard.
    Copy,
}

/// The agent of the profile of `ask` answered `launched`: the tab, the
/// split or the copy of `ask`; while the plugins can not be reached, or
/// when the part failed to answer, a notification says so.
pub(crate) fn launched(
    ask: LaunchAsk,
    launched: Result<AgentCommand, LaunchError>,
) -> Vec<AgentsOutcome> {
    let command = match launched {
        Ok(command) => command,
        Err(LaunchError::Unreachable(part)) => {
            let text = i18n::filled(
                Key::TplAgentsLaunchUnreachable,
                &[("plugin", part.name())],
            );
            return vec![AgentsOutcome::Failed(text)];
        },
        Err(LaunchError::PartFailed(failure)) => {
            let text = plugin_failed_text(&failure);
            return vec![AgentsOutcome::Failed(text)];
        },
    };

    match ask.then {
        LaunchThen::Tab { title, folder } => vec![AgentsOutcome::OpenTab {
            title,
            folder,
            command,
        }],
        LaunchThen::Split { title, folder } => {
            vec![AgentsOutcome::OpenSplit {
                title,
                folder,
                command,
            }]
        },
        LaunchThen::Copy => vec![AgentsOutcome::CopyCommand(command)],
    }
}

#[cfg(test)]
mod tests {
    use otty_agents::{AgentCommand, LaunchError, Profile};
    use otty_plugin_types::{PluginFailure, PluginFailureKind, PluginPart};

    use super::*;
    use crate::testing::claude;

    fn tab() -> LaunchThen {
        LaunchThen::Tab {
            title: "Claude Code".to_string(),
            folder: PathBuf::from("/work/otty"),
        }
    }

    fn ask(profile: Profile, then: LaunchThen) -> LaunchAsk {
        LaunchAsk {
            profile,
            session: None,
            then,
        }
    }

    #[test]
    fn the_command_of_a_launch_opens_its_tab() {
        let outcomes =
            launched(ask(claude(), tab()), Ok(AgentCommand::new("claude")));

        assert_eq!(
            outcomes,
            vec![AgentsOutcome::OpenTab {
                title: "Claude Code".to_string(),
                folder: PathBuf::from("/work/otty"),
                command: AgentCommand::new("claude"),
            }]
        );
    }

    /// Issue 01 of spec 2026-11-27-plugins-on-trust: while the plugin
    /// process can not be reached nothing starts, and the notification
    /// says so.
    #[test]
    fn a_launch_the_plugins_could_not_answer_says_so() {
        let part = PluginPart::new(
            "anthropic",
            "Anthropic",
            "0.1.0",
            "",
            "claude-code",
        );

        let outcomes = launched(
            ask(claude(), LaunchThen::Copy),
            Err(LaunchError::Unreachable(part)),
        );

        let text = i18n::filled(
            Key::TplAgentsLaunchUnreachable,
            &[("plugin", "Anthropic")],
        );
        assert_eq!(outcomes, vec![AgentsOutcome::Failed(text)]);
    }

    /// When the part's `launch` call failed nothing starts, and the
    /// notification says which plugin failed and why.
    #[test]
    fn a_launch_that_failed_says_why() {
        let part = PluginPart::new(
            "anthropic",
            "Anthropic",
            "0.1.0",
            "",
            "claude-code",
        );
        let failure =
            PluginFailure::new(part, "launch", PluginFailureKind::TooSlow);

        let outcomes = launched(
            ask(claude(), tab()),
            Err(LaunchError::PartFailed(Box::new(failure.clone()))),
        );

        let text = plugin_failed_text(&failure);
        assert_eq!(outcomes, vec![AgentsOutcome::Failed(text)]);
    }
}
