//! Helpers that the tests of several files share: made-up programs and the
//! environment of a made-up login shell to start them with.

#[cfg(unix)]
use std::collections::BTreeMap;
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use otty_app_login_shell::{LoginEnvironment, marked_env};
#[cfg(unix)]
pub(crate) use otty_app_testing::scripts::{executable_script, is_running};
#[cfg(unix)]
use otty_app_testing::scripts::{fake_otty, fake_shell};
#[cfg(unix)]
use otty_app_testing::temp_dir::TempDir;
#[cfg(unix)]
use otty_plugin_host::ProgramCommand;

/// The most a test waits for what a working program does in milliseconds:
/// a bound that a passing test never reaches, high so that a slow start on
/// a busy machine does not fail the test.
#[cfg(unix)]
pub(crate) const WAIT_LIMIT: Duration = Duration::from_secs(30);

/// The time [`WAIT_LIMIT`] from now.
#[cfg(unix)]
pub(crate) fn soon() -> Instant {
    Instant::now() + WAIT_LIMIT
}

/// A made-up agent program in `folder` that runs `body`, with no argument
/// and no variable.
#[cfg(unix)]
pub(crate) fn agent(folder: &TempDir, body: &str) -> ProgramCommand {
    let path = executable_script(folder.path(), "agent", body);

    ProgramCommand::new(&path.display().to_string(), &[], &[])
}

/// `command` with the arguments `args` and the variables `env`.
#[cfg(unix)]
pub(crate) fn with(
    command: &ProgramCommand,
    args: &[&str],
    env: &[(&str, &str)],
) -> ProgramCommand {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let env: Vec<(String, String)> = env
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();

    ProgramCommand::new(command.program(), &args, &env)
}

/// The command that runs `program`, found on the `PATH`, with `args`.
#[cfg(unix)]
pub(crate) fn named(program: &str, args: &[&str]) -> ProgramCommand {
    with(&ProgramCommand::new(program, &[], &[]), args, &[])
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
