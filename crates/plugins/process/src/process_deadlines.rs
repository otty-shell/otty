//! How long OTTY lets the plugin process take before it takes it for hung
//! and starts it again: the deadlines it watches the process with.

use std::time::Duration;

use otty_plugin_host::CallKind;

/// How long a new process may take to set its engine up and load every
/// plugin again; its requests are not watched one by one.
const STARTUP: Duration = Duration::from_secs(60);

/// How long a process that runs nothing it began may take to begin a
/// waiting request. Begins are fast; it is long on purpose, since it only
/// keeps OTTY from waiting forever on a process that stopped reading: a
/// false alarm on a busy machine restarts the process and fails every
/// waiting call, a late one only makes a rare call wait.
const BEGIN: Duration = Duration::from_secs(30);

/// The deadline of a begun quick call, 10 s with the margin. Longer than
/// the 2 s the engine gives it, so a busy machine does not get an innocent
/// plugin killed and struck: other editors wait as long or longer for the
/// processes that run their extensions or language servers.
const QUICK: Duration = Duration::from_secs(5);

/// The deadline of the first call of a plugin in a process, 20 s with the
/// margin: the first call after a start or a load makes the plugin's
/// instance cold.
const FIRST_CALL: Duration = Duration::from_secs(10);

/// How many times the deadline of its kind a request may run, from the
/// moment the process began it, before the process is taken for hung.
const MARGIN: u32 = 2;

/// The deadlines OTTY watches the plugin process with. OTTY uses the
/// [`Default`] ones; tests give shorter ones so they wait less.
///
/// ```
/// use std::time::Duration;
///
/// use otty_plugin_process::ProcessDeadlines;
///
/// let deadlines = ProcessDeadlines::default();
///
/// assert_eq!(deadlines.begin(), Duration::from_secs(30));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessDeadlines {
    startup: Duration,
    begin: Duration,
    quick: Duration,
    first_call: Duration,
    reading: Duration,
    usage: Duration,
    margin: u32,
}

impl ProcessDeadlines {
    /// How long a new process may take to set its engine up and load
    /// every plugin again.
    pub fn startup(&self) -> Duration {
        self.startup
    }

    /// How long a process that runs nothing it began may take to begin a
    /// waiting request.
    pub fn begin(&self) -> Duration {
        self.begin
    }

    /// The deadline of a call of the kind `kind`, and of the requests that
    /// read as much as it.
    pub fn call(&self, kind: CallKind) -> Duration {
        match kind {
            CallKind::Quick => self.quick,
            CallKind::Reading => self.reading,
            CallKind::Usage => self.usage,
        }
    }

    /// The deadline of a call of a plugin that has answered no call in
    /// the process yet, when it is longer than the deadline of its kind:
    /// the first call after a start or a load makes the plugin cold.
    pub fn first_call(&self) -> Duration {
        self.first_call
    }

    /// How many times its deadline a begun request may run before the
    /// process is taken for hung.
    pub fn margin(&self) -> u32 {
        self.margin
    }

    /// Deadlines of `startup` to start, `begin` to begin a request,
    /// `quick`, `reading` and `usage` for the calls of each kind and
    /// `first_call` for the first call of a plugin, which may run `margin`
    /// times their deadline.
    pub fn new(
        startup: Duration,
        begin: Duration,
        quick: Duration,
        first_call: Duration,
        reading: Duration,
        usage: Duration,
        margin: u32,
    ) -> Self {
        Self {
            startup,
            begin,
            quick,
            first_call,
            reading,
            usage,
            margin,
        }
    }
}

impl Default for ProcessDeadlines {
    /// The deadlines OTTY uses: a quick call and a first call have their
    /// own, the slower calls the deadlines the engine gives their kinds.
    fn default() -> Self {
        Self::new(
            STARTUP,
            BEGIN,
            QUICK,
            FIRST_CALL,
            CallKind::Reading.deadline(),
            CallKind::Usage.deadline(),
            MARGIN,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OTTY watches the process with these deadlines unless it is told
    /// others: a minute to start, 30 s to begin a request, 5 s for a quick
    /// call and 10 s for the first call of a plugin, the engine's deadline
    /// of a slower kind, and twice that before a kill. So a begun quick
    /// call is killed at 10 s and a first call at 20 s, both before the
    /// 30 s to begin, and a slower call much later.
    #[test]
    fn the_default_deadlines_are_the_ones_otty_uses() {
        let deadlines = ProcessDeadlines::default();

        assert_eq!(deadlines.startup(), Duration::from_secs(60));
        assert_eq!(deadlines.begin(), Duration::from_secs(30));
        assert_eq!(deadlines.call(CallKind::Quick), Duration::from_secs(5));
        assert_eq!(deadlines.first_call(), Duration::from_secs(10));
        for kind in [CallKind::Reading, CallKind::Usage] {
            assert_eq!(deadlines.call(kind), kind.deadline());
        }
        assert_eq!(deadlines.margin(), 2);
    }

    /// Each deadline given is the one used, each kind of call its own.
    #[test]
    fn the_deadlines_given_are_the_ones_used() {
        let deadlines = ProcessDeadlines::new(
            Duration::from_secs(5),
            Duration::from_secs(1),
            Duration::from_millis(100),
            Duration::from_millis(150),
            Duration::from_millis(200),
            Duration::from_millis(300),
            3,
        );

        assert_eq!(deadlines.startup(), Duration::from_secs(5));
        assert_eq!(deadlines.begin(), Duration::from_secs(1));
        assert_eq!(deadlines.call(CallKind::Quick), Duration::from_millis(100));
        assert_eq!(deadlines.first_call(), Duration::from_millis(150));
        assert_eq!(
            deadlines.call(CallKind::Reading),
            Duration::from_millis(200)
        );
        assert_eq!(deadlines.call(CallKind::Usage), Duration::from_millis(300));
        assert_eq!(deadlines.margin(), 3);
    }
}
