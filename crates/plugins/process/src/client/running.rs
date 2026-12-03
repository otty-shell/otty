//! The plugin process that runs now, as OTTY watches it: the queue of
//! what is written to it, the requests it has not answered, when each
//! began and how long it may run, and the startup while it lasts.
//!
//! A request may run the margin times the deadline of its kind from the
//! moment the process began it; a call of a plugin that has answered no
//! call in this process yet has at least the deadline of a first call, as
//! the first call after a start or a load makes the plugin cold. A host
//! operation that tells it is about to wait gives it that wait more. The
//! setup and the loads a new process is told first are watched together,
//! until all of them are answered.
//!
//! A request the process has not begun waits honestly while the startup
//! lasts, or while the process runs one it began, such as the call before
//! it in the same batch. Otherwise the process must begin a waiting
//! request within its deadline to begin, counted from when the request
//! was queued or the process last began or answered one, whichever is
//! later; else it no longer reads its requests. The deadlines are the
//! process's [`ProcessDeadlines`].

use std::collections::{BTreeSet, HashMap, HashSet};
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
    heard_at: Instant,
    begin: Duration,
    first_call: Duration,
    answered_plugins: HashSet<String>,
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
            heard_at: Instant::now(),
            begin: deadlines.begin(),
            first_call: deadlines.first_call(),
            answered_plugins: HashSet::new(),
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

    /// The process began the request `id` at `now`. A call of a plugin
    /// that has answered no call in this process yet is a first call: its
    /// deadline is at least the deadline of a first call.
    pub(super) fn began(&mut self, id: u64, now: Instant) {
        self.heard_at = now;

        let Some(pending) = self.pending.get_mut(&id) else {
            return;
        };

        let is_first_call = pending.is_call
            && pending
                .plugin
                .as_ref()
                .is_some_and(|plugin| !self.answered_plugins.contains(plugin));
        if is_first_call {
            pending.deadline = pending.deadline.max(self.first_call);
        }

        pending.began(now);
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
    /// plugin's health. A plugin whose call answered is no longer cold; a
    /// plugin loaded again is cold again.
    pub(super) fn answered(
        &mut self,
        id: u64,
        reply: Reply,
        now: Instant,
    ) -> Option<String> {
        self.heard_at = now;

        if let Some(startup) = &mut self.startup {
            startup.waiting.remove(&id);
            if startup.waiting.is_empty() {
                self.startup = None;
            }
        }

        let pending = self.pending.remove(&id)?;
        if let Some(plugin) = &pending.plugin {
            if pending.is_load {
                self.answered_plugins.remove(plugin);
            } else if pending.is_call && matches!(reply, Reply::Answer(_)) {
                self.answered_plugins.insert(plugin.clone());
            }
        }
        let _ = pending.reply.send(reply);
        pending.plugin.filter(|_| pending.is_call)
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

    /// Whether the process no longer begins its requests at `now`: its
    /// startup is done, it runs none it began, and a request it has not
    /// begun has waited the deadline to begin since it was queued and
    /// since the process last began or answered one. While the startup lasts,
    /// only the startup's deadline watches the process.
    pub(super) fn is_unresponsive(&self, now: Instant) -> bool {
        if self.startup.is_some()
            || self.pending.values().any(Pending::has_begun)
        {
            return false;
        }

        self.pending.values().any(|pending| {
            pending.queued_at.max(self.heard_at) + self.begin <= now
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
    queued_at: Instant,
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
            queued_at: Instant::now(),
            kill_at: None,
        }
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

#[cfg(test)]
pub(super) mod testing {
    use std::sync::mpsc;

    use otty_plugin_manifest::{Environment, PartRef};

    use super::*;
    use crate::message::{AgentCall, BatchRef, Bytes, PartCall};

    /// Short deadlines: 10 s to start, 1 s to begin, 1 s for a quick
    /// call, 3 s for the first call of a plugin, 5 s for the others, which
    /// may run twice that.
    pub(in super::super) fn deadlines() -> ProcessDeadlines {
        ProcessDeadlines::new(
            Duration::from_secs(10),
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::from_secs(3),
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

    /// A quick call of the agent contract of a plugin.
    pub(in super::super) fn call() -> Request {
        Request::Call {
            batch: BatchRef {
                id: 1,
                plugin: 1,
                part: PartRef::agent("agent"),
                starts_programs: true,
            },
            call: PartCall::Agent(AgentCall::Profiles),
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

    use otty_plugin_host::CallKind;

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

    /// The answer of a request that answered.
    fn answer() -> Reply {
        Reply::Answer(serde_json::Value::Null)
    }

    /// The moment a request begun at `began` with the deadline `deadline`
    /// is killed: the margin times its deadline later.
    fn killed_at(began: Instant, deadline: Duration) -> Instant {
        began + deadline * deadlines().margin()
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
    /// input is never begun. While the process runs nothing it began, it
    /// must begin the request within its deadline to begin.
    #[test]
    fn an_unbegun_request_of_an_idle_process_makes_it_unresponsive() {
        let mut running = running();
        let queued = Instant::now();

        running.expect(1, pending(&quick(), Some("a"), false));

        assert!(!running.is_unresponsive(queued + before_the_deadline()));
        assert!(running.is_unresponsive(queued + past_the_deadline()));
    }

    /// A request that waits behind a request the process began, such as
    /// the next call of the same batch or the next load, waits honestly:
    /// only the begun request's own deadline watches the process then.
    #[test]
    fn a_request_waiting_behind_a_begun_one_is_not_a_hang() {
        let mut running = running();
        let now = Instant::now();

        running.expect(1, pending(&load(), Some("a"), false));
        running.began(1, now);
        running.expect(2, pending(&quick(), Some("a"), false));

        let much_later = now + deadlines().begin() * 10;
        assert!(!running.is_unresponsive(much_later));
    }

    /// The wait to begin runs from the last request the process answered,
    /// so the moment between one request's answer and the begin of the one
    /// queued behind it is no hang, however long the first one ran.
    #[test]
    fn the_wait_to_begin_runs_from_the_last_answer() {
        let mut running = running();
        let now = Instant::now();
        let answered_at = now + deadlines().begin() * 3;

        running.expect(1, pending(&load(), Some("a"), false));
        running.began(1, now);
        running.expect(2, pending(&quick(), Some("a"), false));
        let answer = Reply::Answer(serde_json::Value::Null);
        let _ = running.answered(1, answer, answered_at);

        let soon = answered_at + before_the_deadline();
        let late = answered_at + past_the_deadline();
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

    /// The first call of a plugin in a process makes its instance cold, so
    /// it has the deadline of a first call; so has every call begun before
    /// the plugin answered one, as when several batches start at once.
    #[test]
    fn the_calls_before_the_first_answer_have_the_first_call_deadline() {
        let mut running = running();
        let now = Instant::now();
        let first_call = deadlines().first_call();
        let tick = Duration::from_millis(1);

        running.expect(1, pending(&call(), Some("a"), false));
        running.expect(2, pending(&call(), Some("a"), false));
        running.began(1, now);
        running.began(2, now);

        let killed = killed_at(now, first_call);
        assert!(running.hung(killed - tick).is_empty());
        assert_eq!(running.hung(killed), BTreeSet::from([1, 2]));
    }

    /// Once the plugin answered a call, its next calls have the deadline
    /// of a quick call; the first call of another plugin still has the
    /// longer one.
    #[test]
    fn a_call_after_an_answered_one_has_the_quick_deadline() {
        let mut running = running();
        let now = Instant::now();
        let quick = deadlines().call(CallKind::Quick);

        running.expect(1, pending(&call(), Some("a"), false));
        running.began(1, now);
        let _ = running.answered(1, answer(), now);
        running.expect(2, pending(&call(), Some("a"), false));
        running.expect(3, pending(&call(), Some("b"), false));
        running.began(2, now);
        running.began(3, now);

        let quick_killed = killed_at(now, quick);
        let first_killed = killed_at(now, deadlines().first_call());
        assert_eq!(running.hung(quick_killed), BTreeSet::from([2]));
        assert_eq!(running.hung(first_killed), BTreeSet::from([2, 3]));
    }

    /// A plugin loaded again, as after an update, is cold again: its next
    /// call is a first call.
    #[test]
    fn a_call_after_the_plugin_is_loaded_again_is_a_first_call() {
        let mut running = running();
        let now = Instant::now();
        let quick = deadlines().call(CallKind::Quick);

        running.expect(1, pending(&call(), Some("a"), false));
        running.began(1, now);
        let _ = running.answered(1, answer(), now);
        running.expect(2, pending(&load(), Some("a"), false));
        running.began(2, now);
        let _ = running.answered(2, answer(), now);
        running.expect(3, pending(&call(), Some("a"), false));
        running.began(3, now);

        assert!(running.hung(killed_at(now, quick)).is_empty());
        let first_killed = killed_at(now, deadlines().first_call());
        assert_eq!(running.hung(first_killed), BTreeSet::from([3]));
    }

    /// The deadline of a first call only makes a call's deadline longer:
    /// a request that is not a call keeps the deadline of its kind.
    #[test]
    fn a_request_that_is_not_a_call_keeps_its_deadline() {
        let mut running = running();
        let now = Instant::now();
        let deadline = deadlines().call(CallKind::Quick);

        running.expect(1, pending(&quick(), Some("a"), false));
        running.began(1, now);

        let killed = killed_at(now, deadline);
        assert_eq!(running.hung(killed), BTreeSet::from([1]));
    }
}
