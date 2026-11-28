//! A program of a plugin run once (spec 2026-11-19-agent-plugins, issue
//! 06): started directly in the home folder with the environment of the
//! user's login shell and no input, both its outputs read. The host gives
//! the time and output limits; a program that runs past them is killed.

use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use otty_app_login_shell::LoginEnvironment;
use otty_plugin_host::{ProgramCommand, ProgramError, RunOutput};

/// How often a program run once is asked whether it ended.
const POLL: Duration = Duration::from_millis(20);

/// What a program run once writes to its two outputs, each read to its
/// end, or to one byte past the limit, on a thread of its own.
struct Outputs {
    stdout: Reading,
    stderr: Reading,
}

impl Outputs {
    fn new(stdout: Receiver<Vec<u8>>, stderr: Receiver<Vec<u8>>) -> Self {
        Self {
            stdout: Reading::Waiting(stdout),
            stderr: Reading::Waiting(stderr),
        }
    }

    /// Takes the outputs that were read to their end or their limit.
    fn take_ready(&mut self) {
        self.stdout.take_ready();
        self.stderr.take_ready();
    }

    /// How many bytes were read from both outputs so far.
    fn written_bytes(&self) -> usize {
        self.stdout.len() + self.stderr.len()
    }

    /// Both outputs once read, waiting for them until `until`; `None`
    /// when an output stays open past it, such as one a program left to
    /// a child of its own.
    fn finish(self, until: Instant) -> Option<(Vec<u8>, Vec<u8>)> {
        Some((self.stdout.finish(until)?, self.stderr.finish(until)?))
    }
}

/// One output of a program run once: still read on its thread, or read.
enum Reading {
    Waiting(Receiver<Vec<u8>>),
    Read(Vec<u8>),
}

impl Reading {
    fn len(&self) -> usize {
        match self {
            Reading::Read(bytes) => bytes.len(),
            Reading::Waiting(_) => 0,
        }
    }

    fn take_ready(&mut self) {
        if let Reading::Waiting(output) = self
            && let Ok(bytes) = output.try_recv()
        {
            *self = Reading::Read(bytes);
        }
    }

    fn finish(self, until: Instant) -> Option<Vec<u8>> {
        match self {
            Reading::Read(bytes) => Some(bytes),
            Reading::Waiting(output) => {
                let left = until.saturating_duration_since(Instant::now());
                match output.recv_timeout(left.max(POLL)) {
                    Ok(bytes) => Some(bytes),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => Some(Vec::new()),
                }
            },
        }
    }
}

/// Runs `command` once directly in the home folder, with the environment
/// `login_env` keeps for it and no input. A program still running at `until`,
/// or one that writes more than `max_output` bytes in all, is killed. Only
/// the program is ever logged, never what it wrote.
pub(crate) fn run_once(
    login_env: &LoginEnvironment,
    command: &ProgramCommand,
    until: Instant,
    max_output: usize,
) -> Result<RunOutput, ProgramError> {
    let start = login_env.direct_start(
        login_env.home(),
        login_env.home(),
        command.program(),
        command.env(),
    );

    let mut child = start
        .command()
        .args(command.args())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            ProgramError::NotStarted(format!(
                "can not run the program {}: {error}",
                command.program()
            ))
        })?;
    let stdout = child
        .stdout
        .take()
        .map(|output| read_capped(output, max_output));
    let stderr = child
        .stderr
        .take()
        .map(|output| read_capped(output, max_output));
    let (Some(Ok(stdout)), Some(Ok(stderr))) = (stdout, stderr) else {
        stop(&mut child);
        return Err(ProgramError::NotStarted(
            "can not read its output".to_string(),
        ));
    };

    let mut outputs = Outputs::new(stdout, stderr);
    let status = loop {
        outputs.take_ready();
        if outputs.written_bytes() > max_output {
            stop(&mut child);
            return Err(ProgramError::TooMuchOutput(max_output));
        }

        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < until => std::thread::sleep(POLL),
            _ => {
                log::warn!(
                    "the program {} of a plugin ran past its time; killing it",
                    command.program()
                );
                stop(&mut child);
                return Err(ProgramError::TimedOut);
            },
        }
    };

    let (stdout, stderr) =
        outputs.finish(until).ok_or(ProgramError::TimedOut)?;
    if stdout.len() + stderr.len() > max_output {
        return Err(ProgramError::TooMuchOutput(max_output));
    }

    Ok(RunOutput::new(status.code(), stdout, stderr))
}

/// Reads `output` to its end, or to one byte past `max_output`, on a
/// thread of its own; the bytes arrive on the returned channel.
fn read_capped(
    output: impl Read + Send + 'static,
    max_output: usize,
) -> std::io::Result<Receiver<Vec<u8>>> {
    let (sender, bytes) = mpsc::channel();
    let limit = u64::try_from(max_output)
        .unwrap_or(u64::MAX)
        .saturating_add(1);

    std::thread::Builder::new()
        .name(String::from("plugin-program-output"))
        .spawn(move || {
            let mut read = Vec::new();
            let _ = output.take(limit).read_to_end(&mut read);
            let _ = sender.send(read);
        })?;

    Ok(bytes)
}

/// Kills `child` and reaps it, so nothing of it is left.
fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(all(test, unix))]
mod tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{agent, is_running, login_env, with};

    const MIB: usize = 1024 * 1024;

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    #[test]
    fn a_run_gives_both_outputs_the_status_and_gets_its_variables() {
        let folder = TempDir::new("plugin-run");
        let login_env = login_env(&folder);
        let command = with(
            &agent(
                &folder,
                "echo \"args: $*\"\n\
                 echo \"home: $STAND_IN_HOME\"\n\
                 echo oops >&2\n\
                 exit 3",
            ),
            &["--version", "two words"],
            &[("STAND_IN_HOME", "/made/up/.stand-in")],
        );

        let output =
            run_once(&login_env, &command, soon(), MIB).expect("a run");

        assert_eq!(output.status(), Some(3));
        assert_eq!(
            output.stdout(),
            b"args: --version two words\nhome: /made/up/.stand-in\n"
        );
        assert_eq!(output.stderr(), b"oops\n");
    }

    /// A run is in the home folder, whose copy of the environment it gets,
    /// and sees `PWD` naming it, and no `OLDPWD`, also when the command
    /// gives one.
    #[test]
    fn a_run_sees_pwd_of_the_home_folder_and_no_oldpwd() {
        let folder = TempDir::new("plugin-run-pwd");
        let login_env = login_env(&folder);
        let home = folder.path().display();
        let printenv = ProgramCommand::new("printenv", &[], &[]);
        let old = folder.path().display().to_string();
        let pwd = with(&printenv, &["PWD"], &[]);
        let oldpwd = with(&printenv, &["OLDPWD"], &[("OLDPWD", &old)]);

        let pwd = run_once(&login_env, &pwd, soon(), MIB).expect("a run");
        let oldpwd = run_once(&login_env, &oldpwd, soon(), MIB).expect("a run");

        assert_eq!(pwd.stdout(), format!("{home}\n").as_bytes());
        assert_eq!(oldpwd.stdout(), b"");
    }

    #[test]
    fn a_program_that_never_ends_is_killed_at_its_time() {
        let folder = TempDir::new("plugin-run-forever");
        let pid_file = folder.path().join("pid");
        let login_env = login_env(&folder);
        let command = agent(
            &folder,
            &format!("echo $$ > '{}'\nexec sleep 30", pid_file.display()),
        );
        let started = Instant::now();

        let output = run_once(
            &login_env,
            &command,
            Instant::now() + Duration::from_millis(500),
            MIB,
        );

        let pid = std::fs::read_to_string(&pid_file).unwrap_or_default();
        assert_eq!(output, Err(ProgramError::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(!is_running(pid.trim()), "the program {pid} was killed");
    }

    #[test]
    fn a_program_that_writes_too_much_is_killed() {
        let folder = TempDir::new("plugin-run-loud");
        let login_env = login_env(&folder);
        let command = agent(&folder, "while :; do echo 0123456789abcdef; done");
        let started = Instant::now();

        let output = run_once(&login_env, &command, soon(), 1024);

        assert_eq!(output, Err(ProgramError::TooMuchOutput(1024)));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// The arguments reach the program as they are, with no shell
    /// between: quotes, backslashes, spaces and `$` stay.
    #[test]
    fn the_arguments_arrive_unchanged() {
        let folder = TempDir::new("plugin-run-args");
        let login_env = login_env(&folder);
        let command = with(
            &agent(&folder, "printf '%s|' \"$@\""),
            &[
                r"a\' ; touch /tmp/p ; #",
                r"back\slash",
                "two words",
                "$HOME",
            ],
            &[],
        );

        let output =
            run_once(&login_env, &command, soon(), MIB).expect("a run");

        assert_eq!(
            String::from_utf8_lossy(output.stdout()),
            r"a\' ; touch /tmp/p ; #|back\slash|two words|$HOME|"
        );
    }

    #[test]
    fn a_program_that_is_not_found_runs_nothing() {
        let folder = TempDir::new("plugin-run-missing");
        let login_env = login_env(&folder);
        let command = ProgramCommand::new("otty-no-such-stand-in", &[], &[]);

        let output = run_once(&login_env, &command, soon(), MIB);

        assert!(
            matches!(&output, Err(ProgramError::NotStarted(reason)) if reason.contains("otty-no-such-stand-in")),
            "{output:?}"
        );
    }
}
