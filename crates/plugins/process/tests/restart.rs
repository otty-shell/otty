//! The plugin process as OTTY watches it, with a test child process in
//! place of `otty --plugin-host` (issue 01 of spec
//! 2026-11-27-plugins-on-trust): restart on exit, on a crash, on a hung
//! call and on a process that stops reading, the plugins loaded again,
//! only the certain culprit blamed and paused while the others keep
//! working, the limit of stops, a plugin that crashes while it loads,
//! another build of OTTY, and the prices a part asks OTTY for while it
//! reads.
//!
//! The tests use OTTY's own deadlines, which none of them waits for; only
//! those that wait for a deadline to pass use short ones.

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use otty_plugin_host::agents::agent::{
    PlaceItem, PlaceKind, Profile, ProfileStatus,
};
use otty_plugin_host::agents::prices::{
    ModelPrice, PriceList, ProviderRef, TokenPrices,
};
use otty_plugin_host::{CallError, FileInfo};
use otty_plugin_manifest::{Environment, Manifest, PartRef};
use otty_plugin_process::{
    CalledPart, EngineSetup, PartCallError, PluginLoadError, PluginProcess,
    ProcessCommand, ProcessDeadlines, RunningPlugin,
};
use otty_plugin_types::{PluginFailureKind, ProcessStop};

/// The deadline of a quick call in the tests that wait for deadlines; it
/// may run twice that.
const QUICK: Duration = Duration::from_secs(1);

/// How long the process may take to begin a request in the tests that
/// wait for deadlines.
const BEGIN: Duration = Duration::from_secs(2);

/// A price list that prices every model at `input` for its input.
struct FixedPrices {
    input: u64,
}

impl PriceList for FixedPrices {
    fn price_of(
        &self,
        _model: &str,
        _provider: Option<ProviderRef>,
    ) -> Option<ModelPrice> {
        Some(ModelPrice {
            standard: TokenPrices {
                input: self.input,
                cached: 0,
                cache_written: 0,
                output: 0,
            },
            long_prompt: None,
        })
    }
}

/// The test child started with `args`, as the command of a process.
fn test_child(args: &[&str]) -> ProcessCommand {
    let child = PathBuf::from(env!("CARGO_BIN_EXE_otty-plugin-test-child"));
    let args = args.iter().map(|arg| arg.to_string()).collect();

    ProcessCommand::child(child, args)
}

/// The setup of the engine, which the test child does not use.
fn setup() -> EngineSetup {
    EngineSetup {
        compiled_folder: PathBuf::from("/nowhere/compiled"),
        shell: String::from("/bin/sh"),
        terminal_folder: PathBuf::from("/nowhere/terminal"),
        otty_zdotdirs: Vec::new(),
    }
}

/// A process started as the test child with `args`, watched with OTTY's
/// own deadlines.
fn process_with(args: &[&str]) -> PluginProcess {
    PluginProcess::new(test_child(args), setup())
}

/// A process started as the test child.
fn process() -> PluginProcess {
    process_with(&[])
}

/// A process started as the test child, watched with short deadlines for
/// the tests that wait for one to pass: [`QUICK`] for a quick call,
/// [`BEGIN`] to begin a request, 20 s to start and 5 s for other calls.
fn process_with_short_deadlines() -> PluginProcess {
    let deadlines = ProcessDeadlines::new(
        Duration::from_secs(20),
        BEGIN,
        QUICK,
        Duration::from_secs(5),
        Duration::from_secs(5),
        2,
    );

    PluginProcess::with_deadlines(test_child(&[]), setup(), deadlines)
}

/// The manifest of the plugin `id` with the agent parts `parts`.
fn manifest(id: &str, parts: &[&str]) -> Manifest {
    let mut text = format!(
        "[plugin]\nid = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\nwasm \
         = \"plugin.wasm\"\n"
    );
    for part in parts {
        text.push_str(&format!(
            "\n[[agents.agent]]\nid = \"{part}\"\nname = \"{part}\"\nicon = \
             \"a.svg\"\n"
        ));
    }

    Manifest::parse(&text).expect("a valid manifest")
}

/// The plugin `id` with the agent parts `parts`, loaded in `process`.
fn try_load(
    process: &PluginProcess,
    id: &str,
    parts: &[&str],
) -> Result<RunningPlugin, PluginLoadError> {
    let env = Environment::new(PathBuf::from("/home/test-user"));

    process.load_wasm(manifest(id, parts), b"made-up".to_vec(), &env)
}

/// The plugin `id` with the agent parts `parts`, loaded in `process`.
fn load(
    process: &PluginProcess,
    id: &str,
    parts: &[&str],
) -> Arc<RunningPlugin> {
    Arc::new(try_load(process, id, parts).expect("the child loads it"))
}

/// A profile of the agent part `agent` in `folder`, which tells the test
/// child how to behave.
fn profile(agent: &str, folder: &str) -> Profile {
    Profile {
        agent: agent.to_string(),
        folder: folder.to_string(),
        is_default: false,
    }
}

/// `detect` of the part `agent` of `plugin` for a profile in `folder`.
fn detect(
    plugin: &RunningPlugin,
    agent: &str,
    folder: &str,
) -> Result<ProfileStatus, PartCallError> {
    let mut batch = plugin.start_calls(&PartRef::agent(agent))?;

    batch.agent()?.detect(&profile(agent, folder))
}

/// `detect` through `part`, as Agents mode reads.
fn read(
    part: &CalledPart,
    folder: &str,
) -> Result<ProfileStatus, PluginFailureKind> {
    let agent = part.part().id().to_string();

    part.read("detect", |batch| {
        batch.agent()?.detect(&profile(&agent, folder))
    })
    .map_err(|failure| failure.kind())
}

/// Asks `detect` of the part `agent` of `plugin` until the process,
/// started again after a stop, answers it, or OTTY starts it no more. A
/// request sent to the ending process fails at once, so this waits for no
/// clock. The answer, or the last failure.
fn until_answered(
    process: &PluginProcess,
    plugin: &RunningPlugin,
    agent: &str,
) -> Result<ProfileStatus, PartCallError> {
    let mut last = detect(plugin, agent, "home");

    for _ in 0..100 {
        if last.is_ok() || process.health().stop().is_some() {
            break;
        }
        last = detect(plugin, agent, "home");
    }
    last
}

/// The process id of the test child that runs `plugin` now, which is also
/// the number of its process group.
fn child_pid(plugin: &RunningPlugin) -> Pid {
    let mut batch = plugin
        .start_calls(&PartRef::agent("agent"))
        .expect("the part is there");
    let pid = batch
        .agent()
        .and_then(|mut agent| agent.version(&profile("agent", "pid")))
        .expect("the child answers")
        .and_then(|pid| pid.parse().ok())
        .expect("the child tells its process id");

    Pid::from_raw(pid)
}

/// What `work` gives, on a thread of its own, if it gives it within
/// `limit`. Otherwise the test fails, a test that would wait forever,
/// and the test child `child`, whose process group is killed first, so
/// the failed test leaves no process behind and `work` ends with it.
fn within<T: Send + 'static>(
    limit: Duration,
    child: Pid,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (sender, result) = mpsc::channel();

    thread::spawn(move || {
        let _ = sender.send(work());
    });

    match result.recv_timeout(limit) {
        Ok(value) => value,
        Err(_) => {
            let _ = killpg(child, Signal::SIGKILL);
            panic!("the work did not end within {limit:?}");
        },
    }
}

/// The one call running when the process ends is its cause; the process
/// starts again with the plugin loaded.
#[test]
fn a_process_that_ends_fails_its_call_and_starts_again_with_its_plugins() {
    let process = process();
    let plugin = load(&process, "example", &["agent"]);

    let ended = detect(&plugin, "agent", "exit");
    let again = detect(&plugin, "agent", "home");

    assert!(
        matches!(ended, Err(PartCallError::ProcessCrashed(_))),
        "{ended:?}"
    );
    assert_eq!(again, Ok(ProfileStatus::Found));
}

#[test]
fn a_crash_fails_the_running_call_and_the_next_call_is_answered() {
    let process = process();
    let plugin = load(&process, "example", &["agent"]);

    let crashed = detect(&plugin, "agent", "crash");
    let again = detect(&plugin, "agent", "home");

    assert!(
        matches!(crashed, Err(PartCallError::ProcessCrashed(_))),
        "{crashed:?}"
    );
    assert_eq!(again, Ok(ProfileStatus::Found));
}

/// A quick call has [`QUICK`] from the moment the process began it; the
/// process is killed at twice that. The bound above is loose, for a busy
/// machine.
#[test]
fn a_hung_call_is_too_slow_and_the_process_starts_again() {
    let process = process_with_short_deadlines();
    let plugin = load(&process, "example", &["agent"]);
    let started = Instant::now();

    let hung = detect(&plugin, "agent", "hang");
    let took = started.elapsed();
    let again = detect(&plugin, "agent", "home");

    assert_eq!(
        hung,
        Err(PartCallError::Call(CallError::MissedDeadline(QUICK)))
    );
    assert!(took >= QUICK * 2, "{took:?}");
    assert!(took < Duration::from_secs(30), "{took:?}");
    assert_eq!(again, Ok(ProfileStatus::Found));
}

/// The reviewer's case: a quick call whose host operation runs a program
/// through a slow login shell for 2.5 s, past the 2 s the call has by
/// itself, lives, because the operation said before it began how long it
/// may wait.
#[test]
fn a_told_host_wait_keeps_a_long_call_alive() {
    let process = process_with_short_deadlines();
    let plugin = load(&process, "example", &["agent"]);

    let slow = detect(&plugin, "agent", "slow");

    assert_eq!(slow, Ok(ProfileStatus::Found));
}

/// The channel gives each answer to the thread whose request it answers,
/// whatever order the answers come in.
#[test]
fn each_answer_reaches_the_thread_that_asked() {
    let process = process();
    let plugin = load(&process, "example", &["agent"]);

    let askers: Vec<_> = ["late-1", "now-2", "late-3", "now-4"]
        .into_iter()
        .map(|folder| {
            let plugin = Arc::clone(&plugin);
            thread::spawn(move || {
                let mut batch = plugin
                    .start_calls(&PartRef::agent("agent"))
                    .expect("a listed part");
                let version = batch
                    .agent()
                    .expect("an agent part")
                    .version(&profile("agent", folder));
                (folder, version)
            })
        })
        .collect();

    for asker in askers {
        let (folder, version) = asker.join().expect("the asker");
        assert_eq!(version, Ok(Some(folder.to_string())));
    }
}

/// The reviewer's case: A crashes the process while B and C have calls
/// running. That stop blames nobody; the three then run one at a time, so
/// each next stop names A alone, and after three of them in five minutes
/// only A ends paused, every part of it, with the reason. B and C never
/// count a failure, and the one stop with no culprit stops no restart.
#[test]
fn only_the_plugin_that_crashes_ends_paused() {
    let process = process();
    let culprit = load(&process, "a", &["first", "second"]);
    let other_b = load(&process, "b", &["agent"]);
    let other_c = load(&process, "c", &["agent"]);
    let first =
        Arc::new(CalledPart::new(culprit.clone(), PartRef::agent("first")));
    let second = CalledPart::new(culprit, PartRef::agent("second"));
    let b = Arc::new(CalledPart::new(other_b, PartRef::agent("agent")));
    let c = Arc::new(CalledPart::new(other_c, PartRef::agent("agent")));

    // A aborts the process once B's and C's calls run too.
    let together = [
        (Arc::clone(&first), "crash-when-3"),
        (Arc::clone(&b), "until-stop"),
        (Arc::clone(&c), "until-stop"),
    ];
    for reader in together
        .map(|(part, folder)| thread::spawn(move || read(&part, folder)))
    {
        let _ = reader.join().expect("the reader");
    }
    for _ in 0..3 {
        let readers = [
            (Arc::clone(&first), "crash"),
            (Arc::clone(&b), "home"),
            (Arc::clone(&c), "home"),
        ]
        .map(|(part, folder)| thread::spawn(move || read(&part, folder)));
        for reader in readers {
            let _ = reader.join().expect("the reader");
        }
    }
    let after_b = read(&b, "home");
    let after_c = read(&c, "home");

    assert!(first.health().is_paused());
    assert!(second.health().is_paused());
    let reason = second.health().last_failure().expect("the reason");
    assert_eq!(reason.failure().kind(), PluginFailureKind::CrashedProcess);
    assert!(!b.health().is_paused() && !c.health().is_paused());
    assert!(b.health().last_failure().is_none(), "B never failed");
    assert!(c.health().last_failure().is_none(), "C never failed");
    assert_eq!(after_b, Ok(ProfileStatus::Found));
    assert_eq!(after_c, Ok(ProfileStatus::Found));
    assert_eq!(process.health().stop(), None);
}

/// Three stops within five minutes that no plugin caused stop the
/// restarts; meanwhile a command for a tab starts nothing, and a program
/// starts from the path OTTY last set. Restart plugins starts the
/// process again.
#[test]
fn three_stops_with_no_culprit_stop_the_restarts_until_restart_plugins() {
    let process = process();
    let plugin = load(&process, "example", &["agent"]);

    let mut answers = Vec::new();
    for _ in 0..3 {
        answers.push(detect(&plugin, "agent", "exit-later"));
        let _ = until_answered(&process, &plugin, "agent");
    }
    let stopped = process.health().stop();
    let refused = detect(&plugin, "agent", "home");
    let in_tab = plugin.program_for_tab("agent");
    plugin.set_program_path("agent", Some(PathBuf::from("/opt/agent")));
    let program = plugin.program_to_start("agent");
    process.restart();
    let again = detect(&plugin, "agent", "home");

    assert_eq!(answers, vec![Ok(ProfileStatus::Found); 3]);
    assert_eq!(stopped, Some(ProcessStop::TooOften));
    assert!(matches!(refused, Err(PartCallError::ProcessStopped(_))));
    assert_eq!(in_tab, None, "nothing starts in a tab");
    assert_eq!(program, "/opt/agent", "the path OTTY last set");
    assert_eq!(process.health().stop(), None);
    assert_eq!(again, Ok(ProfileStatus::Found));
}

/// A plugin that took the process down while it was loaded is not loaded,
/// and not loaded again until it is installed again; the others are. Its
/// stop is not counted against the process: two more stops with no
/// culprit still leave the restarts on.
#[test]
fn a_plugin_that_crashes_while_it_loads_is_left_out() {
    let process = process();
    let other = load(&process, "example", &["agent"]);

    let crashed = try_load(&process, "crash-on-load", &["agent"]);
    let retried = try_load(&process, "crash-on-load", &["agent"]);
    for _ in 0..2 {
        let _ = detect(&other, "agent", "exit-later");
        let _ = until_answered(&process, &other, "agent");
    }
    let again = detect(&other, "agent", "home");

    assert!(matches!(crashed, Err(PluginLoadError::Unanswered(_))));
    assert!(matches!(retried, Err(PluginLoadError::PausedAtLoad(_))));
    assert_eq!(again, Ok(ProfileStatus::Found));
    assert_eq!(process.health().stop(), None);
}

/// The reviewer's case: a load that a stop of no plugin's making cut off,
/// before the process began it, is asked again of the new process, and the
/// plugin loads instead of showing broken.
#[test]
fn a_load_cut_off_by_a_stop_not_its_fault_is_asked_again() {
    let process = process();
    let other = load(&process, "example", &["agent"]);

    let armed = detect(&other, "agent", "crash-at-next-load");
    let loaded = try_load(&process, "second", &["agent"]);

    assert_eq!(armed, Ok(ProfileStatus::Found));
    let plugin = loaded.expect("loaded by the new process");
    assert_eq!(detect(&plugin, "agent", "home"), Ok(ProfileStatus::Found));
    assert_eq!(detect(&other, "agent", "home"), Ok(ProfileStatus::Found));
}

/// The reviewer's case: OTTY can not write to a process that closed its
/// stdin but lives on. The write ends that process at once, and the next
/// request is answered by a new one instead of waiting forever.
#[test]
fn a_process_that_can_no_longer_be_written_to_is_started_again() {
    let process = process();
    let plugin = load(&process, "example", &["agent"]);

    let closed = detect(&plugin, "agent", "close-input");
    let again = until_answered(&process, &plugin, "agent");

    assert_eq!(closed, Ok(ProfileStatus::Found));
    assert_eq!(again, Ok(ProfileStatus::Found));
}

/// A process that stops reading its requests but lives on never begins
/// the next one. It has [`BEGIN`] to begin it; then it is ended and
/// started again. The waiting call fails as a stop, not as its part's
/// fault. The bounds are loose, for a busy machine.
#[test]
fn a_process_that_stops_reading_its_requests_is_started_again() {
    let process = process_with_short_deadlines();
    let plugin = load(&process, "example", &["agent"]);
    let child = child_pid(&plugin);

    let stopped = detect(&plugin, "agent", "stop-reading");
    let started = Instant::now();
    let unbegun = within(Duration::from_secs(30), child, {
        let plugin = Arc::clone(&plugin);
        move || detect(&plugin, "agent", "home")
    });
    let took = started.elapsed();
    let again = detect(&plugin, "agent", "home");

    assert_eq!(stopped, Ok(ProfileStatus::Found));
    assert!(
        matches!(unbegun, Err(PartCallError::ProcessStopped(_))),
        "{unbegun:?}"
    );
    assert!(took >= BEGIN, "{took:?}");
    assert_eq!(again, Ok(ProfileStatus::Found));
    assert_eq!(process.health().stop(), None);
}

/// A plugin process of another build exits; OTTY asks for its own
/// restart and starts no other.
#[test]
fn another_build_asks_for_a_restart_of_otty() {
    let process = process_with(&["--other-build"]);

    let first = try_load(&process, "example", &["agent"]);
    let second = try_load(&process, "example", &["agent"]);

    assert!(first.is_err());
    assert!(second.is_err());
    assert_eq!(process.health().stop(), Some(ProcessStop::OttyUpdated));
}

/// A process that exits with the code of another build is one, even when
/// it could not say so.
#[test]
fn the_exit_code_of_another_build_asks_for_a_restart_of_otty() {
    let process = process_with(&["--exit-86"]);

    let loaded = try_load(&process, "example", &["agent"]);

    assert!(loaded.is_err());
    assert_eq!(process.health().stop(), Some(ProcessStop::OttyUpdated));
}

/// A part that prices tokens while it reads asks OTTY's price list over
/// the channel, and the call goes on with OTTY's answer.
#[test]
fn a_price_asked_while_a_part_reads_comes_from_otty() {
    let process = process();
    let plugin = load(&process, "example", &["agent"]);
    let prices: Arc<dyn PriceList> = Arc::new(FixedPrices { input: 1_250 });
    let item = PlaceItem {
        file: FileInfo {
            path: "/home/test-user/s1.jsonl".to_string(),
            size: 1,
            changed_ms: 0,
        },
        kind: PlaceKind::Files,
    };

    let mut batch = plugin
        .start_calls(&PartRef::agent("agent"))
        .expect("a listed part");
    let spend = batch.agent().expect("an agent part").read_spend(
        &profile("agent", "home"),
        &item,
        &prices,
    );

    let seen = spend.expect("the call").expect("the spend").records.seen;
    assert_eq!(seen, 1_250);
}
