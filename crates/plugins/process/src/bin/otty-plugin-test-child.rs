//! The test child process of the restart tests of `otty-plugin-process`:
//! it speaks the channel of the plugin process with made-up answers and
//! runs no plugin. It tells OTTY when it begins each request, and before
//! each long wait, as the real process does. A `detect` or `version` call
//! behaves by the folder of its profile:
//!
//! - `exit`: the process ends; `crash`: it aborts;
//! - `crash-when-3`: it aborts once three calls are running;
//! - `until-stop`: the call never answers, and the process lives until it
//!   is stopped;
//! - `hang`: the call never answers;
//! - `slow`: a host operation says it may wait up to 3 s, then the call
//!   answers after 2.5 s, past the 2 s a quick call has by itself in the
//!   tests;
//! - `exit-later`: the call answers, then the process ends with nothing
//!   running;
//! - `crash-at-next-load`: the call answers, and the process aborts when
//!   the next load arrives, before it begins it;
//! - `close-input`: the process closes its stdin, then the call answers,
//!   and the process lives on, so OTTY can no longer write to it. It
//!   closes before it answers so the next write is sure to fail;
//! - `stop-reading`: the call answers, then the process reads no more
//!   requests and lives on with its stdin open, so OTTY's next request
//!   waits in the pipe and is never begun;
//! - a folder that starts with `late`: the answer comes after 300 ms, so
//!   answers come in another order than the calls.
//!
//! A process that no longer reads its stdin, after `close-input` or
//! `stop-reading`, lives until it is killed or the test that started it
//! ends, so a failed test leaves it behind for no longer than itself.
//!
//! Any other folder answers at once: `detect` that the profile is found,
//! `version` the folder itself, or for the folder `pid` the process id of
//! the child, so a test can kill a child it no longer waits for. `read-spend` asks OTTY the price of the
//! model `m` and answers it as the count of records seen. A plugin whose
//! manifest names `crash-on-load` aborts the process while it loads. A
//! call of a plugin it did not load is refused, so a test sees that a new
//! process loaded the plugins again. Started with `--other-build` it says
//! it is another build than OTTY and exits; with `--exit-86` it exits with
//! that code at once, saying nothing.

use std::collections::{HashMap, HashSet};
use std::io::{self, Stdout};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use otty_plugin_host::CallError;
use otty_plugin_host::agents::agent::{
    Profile, ProfileStatus, ReadError, RecordCounts, Spend,
};
use otty_plugin_host::agents::prices::ModelPrice;
use otty_plugin_process::frame::{read_frame, write_frame};
use otty_plugin_process::message::{
    AgentCall, FromProcess, LoadAnswer, PartCall, Request, ToProcess,
};
use otty_plugin_process::{Refusal, VERSION_MISMATCH_EXIT};

/// The prices OTTY was asked for, by question, waiting for their answer.
type PriceWaits = Arc<Mutex<HashMap<u64, Sender<Option<ModelPrice>>>>>;

/// How the child answers OTTY.
struct Answering {
    out: Arc<Mutex<Stdout>>,
    prices: PriceWaits,
    running: Mutex<usize>,
    started: Condvar,
}

impl Answering {
    fn send(&self, message: &FromProcess) {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);

        write_frame(&mut *out, message).expect("OTTY reads the answers");
    }

    fn answer(&self, id: u64, value: serde_json::Value) {
        self.send(&FromProcess::Answer { id, value });
    }

    /// Begins the call `id`: OTTY is told, and the running calls counted.
    fn begin(&self, id: u64) {
        self.send(&FromProcess::Began { id });

        let mut running =
            self.running.lock().unwrap_or_else(PoisonError::into_inner);
        *running += 1;
        self.started.notify_all();
    }

    /// Waits until `count` calls run.
    fn wait_for_running(&self, count: usize) {
        let mut running =
            self.running.lock().unwrap_or_else(PoisonError::into_inner);

        while *running < count {
            running = self
                .started
                .wait(running)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Answers the call `id` of `call`, behaving as its profile's folder
    /// asks.
    fn call(&self, id: u64, call: &AgentCall, profile: &Profile) {
        let value = match call {
            AgentCall::Version { .. } if profile.folder == "pid" => {
                let pid = std::process::id().to_string();
                serde_json::json!(Ok::<_, CallError>(Some(pid)))
            },
            AgentCall::Version { .. } => serde_json::json!(Ok::<_, CallError>(
                Some(profile.folder.clone())
            )),
            AgentCall::ReadSpend { .. } => self.priced_spend(id),
            _ => serde_json::json!(Ok::<_, CallError>(ProfileStatus::Found)),
        };

        match profile.folder.as_str() {
            "exit" => std::process::exit(3),
            "crash" => std::process::abort(),
            "crash-when-3" => {
                self.wait_for_running(3);
                std::process::abort();
            },
            "hang" | "until-stop" => loop {
                thread::park();
            },
            "slow" => {
                self.send(&FromProcess::Waiting {
                    id,
                    up_to: Duration::from_secs(3),
                });
                thread::sleep(Duration::from_millis(2500));
            },
            folder if folder.starts_with("late") => {
                thread::sleep(Duration::from_millis(300));
            },
            _ => {},
        }
        self.answer(id, value);
    }

    /// Asks OTTY the price of the model `m` while the call `id` runs, and
    /// gives its input price as the count of records seen.
    fn priced_spend(&self, id: u64) -> serde_json::Value {
        let (sender, answer) = mpsc::channel();
        self.prices
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, sender);

        self.send(&FromProcess::PriceAsked {
            id,
            ask: id,
            model: "m".to_string(),
            provider: None,
        });
        let price = answer.recv().ok().flatten();

        let spend = Spend {
            answers: Vec::new(),
            records: RecordCounts {
                seen: price.map_or(0, |price| price.standard.input),
                understood: 0,
                version: None,
                missing: Vec::new(),
                fields: Vec::new(),
            },
        };
        serde_json::json!(Ok::<_, CallError>(Ok::<_, ReadError>(spend)))
    }
}

fn main() {
    close_inherited_fds();

    let is_other_build = std::env::args().any(|arg| arg == "--other-build");
    let exits_86 = std::env::args().any(|arg| arg == "--exit-86");
    let mut input = io::stdin().lock();
    let answering = Arc::new(Answering {
        out: Arc::new(Mutex::new(io::stdout())),
        prices: Arc::default(),
        running: Mutex::new(0),
        started: Condvar::new(),
    });
    let mut loaded = HashSet::new();
    let mut crashes_at_next_load = false;

    loop {
        // OTTY closed the channel: the child ends, as the real process.
        let Some(message) =
            read_frame::<ToProcess>(&mut input).expect("OTTY's requests")
        else {
            return;
        };
        let id = message.id;

        match message.request {
            Request::Start { .. } if exits_86 => {
                std::process::exit(VERSION_MISMATCH_EXIT);
            },
            Request::Start { .. } if is_other_build => {
                answering.send(&FromProcess::Mismatch {
                    process_build: "another".to_string(),
                });
                std::process::exit(VERSION_MISMATCH_EXIT);
            },
            Request::Load {
                plugin, manifest, ..
            } => {
                if crashes_at_next_load {
                    std::process::abort();
                }
                answering.send(&FromProcess::Began { id });
                if manifest.contains("crash-on-load") {
                    std::process::abort();
                }
                loaded.insert(plugin);
                let answer = LoadAnswer {
                    has_language_receiver: false,
                };
                answering
                    .answer(id, serde_json::json!(Ok::<_, Refusal>(answer)));
            },
            Request::Unload { plugin } => {
                loaded.remove(&plugin);
            },
            Request::PriceAnswer { ask, price } => {
                let waiting = answering
                    .prices
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&ask);
                if let Some(waiting) = waiting {
                    let _ = waiting.send(price);
                }
            },
            Request::Call {
                batch,
                call: PartCall::Agent(call),
            } => {
                if !loaded.contains(&batch.plugin) {
                    let reason = Refusal::NotLoaded(batch.plugin);
                    answering.send(&FromProcess::Refused { id, reason });
                    continue;
                }
                let profile = match &call {
                    AgentCall::Detect { profile }
                    | AgentCall::Version { profile }
                    | AgentCall::ReadSpend { profile, .. } => profile.clone(),
                    _ => continue,
                };
                answering.begin(id);
                // The reader itself answers and ends, before it reads
                // another request, so nothing else has begun when it ends.
                if profile.folder == "crash-at-next-load" {
                    crashes_at_next_load = true;
                    let found = Ok::<_, CallError>(ProfileStatus::Found);
                    answering.answer(id, serde_json::json!(found));
                    continue;
                }
                if profile.folder == "exit-later" {
                    let found = Ok::<_, CallError>(ProfileStatus::Found);
                    answering.answer(id, serde_json::json!(found));
                    std::process::exit(0);
                }
                // The reader itself closes its stdin, so no read holds the
                // pipe open. It closes it before it answers: the test sends
                // its next request once the answer comes, and that write
                // must fail, not wait in the pipe of a process that no
                // longer reads it.
                if profile.folder == "close-input" {
                    close_stdin();
                    let found = Ok::<_, CallError>(ProfileStatus::Found);
                    answering.answer(id, serde_json::json!(found));
                    live_until_the_test_ends();
                }
                // The reader itself answers and then reads no more, with
                // its stdin left open: OTTY's next write succeeds, and the
                // request it wrote is never begun.
                if profile.folder == "stop-reading" {
                    let found = Ok::<_, CallError>(ProfileStatus::Found);
                    answering.answer(id, serde_json::json!(found));
                    live_until_the_test_ends();
                }
                let answering = Arc::clone(&answering);
                thread::spawn(move || answering.call(id, &call, &profile));
            },
            Request::Start { .. } => {
                answering.answer(id, serde_json::json!(Ok::<(), Refusal>(())));
            },
            Request::EndBatch { .. } => {},
            _ => answering.answer(id, serde_json::Value::Null),
        }
    }
}

/// Closes every file descriptor the child got past stdin, stdout and
/// stderr. On macOS the standard library makes a pipe and marks it
/// close-on-exec in two steps, so a child that a test beside this one
/// starts in between inherits that test's pipe ends and holds them open:
/// OTTY then does not see that test's child crash or close its stdin.
fn close_inherited_fds() {
    #[cfg(unix)]
    {
        let inherited: Vec<i32> = std::fs::read_dir("/dev/fd")
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
            .filter(|fd| *fd > 2)
            .collect();

        for fd in inherited {
            let _ = nix::unistd::close(fd);
        }
    }
}

/// Lives on without reading OTTY's requests until the test process that
/// started the child ends, which a child that no longer reads its stdin
/// does not hear of otherwise; then exits.
fn live_until_the_test_ends() -> ! {
    #[cfg(unix)]
    {
        let test = std::os::unix::process::parent_id();

        while std::os::unix::process::parent_id() == test {
            thread::sleep(Duration::from_millis(200));
        }
    }

    std::process::exit(0)
}

/// Closes the child's stdin, so OTTY's next write to it fails.
fn close_stdin() {
    #[cfg(unix)]
    {
        let _ = nix::unistd::close(0);
    }
}
