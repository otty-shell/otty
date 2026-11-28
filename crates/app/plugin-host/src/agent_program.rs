//! The programs of plugins: run once, or started for a part that talks to
//! them line by line, such as an app server of an agent. Each starts
//! directly, with the environment of the user's login shell, the way the
//! agent tab starts it; a program talked to has its input and output open
//! to the part.
//!
//! A program talked to is never left running: [`RunningProgram::stop`],
//! called by the host and again when the program is dropped, closes its
//! input, asks it to stop, and kills it when it does not.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

#[cfg(unix)]
use nix::sys::signal::{Signal, kill};
#[cfg(unix)]
use nix::unistd::Pid;
use otty_app_login_shell::{LoginEnvironment, wait_with_limit};
use otty_plugin_host::{
    LineOutput, ProgramCommand, ProgramError, RunOutput, RunningProgram,
    StartProgram,
};

use crate::run_once::run_once;

/// How long a program may take to end after its input is closed, and
/// again after it is asked to stop, before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(1);

/// Starts the programs of plugins directly in the home folder, with the
/// environment of the user's login shell taken there.
pub(crate) struct DirectPrograms {
    login_env: Arc<LoginEnvironment>,
    grace: Duration,
}

impl DirectPrograms {
    /// Programs started with the environment `login_env` keeps.
    pub(crate) fn new(login_env: Arc<LoginEnvironment>) -> Self {
        Self::with_grace(login_env, STOP_GRACE)
    }

    fn with_grace(login_env: Arc<LoginEnvironment>, grace: Duration) -> Self {
        Self { login_env, grace }
    }

    /// Starts `command` directly: its program found on the `PATH` of the
    /// login shell, its arguments as they are, its variables on top of the
    /// shell's. A program that is not found does not start.
    fn start_program(
        &self,
        command: &ProgramCommand,
    ) -> Result<DirectProgram, ProgramError> {
        let login_env = &self.login_env;
        let start = login_env.direct_start(
            login_env.home(),
            login_env.home(),
            command.program(),
            command.env(),
        );

        let mut child = start
            .command()
            .args(command.args())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| {
                ProgramError::NotStarted(format!(
                    "can not run the program {}: {err}",
                    command.program()
                ))
            })?;
        let input = child.stdin.take();
        let output = child.stdout.take();

        let (sender, lines) = mpsc::channel();
        let reader = output.map(|output| {
            std::thread::Builder::new()
                .name(String::from("agent-program-output"))
                .spawn(move || read_lines(output, &sender))
        });
        let program = DirectProgram {
            child,
            input,
            lines,
            grace: self.grace,
            is_stopped: false,
        };

        match reader {
            Some(Ok(_)) => Ok(program),
            Some(Err(err)) => Err(ProgramError::NotStarted(format!(
                "can not read the program: {err}"
            ))),
            None => Err(ProgramError::NotStarted(String::from(
                "the program has no output",
            ))),
        }
    }
}

impl StartProgram for DirectPrograms {
    fn run(
        &self,
        command: &ProgramCommand,
        until: Instant,
        max_output: usize,
    ) -> Result<RunOutput, ProgramError> {
        run_once(&self.login_env, command, until, max_output)
    }

    fn start(
        &self,
        command: &ProgramCommand,
    ) -> Result<Box<dyn RunningProgram>, ProgramError> {
        let program = self.start_program(command)?;

        Ok(Box::new(program))
    }
}

/// A program started directly, with its input and output open.
///
/// A thread reads its output line by line, so a line can be waited for
/// with a time limit.
pub(crate) struct DirectProgram {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    grace: Duration,
    is_stopped: bool,
}

impl DirectProgram {
    /// Whether the program ended within `time`. An ended program is
    /// reaped, so it leaves nothing behind.
    fn ends_within(&mut self, time: Duration) -> bool {
        wait_with_limit(&mut self.child, time).is_some()
    }

    /// Asks the program to stop with `SIGTERM`.
    #[cfg(unix)]
    fn ask_to_stop(&self) {
        let pid = self.child.id();
        let Ok(raw_pid) = i32::try_from(pid) else {
            log::warn!("the agent program {pid} has no process id to signal");
            return;
        };

        if let Err(err) = kill(Pid::from_raw(raw_pid), Signal::SIGTERM) {
            log::warn!("cannot ask the agent program {pid} to stop: {err}");
        }
    }

    /// Asks the program to stop; without `SIGTERM` there is no way to ask,
    /// so it is killed after the grace time.
    #[cfg(not(unix))]
    fn ask_to_stop(&self) {}
}

#[cfg(test)]
impl DirectProgram {
    /// Whether the program has ended.
    fn has_ended(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl RunningProgram for DirectProgram {
    fn send_line(&mut self, line: &str) -> Result<(), ProgramError> {
        let Some(input) = self.input.as_mut() else {
            return Err(ProgramError::Ended);
        };

        input
            .write_all(line.as_bytes())
            .and_then(|()| input.write_all(b"\n"))
            .and_then(|()| input.flush())
            .map_err(|err| ProgramError::NotWritten(err.to_string()))
    }

    /// The time limit is kept even while the program writes without a
    /// pause.
    fn next_line(&mut self, until: Instant) -> LineOutput {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return LineOutput::TimedOut;
        }

        match self.lines.recv_timeout(left) {
            Ok(line) => LineOutput::Line(line),
            Err(RecvTimeoutError::Timeout) => LineOutput::TimedOut,
            Err(RecvTimeoutError::Disconnected) => LineOutput::Ended,
        }
    }

    fn stop(&mut self) {
        if self.is_stopped {
            return;
        }
        self.is_stopped = true;

        // A program that serves its input, such as an app server,
        // ends when the input closes.
        self.input = None;
        if self.ends_within(self.grace) {
            return;
        }

        self.ask_to_stop();
        if self.ends_within(self.grace) {
            return;
        }

        let pid = self.child.id();
        log::warn!("the agent program {pid} did not stop; killing it");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for DirectProgram {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Sends each line of `output` to `lines` until the output closes or no
/// one waits for the lines any more. A line that is not UTF-8 is sent
/// with its bad bytes replaced.
fn read_lines(output: ChildStdout, lines: &Sender<String>) {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();

    while matches!(output.read_until(b'\n', &mut line), Ok(read) if read > 0) {
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end_matches(['\n', '\r']).to_string();
        if lines.send(text).is_err() {
            return;
        }
        line.clear();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{agent, is_running, login_env, named, with};

    /// A short grace, so a program that does not stop is killed soon.
    const SHORT_GRACE: Duration = Duration::from_millis(100);

    fn start(
        folder: &TempDir,
        command: &ProgramCommand,
        grace: Duration,
    ) -> DirectProgram {
        DirectPrograms::with_grace(login_env(folder), grace)
            .start_program(command)
            .unwrap_or_else(|reason| panic!("the program starts: {reason}"))
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    fn line(text: &str) -> LineOutput {
        LineOutput::Line(String::from(text))
    }

    #[test]
    fn the_program_gets_its_arguments_variables_and_lines() {
        let folder = TempDir::new("program-talk");
        let command = with(
            &agent(
                &folder,
                "read request\n\
                 echo \"args: $*\"\n\
                 echo \"home: $CODEX_HOME\"\n\
                 echo \"got: $request\"",
            ),
            &["-s", "read only"],
            &[("CODEX_HOME", "/made/up/.codex-work")],
        );
        let mut program = start(&folder, &command, STOP_GRACE);

        let sent = program.send_line("{\"id\":1}");
        let answers = [
            program.next_line(soon()),
            program.next_line(soon()),
            program.next_line(soon()),
            program.next_line(soon()),
        ];
        program.stop();

        assert_eq!(sent, Ok(()));
        assert_eq!(
            answers,
            [
                line("args: -s read only"),
                line("home: /made/up/.codex-work"),
                line("got: {\"id\":1}"),
                LineOutput::Ended,
            ]
        );
        assert!(program.has_ended());
    }

    /// The program runs in the home folder, whose copy of the environment
    /// it gets, and sees `PWD` naming it, and no `OLDPWD`, also when the
    /// command gives one.
    #[test]
    fn the_program_sees_pwd_of_the_home_folder_and_no_oldpwd() {
        let folder = TempDir::new("program-pwd");
        let home = folder.path().display().to_string();
        let pwd = named("printenv", &["PWD"]);
        let oldpwd =
            with(&named("printenv", &[]), &["OLDPWD"], &[("OLDPWD", &home)]);
        let mut pwd = start(&folder, &pwd, STOP_GRACE);
        let mut oldpwd = start(&folder, &oldpwd, STOP_GRACE);

        let answers = [pwd.next_line(soon()), oldpwd.next_line(soon())];
        pwd.stop();
        oldpwd.stop();

        assert_eq!(answers, [line(&home), LineOutput::Ended]);
    }

    #[test]
    fn a_program_that_ends_when_its_input_closes_is_not_killed() {
        let folder = TempDir::new("program-input");
        let marker = folder.path().join("ended");
        let command = agent(
            &folder,
            &format!(
                "trap 'echo asked >> \"{}\"' TERM\n\
                 while read line; do :; done\n\
                 echo input-closed >> \"{}\"",
                marker.display(),
                marker.display()
            ),
        );
        let mut program = start(&folder, &command, Duration::from_secs(5));

        program.stop();

        assert!(program.has_ended());
        let ended = std::fs::read_to_string(&marker).unwrap_or_default();
        assert_eq!(ended.trim(), "input-closed");
    }

    #[test]
    fn a_program_that_ignores_its_input_is_asked_to_stop() {
        let folder = TempDir::new("program-term");
        let marker = folder.path().join("asked");
        let command = agent(
            &folder,
            &format!(
                "trap 'echo asked > \"{}\"; exit 0' TERM\n\
                 while :; do sleep 0.05; done",
                marker.display()
            ),
        );
        let mut program = start(&folder, &command, Duration::from_secs(2));

        program.stop();

        assert!(program.has_ended());
        let asked = std::fs::read_to_string(&marker).unwrap_or_default();
        assert_eq!(asked.trim(), "asked");
    }

    #[test]
    fn a_program_that_will_not_stop_is_killed() {
        let folder = TempDir::new("program-kill");
        let command = agent(&folder, "trap '' TERM\nexec sleep 30");
        let mut program = start(&folder, &command, SHORT_GRACE);
        let started = Instant::now();

        program.stop();

        assert!(program.has_ended());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_program_that_writes_nothing_times_out() {
        let folder = TempDir::new("program-silent");
        let command = agent(&folder, "exec sleep 30");
        let mut program = start(&folder, &command, SHORT_GRACE);
        let started = Instant::now();

        let output =
            program.next_line(Instant::now() + Duration::from_millis(100));
        program.stop();

        assert_eq!(output, LineOutput::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(program.has_ended());
    }

    #[test]
    fn a_dropped_program_is_stopped() {
        let folder = TempDir::new("program-drop");
        let command = agent(&folder, "echo $$\nexec sleep 30");
        let mut program = start(&folder, &command, SHORT_GRACE);

        let LineOutput::Line(pid) = program.next_line(soon()) else {
            panic!("the program tells its process id");
        };
        assert!(is_running(&pid));
        drop(program);

        assert!(!is_running(&pid));
    }

    /// A program found on the `PATH` of the login shell starts by its
    /// name.
    #[test]
    fn a_program_is_found_on_the_path_of_the_login_shell() {
        let folder = TempDir::new("program-by-name");
        let mut program =
            start(&folder, &named("sh", &["-c", "echo found"]), SHORT_GRACE);

        let output = program.next_line(soon());
        program.stop();

        assert_eq!(output, line("found"));
    }

    #[test]
    fn a_program_that_is_not_found_does_not_start() {
        let folder = TempDir::new("program-missing");
        let programs = DirectPrograms::new(login_env(&folder));

        let result = programs.start(&named("otty-no-such-agent", &[]));

        let reason = match result {
            Err(ProgramError::NotStarted(reason)) => reason,
            Err(other) => panic!("not started, not {other:?}"),
            Ok(_) => panic!("the program is not found"),
        };
        assert!(
            reason.starts_with("can not run the program otty-no-such-agent"),
            "{reason}"
        );
    }

    #[test]
    fn a_talk_goes_line_by_line() {
        let folder = TempDir::new("plugin-talk");
        let programs = DirectPrograms::new(login_env(&folder));
        let command = agent(&folder, "read line\necho \"got: $line\"");

        let mut talk = programs.start(&command).expect("a talk");
        let sent = talk.send_line("ping");
        let answers = [talk.next_line(soon()), talk.next_line(soon())];
        talk.stop();

        assert_eq!(sent, Ok(()));
        assert_eq!(answers, [line("got: ping"), LineOutput::Ended]);
    }
}
