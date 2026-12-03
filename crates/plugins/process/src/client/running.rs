//! The plugin process that runs now, as OTTY watches it: the queue of
//! what is written to it, the requests it has not answered, when each
//! began and how long it may run, and the startup while it lasts.
//!
//! A request may run the margin times the deadline of its kind from the
//! moment the process began it; a host operation that tells it is about
//! to wait gives it that wait more. The setup and the loads a new process
//! is told first are watched together, until all of them are answered.
//!
//! A request the process has not begun is watched on its own, by its
//! [`Lane`]: where it waits in the process before it is begun. It waits
//! honestly while the startup lasts, while a request of its lane that is
//! begun one after another with it runs, such as the call before it in
//! its batch, and while its plugin loads. Otherwise the process must begin
//! it within the deadline to begin, counted from the latest of when it was
//! queued, the last answer in its lane or of its plugin's load, and the
//! end of the startup; else the process no longer begins it, whatever it
//! does for the other requests. The deadlines are the process's
//! [`ProcessDeadlines`].

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use super::unanswered::Reply;
use crate::child::ChildProcess;
use crate::message::{Request, ToProcess};
use crate::process_deadlines::ProcessDeadlines;

/// The process that runs now.
pub(super) struct Running {
    generation: u64,
    writer: Sender<ToProcess>,
    child: Option<Arc<ChildProcess>>,
    pending: HashMap<u64, Pending>,
    startup: Option<Startup>,
    begin: Duration,
}

impl Running {
    /// Which start of the process this is.
    pub(super) fn generation(&self) -> u64 {
        self.generation
    }

    /// Where the requests are queued, for the answers to the process's
    /// questions about prices.
    pub(super) fn writer(&self) -> Sender<ToProcess> {
        self.writer.clone()
    }

    /// The child to kill, when it is one.
    pub(super) fn child(&self) -> Option<&Arc<ChildProcess>> {
        self.child.as_ref()
    }

    /// The process of start `generation`, written to through `writer` and
    /// watched with `deadlines`.
    pub(super) fn new(
        generation: u64,
        writer: Sender<ToProcess>,
        child: Option<Arc<ChildProcess>>,
        deadlines: ProcessDeadlines,
    ) -> Self {
        Self {
            generation,
            writer,
            child,
            pending: HashMap::new(),
            startup: None,
            begin: deadlines.begin(),
        }
    }

    /// Queues `message`; the writing thread sends the queue in order, so
    /// no caller waits for a pipe the process does not read.
    pub(super) fn send(&self, message: ToProcess) {
        let _ = self.writer.send(message);
    }

    /// Waits for the answer of the request `id`.
    pub(super) fn expect(&mut self, id: u64, pending: Pending) {
        self.pending.insert(id, pending);
    }

    /// The requests `ids` a new process is told first are watched together
    /// until `until`.
    pub(super) fn watch_startup(&mut self, ids: BTreeSet<u64>, until: Instant) {
        self.startup = Some(Startup {
            until,
            waiting: ids,
        });
    }

    /// The process began the request `id` at `now`.
    pub(super) fn began(&mut self, id: u64, now: Instant) {
        if let Some(pending) = self.pending.get_mut(&id) {
            pending.began(now);
        }
    }

    /// A host operation of the request `id` is about to wait, at most
    /// `up_to`, at `now`.
    pub(super) fn waiting(&mut self, id: u64, up_to: Duration, now: Instant) {
        if let Some(pending) = self.pending.get_mut(&id) {
            pending.waiting(up_to, now);
        }
    }

    /// Where the questions of the running request `id` about prices go.
    pub(super) fn reply_of(&self, id: u64) -> Option<&Sender<Reply>> {
        self.pending.get(&id).map(|pending| &pending.reply)
    }

    /// The request `id` got `reply` at `now`: the plugin it was for, if it
    /// was a call of the contract; a load or a setup tells nothing of a
    /// plugin's health. The requests that waited behind it, and all of
    /// them once the startup is done, wait to be begun from `now`.
    pub(super) fn answered(
        &mut self,
        id: u64,
        reply: Reply,
        now: Instant,
    ) -> Option<String> {
        if let Some(startup) = &mut self.startup {
            startup.waiting.remove(&id);
            if startup.waiting.is_empty() {
                self.startup = None;
                for pending in self.pending.values_mut() {
                    pending.wait_from(now);
                }
            }
        }

        let answered = self.pending.remove(&id)?;
        for pending in self.pending.values_mut() {
            if pending.waits_behind(&answered) {
                pending.wait_from(now);
            }
        }

        let _ = answered.reply.send(reply);
        answered.plugin.filter(|_| answered.is_call)
    }

    /// The requests that ran past their margin at `now`.
    pub(super) fn hung(&self, now: Instant) -> BTreeSet<u64> {
        self.pending
            .iter()
            .filter(|(_, pending)| {
                pending.kill_at.is_some_and(|kill_at| kill_at <= now)
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// Whether the startup is not done at `now`, past its deadline.
    pub(super) fn is_late(&self, now: Instant) -> bool {
        self.startup
            .as_ref()
            .is_some_and(|startup| startup.until <= now)
    }

    /// Whether the process no longer begins a request at `now`: its
    /// startup is done, and a request it has not begun, with nothing of its
    /// lane begun or its plugin loading, has waited the deadline to begin.
    /// While the startup lasts, only the startup's deadline watches the
    /// process.
    pub(super) fn is_unresponsive(&self, now: Instant) -> bool {
        if self.startup.is_some() {
            return false;
        }

        self.pending
            .values()
            .filter(|pending| !pending.has_begun)
            .filter(|pending| pending.waits_from + self.begin <= now)
            .any(|pending| {
                !self.pending.values().any(|other| pending.is_held_by(other))
            })
    }

    /// The child and the requests that were not answered, once the
    /// process ended; the queue to it closes.
    pub(super) fn into_ended(
        self,
    ) -> (Option<Arc<ChildProcess>>, HashMap<u64, Pending>) {
        (self.child, self.pending)
    }
}

/// The requests a new process is told first, while they wait for their
/// answers, and when they must be done.
struct Startup {
    until: Instant,
    waiting: BTreeSet<u64>,
}

/// A request that waits for its answer.
pub(super) struct Pending {
    reply: Sender<Reply>,
    plugin: Option<String>,
    deadline: Duration,
    margin: u32,
    is_call: bool,
    is_load: bool,
    is_startup: bool,
    has_begun: bool,
    lane: Lane,
    handle: Option<u64>,
    waits_from: Instant,
    kill_at: Option<Instant>,
}

impl Pending {
    /// Where its answer goes.
    pub(super) fn reply(&self) -> &Sender<Reply> {
        &self.reply
    }

    /// The plugin it is for: the plugin of a call or a load, or the one
    /// being installed.
    pub(super) fn plugin(&self) -> Option<&str> {
        self.plugin.as_deref()
    }

    /// The deadline of its kind.
    pub(super) fn deadline(&self) -> Duration {
        self.deadline
    }

    /// Whether it loads a plugin.
    pub(super) fn is_load(&self) -> bool {
        self.is_load
    }

    /// Whether the process began it.
    pub(super) fn has_begun(&self) -> bool {
        self.has_begun
    }

    /// `request` of the plugin `plugin`, queued now and answered on
    /// `reply`, with the deadline `deadlines` give its kind; a request of
    /// the startup is watched with the whole startup.
    pub(super) fn new(
        request: &Request,
        plugin: Option<String>,
        reply: Sender<Reply>,
        is_startup: bool,
        deadlines: &ProcessDeadlines,
    ) -> Self {
        Self {
            reply,
            plugin,
            deadline: deadlines.call(request.kind()),
            margin: deadlines.margin(),
            is_call: matches!(request, Request::Call { .. }),
            is_load: matches!(request, Request::Load { .. }),
            is_startup,
            has_begun: false,
            lane: Lane::of(request),
            handle: request.plugin(),
            waits_from: Instant::now(),
            kill_at: None,
        }
    }

    /// Whether it waits honestly behind `other` now, unbegun: `other` is
    /// begun in its lane, whose requests are begun one after another, or
    /// `other` is its plugin's load.
    fn is_held_by(&self, other: &Pending) -> bool {
        let runs_before_it = self.lane.is_one_after_another()
            && other.lane == self.lane
            && other.has_begun;

        runs_before_it || self.waits_for_load(other)
    }

    /// Whether it waited behind `other`, so its wait to be begun runs
    /// again from `other`'s answer: `other` is of its lane, whose requests
    /// are begun one after another, or `other` is its plugin's load.
    fn waits_behind(&self, other: &Pending) -> bool {
        let runs_before_it =
            self.lane.is_one_after_another() && other.lane == self.lane;

        runs_before_it || self.waits_for_load(other)
    }

    /// Whether `other` loads the plugin it waits for before it is begun.
    fn waits_for_load(&self, other: &Pending) -> bool {
        self.lane.waits_for_its_plugin()
            && other.lane == Lane::Loads
            && self.handle.is_some()
            && other.handle == self.handle
    }

    /// Its wait to be begun runs from `now`, if not from later already.
    fn wait_from(&mut self, now: Instant) {
        self.waits_from = self.waits_from.max(now);
    }

    /// The process began the request at `now`.
    fn began(&mut self, now: Instant) {
        self.has_begun = true;
        if !self.is_startup {
            self.kill_at = Some(now + self.deadline * self.margin);
        }
    }

    /// A host operation is about to wait, at most `up_to`, at `now`: the
    /// request may run that wait and one more deadline of its kind.
    fn waiting(&mut self, up_to: Duration, now: Instant) {
        let Some(kill_at) = &mut self.kill_at else {
            return;
        };

        *kill_at = (*kill_at).max(now + up_to + self.deadline);
    }
}

/// Where a request waits in the process before the process begins it.
/// It follows how the process hands the requests on (`server.rs`): one
/// loop reads them all and begins each at once, or hands it to the thread
/// that begins it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lane {
    /// A call of the batch of this number: the calls of a batch are begun
    /// one after another on its thread, once its plugin is loaded.
    Batch(u64),
    /// A load: the loads are begun one after another on the loader thread.
    Loads,
    /// A request for one plugin, such as a listing of its files: begun on
    /// a thread of its own once its plugin is loaded.
    Plugin,
    /// A request begun at once, on the reading loop or a thread of its own.
    Alone,
}

impl Lane {
    /// The lane of `request`.
    fn of(request: &Request) -> Self {
        match request {
            Request::Call { batch, .. } => Lane::Batch(batch.id),
            Request::Load { .. } => Lane::Loads,
            Request::ProgramToStart { .. }
            | Request::ListFiles { .. }
            | Request::LanguageChanged { .. } => Lane::Plugin,
            _ => Lane::Alone,
        }
    }

    /// Whether its requests are begun one after another.
    fn is_one_after_another(self) -> bool {
        matches!(self, Lane::Batch(_) | Lane::Loads)
    }

    /// Whether its requests are begun only once their plugin is loaded.
    fn waits_for_its_plugin(self) -> bool {
        matches!(self, Lane::Batch(_) | Lane::Plugin)
    }
}

#[cfg(test)]
pub(super) mod testing {
    use std::sync::mpsc;

    use otty_plugin_host::agents::agent::Profile;
    use otty_plugin_manifest::{Environment, PartRef};

    use super::*;
    use crate::message::{AgentCall, BatchRef, Bytes, PartCall};

    /// Short deadlines: 10 s to start, 1 s to begin, 1 s for a quick
    /// call, 5 s for the others, which may run twice that.
    pub(in super::super) fn deadlines() -> ProcessDeadlines {
        ProcessDeadlines::new(
            Duration::from_secs(10),
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::from_secs(5),
            Duration::from_secs(5),
            2,
        )
    }

    /// A request of the plugin `plugin`, watched with [`deadlines`].
    pub(in super::super) fn pending(
        request: &Request,
        plugin: Option<&str>,
        is_startup: bool,
    ) -> Pending {
        let (reply, _) = mpsc::channel();
        let plugin = plugin.map(String::from);

        Pending::new(request, plugin, reply, is_startup, &deadlines())
    }

    /// A begun request of the plugin `plugin`.
    pub(in super::super) fn begun(
        request: &Request,
        plugin: Option<&str>,
    ) -> Pending {
        let mut pending = pending(request, plugin, false);
        pending.began(Instant::now());

        pending
    }

    /// A quick request of a plugin.
    pub(in super::super) fn quick() -> Request {
        Request::SetProgramPath {
            plugin: 1,
            program: "a".to_string(),
            path: None,
        }
    }

    /// A call of the batch `batch` of the plugin of [`load`].
    pub(in super::super) fn call(batch: u64) -> Request {
        let profile = Profile {
            agent: "a".to_string(),
            folder: "/home/user".to_string(),
            is_default: true,
        };

        Request::Call {
            batch: BatchRef {
                id: batch,
                plugin: 1,
                part: PartRef::agent("a"),
                starts_programs: false,
            },
            call: PartCall::Agent(AgentCall::Detect { profile }),
        }
    }

    /// A load of a plugin.
    pub(in super::super) fn load() -> Request {
        Request::Load {
            plugin: 1,
            manifest: String::new(),
            wasm: Bytes(Vec::new()),
            env: Environment::new(std::path::PathBuf::from("/home/user")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::testing::{call, deadlines, load, pending, quick};
    use super::*;

    /// A process just started with the short [`deadlines`], with nothing
    /// asked of it yet.
    fn running() -> Running {
        let (writer, _) = mpsc::channel();

        Running::new(1, writer, None, deadlines())
    }

    /// Half the time to begin a request.
    fn before_the_deadline() -> Duration {
        deadlines().begin() / 2
    }

    /// Twice the time to begin a request.
    fn past_the_deadline() -> Duration {
        deadlines().begin() * 2
    }

    /// A request is watched from the moment the process began it, not
    /// from the moment OTTY queued it; one of the startup is watched with
    /// the whole startup. It may run its deadline times the margin.
    #[test]
    fn the_deadline_runs_from_began() {
        let now = Instant::now();
        let mut queued = pending(&quick(), Some("a"), false);
        let mut startup = pending(&quick(), Some("a"), true);
        let unbegun = queued.kill_at;

        queued.began(now);
        startup.began(now);

        assert_eq!(unbegun, None);
        assert_eq!(queued.kill_at, Some(now + Duration::from_secs(2)));
        assert_eq!(startup.kill_at, None);
    }

    /// The reviewer's case: a quick call that runs a program through a
    /// slow login shell for 5 s is told before the wait, and lives.
    #[test]
    fn a_wait_told_before_it_starts_gives_its_time_and_one_more_deadline() {
        let now = Instant::now();
        let mut call = pending(&quick(), Some("a"), false);

        call.began(now);
        call.waiting(Duration::from_secs(10), now + Duration::from_secs(1));

        assert_eq!(call.kill_at, Some(now + Duration::from_secs(12)));
    }

    /// The bug: a request written to a process that no longer reads its
    /// input is never begun. With nothing holding it back, the process
    /// must begin the request within its deadline to begin.
    #[test]
    fn an_unbegun_request_of_an_idle_process_makes_it_unresponsive() {
        let mut running = running();
        let queued = Instant::now();

        running.expect(1, pending(&quick(), Some("a"), false));

        assert!(!running.is_unresponsive(queued + before_the_deadline()));
        assert!(running.is_unresponsive(queued + past_the_deadline()));
    }

    /// A call that waits behind the begun call of its batch, and a load
    /// that waits behind the begun load, wait honestly: the process begins
    /// them one after another. Only the begun request's own deadline
    /// watches the process then.
    #[test]
    fn a_request_waiting_behind_a_begun_one_of_its_lane_is_not_a_hang() {
        let mut running = running();
        let now = Instant::now();

        running.expect(1, pending(&call(7), Some("a"), false));
        running.began(1, now);
        running.expect(2, pending(&call(7), Some("a"), false));
        running.expect(3, pending(&load(), Some("b"), false));
        running.began(3, now);
        running.expect(4, pending(&load(), Some("c"), false));

        let much_later = now + deadlines().begin() * 10;
        assert!(!running.is_unresponsive(much_later));
    }

    /// The wait of a call runs from the last answer in its batch, so the
    /// moment between one call's answer and the begin of the next one is
    /// no hang, however long the first one ran.
    #[test]
    fn the_wait_to_begin_runs_from_the_last_answer_of_its_batch() {
        let mut running = running();
        let now = Instant::now();
        let answered_at = now + deadlines().begin() * 3;

        running.expect(1, pending(&call(7), Some("a"), false));
        running.began(1, now);
        running.expect(2, pending(&call(7), Some("a"), false));
        let answer = Reply::Answer(serde_json::Value::Null);
        let _ = running.answered(1, answer, answered_at);

        let soon = answered_at + before_the_deadline();
        let late = answered_at + past_the_deadline();
        assert!(!running.is_unresponsive(soon));
        assert!(running.is_unresponsive(late));
    }

    /// The owner's case: one batch is stuck before it begins its call,
    /// while another batch keeps beginning and answering calls. The
    /// progress of the other batch does not hide the stuck one.
    #[test]
    fn a_stuck_batch_is_found_while_another_batch_keeps_answering() {
        let mut running = running();
        let queued = Instant::now();
        let step = before_the_deadline() / 2;

        running.expect(1, pending(&call(7), Some("a"), false));
        let mut at = queued;
        for id in 2..10 {
            at += step;
            running.expect(id, pending(&call(8), Some("b"), false));
            running.began(id, at);
            let answer = Reply::Answer(serde_json::Value::Null);
            let _ = running.answered(id, answer, at);
        }
        running.expect(10, pending(&call(8), Some("b"), false));
        running.began(10, at);

        assert!(at >= queued + past_the_deadline());
        assert!(running.is_unresponsive(at));
    }

    /// A request the process begins at once, such as the path of a
    /// program, does not wait behind a load the process runs: a process
    /// that does not begin it no longer reads its requests.
    #[test]
    fn a_request_begun_at_once_does_not_wait_behind_a_begun_load() {
        let mut running = running();
        let now = Instant::now();

        running.expect(1, pending(&load(), Some("a"), false));
        running.began(1, now);
        running.expect(2, pending(&quick(), Some("a"), false));

        assert!(!running.is_unresponsive(now + before_the_deadline()));
        assert!(running.is_unresponsive(now + past_the_deadline()));
    }

    /// A call waits honestly while its plugin loads, as when a paused
    /// plugin is loaded again before its call; its wait runs from the
    /// load's answer.
    #[test]
    fn a_call_waits_while_its_plugin_loads() {
        let mut running = running();
        let now = Instant::now();
        let loaded_at = now + deadlines().begin() * 3;

        running.expect(1, pending(&load(), Some("a"), false));
        running.expect(2, pending(&call(7), Some("a"), false));
        running.began(1, now);
        let while_loading = running.is_unresponsive(loaded_at);
        let answer = Reply::Answer(serde_json::Value::Null);
        let _ = running.answered(1, answer, loaded_at);

        let soon = loaded_at + before_the_deadline();
        let late = loaded_at + past_the_deadline();
        assert!(!while_loading);
        assert!(!running.is_unresponsive(soon));
        assert!(running.is_unresponsive(late));
    }

    /// A new process may take long to start, set up and load the plugins:
    /// while it does, only the startup's own deadline watches it, also for
    /// the requests queued behind the startup. Their wait to begin runs
    /// from the end of the startup.
    #[test]
    fn nothing_is_unresponsive_while_the_startup_lasts() {
        let mut running = running();
        let now = Instant::now();
        let startup = deadlines().startup();
        let started_at = now + startup - Duration::from_secs(1);

        running.expect(1, pending(&quick(), None, true));
        running.watch_startup(BTreeSet::from([1]), now + startup);
        running.expect(2, pending(&load(), Some("a"), false));
        let during =
            running.is_unresponsive(started_at - before_the_deadline());
        let answer = Reply::Answer(serde_json::Value::Null);
        let _ = running.answered(1, answer, started_at);

        let soon = started_at + before_the_deadline();
        let late = started_at + past_the_deadline();
        assert!(!during);
        assert!(!running.is_unresponsive(soon));
        assert!(running.is_unresponsive(late));
    }
}
