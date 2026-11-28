//! Helpers that the tests of several files share: made-up programs and the
//! environment of a made-up login shell to start them with.

#[cfg(unix)]
use std::collections::BTreeMap;
#[cfg(unix)]
use std::sync::Arc;

#[cfg(unix)]
use otty_agents::AgentCommand;
#[cfg(unix)]
use otty_app_login_shell::{LoginEnvironment, marked_env};
#[cfg(unix)]
pub(crate) use otty_app_testing::scripts::{executable_script, is_running};
#[cfg(unix)]
use otty_app_testing::scripts::{fake_otty, fake_shell};
#[cfg(unix)]
use otty_app_testing::temp_dir::TempDir;

/// A made-up agent program in `folder` that runs `body`.
#[cfg(unix)]
pub(crate) fn agent(folder: &TempDir, body: &str) -> AgentCommand {
    let path = executable_script(folder.path(), "agent", body);

    AgentCommand::new(path.display().to_string())
}

/// The environment of a made-up login shell in `folder`, which never reads
/// the user's start files: the system's own folders on its `PATH`.
#[cfg(unix)]
pub(crate) fn login_env(folder: &TempDir) -> Arc<LoginEnvironment> {
    let vars =
        BTreeMap::from([(String::from("PATH"), String::from("/usr/bin:/bin"))]);
    let shell = fake_shell(folder);
    let binary = fake_otty(folder, &marked_env(&vars));

    Arc::new(LoginEnvironment::new(&shell, &binary, folder.path()))
}
