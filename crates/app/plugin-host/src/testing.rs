//! Helpers that the tests of several files share: made-up programs and a
//! made-up login shell to start them with.

#[cfg(unix)]
use otty_agents::AgentCommand;
#[cfg(unix)]
pub(crate) use otty_app_testing::scripts::{
    executable_script, fake_shell, is_running,
};
#[cfg(unix)]
use otty_app_testing::temp_dir::TempDir;

/// A made-up agent program in `folder` that runs `body`.
#[cfg(unix)]
pub(crate) fn agent(folder: &TempDir, body: &str) -> AgentCommand {
    let path = executable_script(folder.path(), "agent", body);

    AgentCommand::new(path.display().to_string())
}
