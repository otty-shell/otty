//! How a program of a plugin starts directly, the way the agent tab
//! starts it: found on the `PATH` of the user's login shell, with the
//! shell's environment and the command's own variables on top, and how a
//! start that failed reads.

use std::fmt::Display;
use std::process::Command;

use otty_app_login_shell::LoginEnvironment;
use otty_plugin_host::{ProgramCommand, ProgramError};

/// The command that starts `command` directly in the home folder, with
/// the environment `login_env` keeps for it and its arguments as they
/// are; its input and outputs are the caller's to set.
pub(crate) fn command_in_home(
    login_env: &LoginEnvironment,
    command: &ProgramCommand,
) -> Command {
    let start = login_env.direct_start(
        login_env.home(),
        login_env.home(),
        command.program(),
        command.env(),
    );

    let mut started = start.command();
    started.args(command.args());
    started
}

/// The program `program` could not start, for `error`.
pub(crate) fn can_not_run(program: &str, error: &impl Display) -> ProgramError {
    ProgramError::NotStarted(format!(
        "can not run the program {program}: {error}"
    ))
}
