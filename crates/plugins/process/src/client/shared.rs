//! What all clones of a [`PluginProcess`](super::PluginProcess) share: the
//! process that runs now, the plugins and setup it is told again at each
//! start, the blame of its stops, and the requests in between.
//!
//! A request of a plugin under suspicion runs while no other plugin's
//! runs. A stop kills the process with its group, fails every request it
//! had not answered, pauses the plugins the blame names, and starts the
//! process again at once, unless it stopped too often or is another
//! build.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant};

use otty_plugin_host::PluginLog;
use otty_plugin_host::agents::prices::PriceList;
use otty_plugin_manifest::{Environment, Manifest, PartRef};
use otty_plugin_types::ProcessStop;
use serde::de::DeserializeOwned;

use super::records::PluginRecord;
use super::running::{Pending, Running};
use super::stops::{Ending, failure_of, stop_of, stop_text};
use super::threads::{read_answers, watch_deadlines, write_requests};
use super::unanswered::Reply;
use super::{PluginLoadError, ProcessCommand, Start};
use crate::blame::Blame;
use crate::child::{ChildProcess, Spawner};
use crate::message::{
    BUILD_ID, Bytes, EngineSetup, FromProcess, LoadAnswer, Request, ToProcess,
};
use crate::part_health::PartHealth;
use crate::process_deadlines::ProcessDeadlines;
use crate::process_health::ProcessHealth;
use crate::refusal::Refusal;
use crate::request_error::Unanswered;
use crate::server::VERSION_MISMATCH_EXIT;
use crate::stop_window::StopWindow;

/// How long OTTY waits for the process to end by itself when it quits,
/// before it kills its group.
const QUIT_GRACE: Duration = Duration::from_secs(5);

/// How long the reader of an ended process waits for its exit code, which
/// tells a process of another build.
const EXIT_CODE_WAIT: Duration = Duration::from_millis(200);

/// What all clones share.
pub(super) struct Shared {
    command: ProcessCommand,
    setup: EngineSetup,
    deadlines: ProcessDeadlines,
    spawner: Option<Spawner>,
    next_id: AtomicU64,
    suspects: RwLock<()>,
    state: Mutex<State>,
}

impl Shared {
    /// Whether the process runs, as Plugins mode shows it.
    pub(super) fn health(&self) -> ProcessHealth {
        self.lock().health.clone()
    }

    /// The shared state of a process started with `command` when a request
    /// first needs it, its engine set up with `setup`; it is watched with
    /// `deadlines` from now on.
    pub(super) fn new(
        command: ProcessCommand,
        setup: EngineSetup,
        deadlines: ProcessDeadlines,
    ) -> Arc<Self> {
        let spawner = match &command.start {
            Start::Child { .. } => Some(Spawner::new()),
            #[cfg(any(test, feature = "fixtures"))]
            Start::InThread(_) => None,
        };
        let shared = Arc::new(Self {
            command,
            setup,
            deadlines,
            spawner,
            next_id: AtomicU64::new(1),
            suspects: RwLock::new(()),
            state: Mutex::new(State::default()),
        });

        watch_deadlines(Arc::downgrade(&shared));
        shared
    }

    /// A new number for a request, a plugin or a batch.
    pub(super) fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Restart plugins: the stops are forgotten and the process starts.
    pub(super) fn restart(self: &Arc<Self>) {
        let mut state = self.lock();
        if state.health.stop() != Some(ProcessStop::TooOften) {
            return;
        }

        state.health.set_stop(None);
        state.window.clear();
        if let Err(error) = self.start_if_needed(&mut state) {
            log::warn!("the plugin process did not start: {error}");
        }
    }

    /// Keeps `plugins` as the keyring plugins and tells the process.
    pub(super) fn set_keyring_plugins(&self, plugins: Vec<String>) {
        let mut state = self.lock();

        state.keyring_plugins = Some(plugins.clone());
        self.tell_locked(&state, Request::SetKeyringPlugins(plugins));
    }

    /// Keeps `tag` as the language and tells the process.
    pub(super) fn set_language(&self, tag: &str) {
        let mut state = self.lock();

        state.language = Some(tag.to_string());
        self.tell_locked(&state, Request::SetLanguage(tag.to_string()));
    }

    /// Loads the plugin of `manifest`, recorded under its number with the
    /// send of its load, so a process that starts again meanwhile loads it
    /// too: its number, the process's answer and its log. A load that a
    /// stop of another plugin's making cut off is asked once more of the
    /// new process. A plugin that made the process stop while it loaded is
    /// not loaded again until it is installed or reloaded; one that did not
    /// load is forgotten, in the process too.
    pub(super) fn load(
        self: &Arc<Self>,
        manifest: Manifest,
        wasm: Vec<u8>,
        env: Environment,
    ) -> Result<(u64, LoadAnswer, PluginLog), PluginLoadError> {
        let plugin = manifest.plugin().id().to_string();
        let handle = self.next_id();

        {
            let mut state = self.lock();
            if state.paused_at_load.contains(&plugin) {
                return Err(PluginLoadError::PausedAtLoad(plugin));
            }
            let record =
                PluginRecord::new(manifest, Arc::new(Bytes(wasm)), env);
            state.plugins.insert(handle, record);
        }

        let mut loaded = self.ask_load(handle, &plugin);
        if matches!(
            loaded,
            Err(Unanswered::Stopped(_) | Unanswered::NotStarted(_))
        ) {
            loaded = self.ask_load(handle, &plugin);
        }

        let failed = match loaded {
            Ok(Ok(answer)) => {
                return Ok((handle, answer, self.record_log(handle)));
            },
            Ok(Err(reason)) => PluginLoadError::Refused(reason),
            Err(error) => PluginLoadError::Unanswered(error),
        };
        self.forget(handle);
        Err(failed)
    }

    /// Asks the process to load the recorded plugin `handle`, `plugin`,
    /// and waits for its answer.
    fn ask_load(
        self: &Arc<Self>,
        handle: u64,
        plugin: &str,
    ) -> Result<Result<LoadAnswer, Refusal>, Unanswered> {
        let plugin = Some(plugin.to_string());

        self.send_and_wait(plugin, None, |_, state| {
            let Some(record) = state.plugins.get(&handle) else {
                return Err(Unanswered::Stopped(
                    "it was forgotten".to_string(),
                ));
            };

            Ok(record.load_request(handle))
        })
    }

    /// Asks `request` and waits for its answer, a `T`; `culprit` names the
    /// plugin of a request that names none itself, such as the one being
    /// installed. A request of a plugin under suspicion runs while no
    /// other plugin's runs. A paused plugin is not asked; one that was
    /// paused and unloaded is loaded again first, once Try again started
    /// one of its parts.
    pub(super) fn ask<T: DeserializeOwned>(
        self: &Arc<Self>,
        request: Request,
        culprit: Option<String>,
        prices: Option<&Arc<dyn PriceList>>,
    ) -> Result<T, Unanswered> {
        let plugin = culprit.or_else(|| self.plugin_of(&request));
        let is_suspect = plugin.as_ref().is_some_and(|plugin| {
            self.lock().blame.is_suspect(plugin, Instant::now())
        });

        if is_suspect {
            let _alone = self
                .suspects
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            self.ask_now(request, plugin, prices)
        } else {
            let _side_by_side =
                self.suspects.read().unwrap_or_else(PoisonError::into_inner);
            self.ask_now(request, plugin, prices)
        }
    }

    /// Sends `request` if the process runs, with no wait for its answer.
    pub(super) fn tell(&self, request: Request) {
        let state = self.lock();

        self.tell_locked(&state, request);
    }

    /// The program `program` of the plugin `plugin` starts from `path`
    /// from now on, also in each process started later.
    pub(super) fn set_program_path(
        &self,
        plugin: u64,
        program: &str,
        path: Option<PathBuf>,
    ) {
        let mut state = self.lock();

        if let Some(record) = state.plugins.get_mut(&plugin) {
            record.set_program_path(program, path.clone());
        }
        let request = Request::SetProgramPath {
            plugin,
            program: program.to_string(),
            path,
        };
        self.tell_locked(&state, request);
    }

    /// How the program `program` of the plugin `plugin` starts, by the
    /// path OTTY last set for it, else as it is named.
    pub(super) fn program_to_start(
        &self,
        plugin: u64,
        program: &str,
    ) -> String {
        let state = self.lock();

        state.plugins.get(&plugin).map_or_else(
            || program.to_string(),
            |record| record.program_paths().program_to_start(program),
        )
    }

    /// The part `part` of the plugin `plugin` is paused with `health`
    /// when the plugin is paused for the stops of the process.
    pub(super) fn watch_part(
        &self,
        plugin: u64,
        part: &PartRef,
        health: &PartHealth,
    ) {
        let mut state = self.lock();

        if let Some(record) = state.plugins.get_mut(&plugin) {
            record.watch_part(part, health);
        }
    }

    /// OTTY no longer uses the plugin `plugin`: the process forgets it,
    /// and a process started later does not load it.
    pub(super) fn forget(&self, plugin: u64) {
        let mut state = self.lock();

        state.plugins.remove(&plugin);
        self.tell_locked(&state, Request::Unload { plugin });
    }

    /// The plugin `plugin` is installed or reloaded: a pause at its load is
    /// forgotten, so it is loaded again.
    pub(super) fn installed(&self, plugin: &str) {
        self.lock().paused_at_load.remove(plugin);
    }

    /// Gives `message` of the process of `generation` to the request it
    /// answers, or keeps what it tells.
    pub(super) fn route(
        self: &Arc<Self>,
        generation: u64,
        message: FromProcess,
    ) {
        let mut state = self.lock();
        let state = &mut *state;
        let Some(running) = state
            .running
            .as_mut()
            .filter(|running| running.generation() == generation)
        else {
            return;
        };

        match message {
            FromProcess::Began { id } => running.began(id, Instant::now()),
            FromProcess::Waiting { id, up_to } => {
                running.waiting(id, up_to, Instant::now());
            },
            FromProcess::Answer { id, value } => {
                let answer = Reply::Answer(value);
                if let Some(plugin) =
                    running.answered(id, answer, Instant::now())
                {
                    state.blame.answered(&plugin);
                }
            },
            FromProcess::Refused { id, reason } => {
                let refusal = Reply::Refused(reason);
                let _ = running.answered(id, refusal, Instant::now());
            },
            FromProcess::PriceAsked {
                id,
                ask,
                model,
                provider,
            } => {
                if let Some(reply) = running.reply_of(id) {
                    let asked = Reply::PriceAsked {
                        ask,
                        model,
                        provider,
                    };
                    let _ = reply.send(asked);
                }
            },
            FromProcess::Log { plugin, bytes } => {
                if let Some(record) = state.plugins.get(&plugin) {
                    record.log().push(&bytes.0);
                }
            },
            FromProcess::Mismatch { process_build } => {
                log::warn!(
                    "the plugin process is the build {process_build}, OTTY is \
                     {BUILD_ID}: OTTY must be restarted"
                );
                self.end_running(state, generation, Ending::Mismatch);
            },
        }
    }

    /// Stops the process when a request it began ran past its margin at
    /// `now`, its setup and loads past their deadline, or, running
    /// nothing it began, it did not begin a waiting request in time.
    pub(super) fn check_deadlines(self: &Arc<Self>, now: Instant) {
        let mut state = self.lock();
        let Some(running) = state.running.as_ref() else {
            return;
        };

        let hung = running.hung(now);
        let is_late = running.is_late(now);
        let is_unresponsive = running.is_unresponsive(now);
        let generation = running.generation();

        if !hung.is_empty() {
            self.end_running(&mut state, generation, Ending::Hung(hung));
        } else if is_late {
            self.end_running(&mut state, generation, Ending::StartedLate);
        } else if is_unresponsive {
            self.end_running(&mut state, generation, Ending::Unresponsive);
        }
    }

    /// The process of `generation` ended, or the channel to it broke, for
    /// `reason`. Its exit code is read first, outside the lock: a process
    /// that exited as another build asks for a restart of OTTY, even when
    /// it could not say so.
    pub(super) fn ended(self: &Arc<Self>, generation: u64, reason: String) {
        let child = {
            let state = self.lock();
            state
                .running
                .as_ref()
                .filter(|running| running.generation() == generation)
                .and_then(|running| running.child().cloned())
        };

        let code =
            child.and_then(|child| child.exit_code_within(EXIT_CODE_WAIT));
        let ending = match code {
            Some(VERSION_MISMATCH_EXIT) => Ending::Mismatch,
            _ => Ending::Exited(reason),
        };

        let mut state = self.lock();
        self.end_running(&mut state, generation, ending);
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The plugin id of the plugin `request` is for, if it is for one.
    fn plugin_of(&self, request: &Request) -> Option<String> {
        let handle = request.plugin()?;

        self.lock()
            .plugins
            .get(&handle)
            .map(PluginRecord::plugin_id)
    }

    /// The log of the plugin `handle`, as the process tells it.
    fn record_log(&self, handle: u64) -> PluginLog {
        let state = self.lock();

        state
            .plugins
            .get(&handle)
            .map(|record| record.log().clone())
            .unwrap_or_default()
    }

    /// [`Self::ask`], with the gate of the suspects passed.
    fn ask_now<T: DeserializeOwned>(
        self: &Arc<Self>,
        request: Request,
        plugin: Option<String>,
        prices: Option<&Arc<dyn PriceList>>,
    ) -> Result<T, Unanswered> {
        self.send_and_wait(plugin, prices, |shared, state| {
            if let Some(handle) = request.plugin() {
                shared.load_again_if_started(state, handle)?;
            }

            Ok(request)
        })
    }

    /// Starts the process if it does not run, sends the request `request`
    /// makes under the lock, watched with its deadline and the plugin
    /// `plugin` it is for, and waits for its answer, a `T`; a part may ask
    /// `prices` while it waits.
    fn send_and_wait<T: DeserializeOwned>(
        self: &Arc<Self>,
        plugin: Option<String>,
        prices: Option<&Arc<dyn PriceList>>,
        request: impl FnOnce(&Self, &mut State) -> Result<Request, Unanswered>,
    ) -> Result<T, Unanswered> {
        let id = self.next_id();
        let (reply, replies) = mpsc::channel();

        let writer = {
            let mut state = self.lock();
            self.start_if_needed(&mut state)?;
            let request = request(self, &mut state)?;

            self.send_watched(&mut state, id, request, plugin, reply)?
        };

        self.wait_answer(&replies, &writer, prices)
    }

    /// Records the request `id`, of `plugin`, as waiting for its answer on
    /// `reply` and queues it; where the price answers go.
    fn send_watched(
        &self,
        state: &mut State,
        id: u64,
        request: Request,
        plugin: Option<String>,
        reply: Sender<Reply>,
    ) -> Result<Sender<ToProcess>, Unanswered> {
        let Some(running) = state.running.as_mut() else {
            return Err(Unanswered::NotStarted("no process".to_string()));
        };

        let pending =
            Pending::new(&request, plugin, reply, false, &self.deadlines);
        running.expect(id, pending);
        running.send(ToProcess { id, request });

        Ok(running.writer())
    }

    /// Waits on `replies` for the answer, a `T`; a question about a price
    /// is answered from `prices` through `writer`.
    fn wait_answer<T: DeserializeOwned>(
        &self,
        replies: &Receiver<Reply>,
        writer: &Sender<ToProcess>,
        prices: Option<&Arc<dyn PriceList>>,
    ) -> Result<T, Unanswered> {
        loop {
            let Ok(reply) = replies.recv() else {
                return Err(Unanswered::Stopped("no answer came".to_string()));
            };

            match reply {
                Reply::Answer(value) => {
                    return serde_json::from_value(value).map_err(|error| {
                        Unanswered::Garbled(error.to_string())
                    });
                },
                Reply::Refused(reason) => {
                    return Err(Unanswered::Refused(reason));
                },
                Reply::Ended(why) => return Err(why),
                Reply::PriceAsked {
                    ask,
                    model,
                    provider,
                } => {
                    let price = prices
                        .and_then(|prices| prices.price_of(&model, provider));
                    let answer = ToProcess {
                        id: self.next_id(),
                        request: Request::PriceAnswer { ask, price },
                    };
                    let _ = writer.send(answer);
                },
            }
        }
    }

    /// The plugin `handle`, unloaded when it was paused, is loaded again
    /// once Try again started one of its parts; while all are paused it is
    /// not asked.
    fn load_again_if_started(
        &self,
        state: &mut State,
        handle: u64,
    ) -> Result<(), Unanswered> {
        let Some(record) = state.plugins.get_mut(&handle) else {
            return Ok(());
        };
        if !record.is_unloaded() {
            return Ok(());
        }
        if record.is_paused() {
            return Err(Unanswered::Paused);
        }

        record.loaded_again();
        let plugin = Some(record.plugin_id());
        let request = record.load_request(handle);
        let id = self.next_id();
        let (unheard, _) = mpsc::channel();
        self.send_watched(state, id, request, plugin, unheard)
            .map(|_| ())
    }

    /// Sends `request` if the process runs; it is not watched and its
    /// answer is not waited for.
    fn tell_locked(&self, state: &State, request: Request) {
        let Some(running) = state.running.as_ref() else {
            return;
        };

        running.send(ToProcess {
            id: self.next_id(),
            request,
        });
    }

    /// Starts the process when none runs, and sends what it must be told
    /// first: its engine's setup and OTTY's build, the keyring plugins,
    /// the language and every plugin that is not paused, with its program
    /// paths. They are watched together, with the startup deadline, and
    /// blamed on nobody but a plugin that was loading.
    fn start_if_needed(
        self: &Arc<Self>,
        state: &mut State,
    ) -> Result<(), Unanswered> {
        if state.running.is_some() {
            return Ok(());
        }
        if let Some(stop) = state.health.stop() {
            return Err(Unanswered::NotStarted(stop_text(stop).to_string()));
        }

        let spawned = self.spawn()?;
        state.generation += 1;
        let generation = state.generation;
        let weak = Arc::downgrade(self);
        read_answers(weak.clone(), generation, spawned.reader);
        let writer = write_requests(spawned.writer, weak, generation);

        let mut running =
            Running::new(generation, writer, spawned.child, self.deadlines);
        let mut waiting = BTreeSet::new();
        for (message, plugin) in self.replay(state) {
            let (unheard, _) = mpsc::channel();
            let pending = Pending::new(
                &message.request,
                plugin,
                unheard,
                true,
                &self.deadlines,
            );

            waiting.insert(message.id);
            running.expect(message.id, pending);
            running.send(message);
        }
        let until = Instant::now() + self.deadlines.startup();
        running.watch_startup(waiting, until);
        state.running = Some(running);

        Ok(())
    }

    /// What a new process is told before anything else, each with the
    /// plugin it is for.
    fn replay(&self, state: &State) -> Vec<(ToProcess, Option<String>)> {
        let mut requests = vec![(
            Request::Start {
                setup: self.setup.clone(),
                build: BUILD_ID.to_string(),
            },
            None,
        )];
        if let Some(plugins) = &state.keyring_plugins {
            requests.push((Request::SetKeyringPlugins(plugins.clone()), None));
        }
        if let Some(tag) = &state.language {
            requests.push((Request::SetLanguage(tag.clone()), None));
        }
        let loaded = state
            .plugins
            .iter()
            .filter(|(_, record)| !record.is_unloaded());
        for (handle, record) in loaded {
            let plugin = Some(record.plugin_id());
            requests.push((record.load_request(*handle), plugin.clone()));
            for (program, path) in record.program_paths().paths() {
                let request = Request::SetProgramPath {
                    plugin: *handle,
                    program,
                    path: Some(path),
                };
                requests.push((request, plugin.clone()));
            }
        }

        requests
            .into_iter()
            .map(|(request, plugin)| {
                let message = ToProcess {
                    id: self.next_id(),
                    request,
                };
                (message, plugin)
            })
            .collect()
    }

    /// A new process.
    fn spawn(&self) -> Result<Spawned, Unanswered> {
        match (&self.command.start, &self.spawner) {
            (Start::Child { program, args }, Some(spawner)) => {
                let started =
                    spawner.start(program, args).map_err(|error| {
                        Unanswered::NotStarted(error.to_string())
                    })?;
                let (child, input, output) = started.into_parts();

                Ok(Spawned {
                    writer: Box::new(input),
                    reader: Box::new(output),
                    child: Some(child),
                })
            },
            #[cfg(any(test, feature = "fixtures"))]
            (Start::InThread(make_engine), _) => {
                let (writer, reader) = crate::fixtures::serve_in_thread(
                    *make_engine,
                )
                .map_err(|error| Unanswered::NotStarted(error.to_string()))?;

                Ok(Spawned {
                    writer,
                    reader,
                    child: None,
                })
            },
            _ => Err(Unanswered::NotStarted("no way to start it".to_string())),
        }
    }

    /// Ends the process of `generation` if it is the one that runs. It is
    /// killed with its group under the lock and reaped on a thread of its
    /// own; every request it had not answered fails, the culprit's as its
    /// fault and the others' as a stop. The plugins to pause are paused
    /// and left out of the next process, which starts at once, unless the
    /// process stopped too often or is another build.
    fn end_running(
        self: &Arc<Self>,
        state: &mut State,
        generation: u64,
        ending: Ending,
    ) {
        let Some(running) = state
            .running
            .take_if(|running| running.generation() == generation)
        else {
            return;
        };
        let (child, pending) = running.into_ended();
        if let Some(child) = child {
            child.kill();
            child.reap_later();
        }
        let reason = ending.reason();

        if let Ending::Mismatch = ending {
            state.health.set_stop(Some(ProcessStop::OttyUpdated));
            for (_, pending) in pending {
                let why = Unanswered::Stopped(reason.clone());
                let _ = pending.reply().send(Reply::Ended(why));
            }
            return;
        }

        let stop = stop_of(&pending, &ending);
        let now = Instant::now();
        let verdict = state.blame.stopped(&stop, now);
        log::warn!(
            "the plugin process stopped ({reason}); cause: {:?}",
            verdict.culprits()
        );

        // The parts are paused before the calls hear of the stop, so a part
        // keeps the pause's reason as its last failure.
        for plugin in verdict.paused() {
            log::warn!(
                "the plugin {plugin} is paused: it made the plugin process stop"
            );
            state.pause(plugin, &stop);
        }
        for (id, pending) in &pending {
            let why =
                failure_of(*id, pending, &ending, verdict.culprits(), &reason);
            let _ = pending.reply().send(Reply::Ended(why));
        }

        let may_restart =
            !verdict.is_unattributed() || state.window.may_restart_after(now);
        if !may_restart {
            log::warn!(
                "the plugin process stopped too often: it starts no more"
            );
            state.health.set_stop(Some(ProcessStop::TooOften));
            return;
        }
        if let Err(error) = self.start_if_needed(state) {
            log::warn!("the plugin process did not start again: {error}");
        }
    }
}

impl Drop for Shared {
    /// OTTY no longer talks to the process: its stdin closes, it gets up
    /// to [`QUIT_GRACE`] to end by itself, and its group is killed after
    /// it, so no program it started outlives OTTY.
    fn drop(&mut self) {
        let state =
            self.state.get_mut().unwrap_or_else(PoisonError::into_inner);
        let Some(running) = state.running.take() else {
            return;
        };

        let (child, _) = running.into_ended();
        if let Some(child) = child {
            child.stop_within(QUIT_GRACE);
        }
    }
}

/// A process just started: where to write to it, where to read from it,
/// and the child to kill when it hangs (none on threads of the tests).
struct Spawned {
    writer: Box<dyn Write + Send>,
    reader: Box<dyn Read + Send>,
    child: Option<Arc<ChildProcess>>,
}

/// What the process holds and OTTY replays to a new one, the blame of its
/// stops, and the process that runs now.
#[derive(Default)]
struct State {
    generation: u64,
    running: Option<Running>,
    keyring_plugins: Option<Vec<String>>,
    language: Option<String>,
    plugins: BTreeMap<u64, PluginRecord>,
    paused_at_load: BTreeSet<String>,
    blame: Blame,
    window: StopWindow,
    health: ProcessHealth,
}

impl State {
    /// Pauses every loaded copy of the plugin `plugin`, which made the
    /// process stop as `stop` tells; one that was loading is not loaded
    /// again until it is installed or reloaded.
    fn pause(&mut self, plugin: &str, stop: &crate::blame::Stop) {
        let records = self
            .plugins
            .values_mut()
            .filter(|record| record.plugin_id() == plugin);
        for record in records {
            record.pause();
        }

        if let crate::blame::Stop::Exited {
            loading: Some(loading),
            ..
        } = stop
            && loading == plugin
        {
            self.paused_at_load.insert(plugin.to_string());
        }
    }
}
