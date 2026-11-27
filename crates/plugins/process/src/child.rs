//! The plugin process as a child of OTTY: started in a process group of
//! its own, so a stop kills it with every program it started; reaped on a
//! thread of its own, never under a lock; and stopped politely when OTTY
//! quits, its group killed after it in any case.
//!
//! The children are started from one long-lived thread. On Linux the
//! plugin process asks to die with its parent (`PR_SET_PDEATHSIG`), and
//! Linux counts the thread that started it as the parent: a short-lived
//! thread would take the process down with it. The process is told
//! OTTY's process id in [`PARENT_PID_VARIABLE`], to tell whether OTTY died
//! before it asked.

use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{io, thread};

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
    child: Mutex<Child>,
    id: u32,
}

impl ChildProcess {
    /// Kills the process and its whole process group at once; the group
    /// outlives a leader that ended, so this also stops what it started.
    pub(crate) fn kill(&self) {
        #[cfg(unix)]
        {
            use nix::sys::signal::{Signal, killpg};
            use nix::unistd::Pid;

            if let Ok(id) = i32::try_from(self.id) {
                let _ = killpg(Pid::from_raw(id), Signal::SIGKILL);
                return;
            }
        }

        let _ = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .kill();
    }

    /// The exit code of the process once it ended, waiting up to `wait`
    /// for it; `None` while it runs or when it ended by a signal. It does
    /// not reap a process that still runs.
    pub(crate) fn exit_code_within(&self, wait: Duration) -> Option<i32> {
        let started = Instant::now();
        let mut child =
            self.child.lock().unwrap_or_else(PoisonError::into_inner);

        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.code(),
                Ok(None) if started.elapsed() < wait => thread::sleep(POLL),
                _ => return None,
            }
        }
    }

    /// Reaps the process on a thread of its own, once it ended.
    pub(crate) fn reap_later(self: Arc<Self>) {
        let started = thread::Builder::new()
            .name("otty-plugin-reaper".to_string())
            .spawn(move || {
                let status = self
                    .child
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .wait();
                log::info!("the plugin process {} ended: {status:?}", self.id);
            });

        if let Err(error) = started {
            log::warn!("no thread reaps the plugin process: {error}");
        }
    }

    /// Waits up to `grace` for the process to end by itself, as after its
    /// stdin closed, then kills its group, whether it ended or not, so no
    /// program it started outlives OTTY, and reaps it.
    pub(crate) fn stop_within(&self, grace: Duration) {
        let _ = self.exit_code_within(grace);

        self.kill();
        let _ = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .wait();
    }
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

        let started = thread::Builder::new()
            .name("otty-plugin-spawner".to_string())
            .spawn(move || {
                for work in received {
                    let _ = work.started.send(spawn(&work.program, &work.args));
                }
            });
        if let Err(error) = started {
            log::warn!("no thread starts the plugin process: {error}");
        }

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
            child: Mutex::new(child),
            id,
        }),
        input,
        output,
    })
}
