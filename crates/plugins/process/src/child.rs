//! The plugin process as a child of OTTY: started in a process group of
//! its own, so a stop kills it with every program it started; reaped on a
//! thread of its own, never under a lock; and stopped politely when OTTY
//! quits, its group killed after it in any case.
//!
//! A process that ended is reaped only after its group was killed. Until
//! it is reaped it holds its process id, and so its group's number; once
//! reaped, the system may give that number to an unrelated process, and a
//! kill of the group could hit it. So asking whether the process ended
//! does not reap it, and the kill and the reap take the same lock.
//!
//! The children are started from one long-lived thread. On Linux the
//! plugin process asks to die with its parent (`PR_SET_PDEATHSIG`), and
//! Linux counts the thread that started it as the parent: a short-lived
//! thread would take the process down with it. The process is told
//! OTTY's process id in [`PARENT_PID_VARIABLE`], to tell whether OTTY died
//! before it asked.

use std::path::{Path, PathBuf};
use std::process::{
    Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio,
};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{io, thread};

use crate::named_thread::spawn_or_warn;

/// The variable that tells the plugin process OTTY's process id.
pub const PARENT_PID_VARIABLE: &str = "OTTY_PLUGIN_HOST_PARENT";

/// How often a child that is asked to stop is asked whether it ended.
const POLL: Duration = Duration::from_millis(20);

/// A started plugin process and its pipes.
pub(crate) struct StartedChild {
    child: Arc<ChildProcess>,
    input: ChildStdin,
    output: ChildStdout,
}

impl StartedChild {
    /// The process, its stdin, where OTTY writes, and its stdout, where
    /// OTTY reads.
    pub(crate) fn into_parts(
        self,
    ) -> (Arc<ChildProcess>, ChildStdin, ChildStdout) {
        (self.child, self.input, self.output)
    }
}

/// A plugin process OTTY started.
pub(crate) struct ChildProcess {
    leader: Mutex<Leader>,
    id: u32,
}

impl ChildProcess {
    /// Kills the process and its whole process group at once; the group
    /// outlives a leader that ended, so this also stops what it started.
    /// A process already reaped is not signalled: its number may belong
    /// to another process by now.
    pub(crate) fn kill(&self) {
        let mut leader = self.leader();
        if leader.reaped.is_some() {
            return;
        }

        #[cfg(unix)]
        {
            use nix::sys::signal::{Signal, killpg};
            use nix::unistd::Pid;

            if let Ok(id) = i32::try_from(self.id) {
                let _ = killpg(Pid::from_raw(id), Signal::SIGKILL);
                return;
            }
        }

        let _ = leader.child.kill();
    }

    /// The exit code of the process once it ended, waiting up to `wait`
    /// for it; `None` while it runs or when it ended by a signal. It does
    /// not reap the process, so its group can still be killed safely.
    pub(crate) fn exit_code_within(&self, wait: Duration) -> Option<i32> {
        let started = Instant::now();

        loop {
            let state = self.leader().state(self.id);
            match state {
                Ok(LeaderState::Ended { code }) => return code,
                Ok(LeaderState::Running) if started.elapsed() < wait => {
                    thread::sleep(POLL);
                },
                _ => return None,
            }
        }
    }

    /// Reaps the process on a thread of its own, once it ended. Call it
    /// only after [`Self::kill`].
    pub(crate) fn reap_later(self: Arc<Self>) {
        spawn_or_warn(
            "otty-plugin-reaper",
            "reaps the plugin process",
            move || {
                let status = self.leader().reap();
                log::info!("the plugin process {} ended: {status:?}", self.id);
            },
        );
    }

    /// Waits up to `grace` for the process to end by itself, as after its
    /// stdin closed, then kills its group, whether it ended or not, so no
    /// program it started outlives OTTY, and reaps it last.
    pub(crate) fn stop_within(&self, grace: Duration) {
        let _ = self.exit_code_within(grace);

        self.kill();
        let _ = self.leader().reap();
    }

    fn leader(&self) -> MutexGuard<'_, Leader> {
        self.leader.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The plugin process behind the lock that keeps its kill and its reap
/// in order: how it ended, once it was reaped.
struct Leader {
    child: Child,
    reaped: Option<ExitStatus>,
}

impl Leader {
    /// Whether the process runs or ended, and its exit code if it ended.
    /// On Unix this does not reap it.
    fn state(&mut self, id: u32) -> io::Result<LeaderState> {
        if let Some(status) = self.reaped {
            return Ok(LeaderState::Ended {
                code: status.code(),
            });
        }

        #[cfg(unix)]
        {
            state_without_reaping(id)
        }

        #[cfg(not(unix))]
        {
            let _ = id;
            match self.child.try_wait()? {
                Some(status) => {
                    self.reaped = Some(status);
                    Ok(LeaderState::Ended {
                        code: status.code(),
                    })
                },
                None => Ok(LeaderState::Running),
            }
        }
    }

    /// Waits for the process to end and reaps it; once reaped, how it
    /// ended is kept and the process is never signalled again.
    fn reap(&mut self) -> io::Result<ExitStatus> {
        if let Some(status) = self.reaped {
            return Ok(status);
        }

        let status = self.child.wait()?;

        self.reaped = Some(status);
        Ok(status)
    }
}

/// Whether the plugin process runs or ended.
enum LeaderState {
    Running,
    /// It ended: its exit code, or `None` when a signal ended it.
    Ended {
        code: Option<i32>,
    },
}

/// One child to start, and where its start is answered.
struct SpawnWork {
    program: PathBuf,
    args: Vec<String>,
    started: Sender<io::Result<StartedChild>>,
}

/// The long-lived thread that starts the plugin processes.
pub(crate) struct Spawner {
    works: Mutex<Sender<SpawnWork>>,
}

impl Spawner {
    /// The thread, started now; it ends when the spawner is dropped.
    pub(crate) fn new() -> Self {
        let (works, received) = mpsc::channel::<SpawnWork>();

        spawn_or_warn(
            "otty-plugin-spawner",
            "starts the plugin process",
            move || {
                for work in received {
                    let _ = work.started.send(spawn(&work.program, &work.args));
                }
            },
        );

        Self {
            works: Mutex::new(works),
        }
    }

    /// Starts `program` with `args` on the spawner's thread.
    pub(crate) fn start(
        &self,
        program: &Path,
        args: &[String],
    ) -> io::Result<StartedChild> {
        let (started, answer) = mpsc::channel();
        let work = SpawnWork {
            program: program.to_path_buf(),
            args: args.to_vec(),
            started,
        };

        let sent = self
            .works
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(work);
        if sent.is_err() {
            return Err(io::Error::other("the spawner stopped"));
        }
        answer
            .recv()
            .unwrap_or_else(|_| Err(io::Error::other("the spawner stopped")))
    }
}

/// Starts `program` with `args`: its stdin and stdout piped to OTTY, its
/// stderr OTTY's own, so what it logs, even a failed allocation, reaches
/// OTTY's terminal or journal, and OTTY's process id in its environment.
/// On Unix it leads a process group of its own.
fn spawn(program: &Path, args: &[String]) -> io::Result<StartedChild> {
    let mut command = Command::new(program);
    command
        .args(args)
        .env(PARENT_PID_VARIABLE, std::process::id().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        command.process_group(0);
    }

    let mut child = command.spawn()?;
    let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(io::Error::other("the plugin process has no pipes"));
    };

    let id = child.id();
    Ok(StartedChild {
        child: Arc::new(ChildProcess {
            leader: Mutex::new(Leader {
                child,
                reaped: None,
            }),
            id,
        }),
        input,
        output,
    })
}

/// Whether the child process `id` runs or ended, read with `waitid` and
/// `WNOWAIT`: an ended process stays a zombie, unreaped, so its process
/// id and its group's number stay taken until it is reaped.
#[cfg(unix)]
fn state_without_reaping(id: u32) -> io::Result<LeaderState> {
    use nix::libc;

    let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    // SAFETY: `siginfo_t` is a plain C struct, valid when all zero; a
    // child that has not ended leaves it so.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };

    // SAFETY: `info` is a valid `siginfo_t` that outlives the call.
    let result = unsafe { libc::waitid(libc::P_PID, id, &mut info, flags) };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `waitid` filled `info` for a child that ended, or left it
    // all zero; both make its process id and status fields readable.
    let (pid, status) = unsafe { (info.si_pid(), info.si_status()) };
    if pid == 0 {
        return Ok(LeaderState::Running);
    }

    let code = (info.si_code == libc::CLD_EXITED).then_some(status);
    Ok(LeaderState::Ended { code })
}

#[cfg(all(test, unix))]
mod tests {
    use std::io::{BufRead, BufReader};

    use nix::errno::Errno;
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;

    use super::*;

    /// Long enough for a short shell script to end, short enough to fail
    /// fast when it does not.
    const LONG_WAIT: Duration = Duration::from_secs(5);

    #[test]
    fn exit_code_within_leaves_an_ended_process_unreaped() {
        let child = start_shell("exit 7");

        let code = child.exit_code_within(LONG_WAIT);
        let held = is_held(child.id);
        child.stop_within(Duration::ZERO);

        assert_eq!(code, Some(7));
        assert!(held, "the ended process was reaped before its group died");
        assert!(!is_held(child.id), "stop_within did not reap the process");
    }

    #[test]
    fn exit_code_within_still_reports_the_code_after_the_reap() {
        let child = start_shell("exit 3");

        let before = child.exit_code_within(LONG_WAIT);
        child.stop_within(Duration::ZERO);
        let after = child.exit_code_within(Duration::ZERO);

        assert_eq!(before, Some(3));
        assert_eq!(after, Some(3));
    }

    #[test]
    fn exit_code_within_reports_no_code_for_a_signal() {
        let child = start_shell("kill -9 $$");

        let code = child.exit_code_within(LONG_WAIT);
        let held = is_held(child.id);
        child.stop_within(Duration::ZERO);

        assert_eq!(code, None);
        assert!(held, "the killed process was reaped before its group died");
    }

    #[test]
    fn exit_code_within_reports_none_while_the_process_runs() {
        let child = start_shell("sleep 30");

        let code = child.exit_code_within(Duration::from_millis(50));
        let held = is_held(child.id);
        child.stop_within(Duration::ZERO);

        assert_eq!(code, None);
        assert!(held);
        assert!(!is_held(child.id), "stop_within did not end the process");
    }

    #[test]
    fn kill_after_the_leader_exited_kills_what_it_started() {
        let args = ["-c".to_owned(), "sleep 30 & echo $!; exit 0".to_owned()];
        let started =
            spawn(Path::new("/bin/sh"), &args).expect("the shell starts");
        let (child, _input, output) = started.into_parts();
        let mut line = String::new();
        BufReader::new(output)
            .read_line(&mut line)
            .expect("the shell tells the id of its program");
        let grandchild: i32 = line.trim().parse().expect("the id is a number");

        let code = child.exit_code_within(LONG_WAIT);
        child.kill();
        let gone = is_gone_within(grandchild, LONG_WAIT);
        let _ = kill(Pid::from_raw(grandchild), Signal::SIGKILL);
        child.stop_within(Duration::ZERO);

        assert_eq!(code, Some(0));
        assert!(gone, "the program the leader started outlived the kill");
    }

    /// `script` run by `/bin/sh` as a plugin process.
    fn start_shell(script: &str) -> Arc<ChildProcess> {
        let args = ["-c".to_owned(), script.to_owned()];
        let started =
            spawn(Path::new("/bin/sh"), &args).expect("the shell starts");
        let (child, _input, _output) = started.into_parts();

        child
    }

    /// Whether the process `id` still holds its number: it runs, or it
    /// ended and was not reaped yet.
    fn is_held(id: u32) -> bool {
        let id = i32::try_from(id).expect("a process id fits an i32");

        kill(Pid::from_raw(id), None).is_ok()
    }

    /// Whether the process `id`, not a child of the test, is gone within
    /// `wait`; its new parent reaps it.
    fn is_gone_within(id: i32, wait: Duration) -> bool {
        let started = Instant::now();

        while started.elapsed() < wait {
            if kill(Pid::from_raw(id), None) == Err(Errno::ESRCH) {
                return true;
            }
            thread::sleep(POLL);
        }

        false
    }
}
