//! How long OTTY lets the plugin process take before it takes it for hung
//! and starts it again: the deadlines it watches the process with.

use std::time::Duration;

use otty_plugin_host::CallKind;

/// How long a new process may take to set its engine up and load every
/// plugin again; its requests are not watched one by one.
const STARTUP: Duration = Duration::from_secs(60);

/// How long the process may take to begin a request while nothing it runs
/// holds the request back. Begins are fast; it is long on purpose, since it only
/// keeps OTTY from waiting forever on a process that stopped reading: a
/// false alarm on a busy machine restarts the process and fails every
/// waiting call, a late one only makes a rare call wait.
const BEGIN: Duration = Duration::from_secs(30);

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

    /// How long the process may take to begin a request while nothing it
    /// runs holds the request back.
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

    /// How many times its deadline a begun request may run before the
    /// process is taken for hung.
    pub fn margin(&self) -> u32 {
        self.margin
    }

    /// Deadlines of `startup` to start, `begin` to begin a request, and
    /// `quick`, `reading` and `usage` for the calls of each kind, which
    /// may run `margin` times their deadline.
    pub fn new(
        startup: Duration,
        begin: Duration,
        quick: Duration,
        reading: Duration,
        usage: Duration,
        margin: u32,
    ) -> Self {
        Self {
            startup,
            begin,
            quick,
            reading,
            usage,
            margin,
        }
    }
}

impl Default for ProcessDeadlines {
    /// The deadlines OTTY uses: the calls have the deadlines the engine
    /// gives their kinds.
    fn default() -> Self {
        Self::new(
            STARTUP,
            BEGIN,
            CallKind::Quick.deadline(),
            CallKind::Reading.deadline(),
            CallKind::Usage.deadline(),
            MARGIN,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OTTY watches the process with today's deadlines unless it is told
    /// others: a minute to start, 30 s to begin a request, the engine's
    /// deadline of each kind of call, and twice that before a kill.
    #[test]
    fn the_default_deadlines_are_the_ones_otty_uses() {
        let deadlines = ProcessDeadlines::default();

        assert_eq!(deadlines.startup(), Duration::from_secs(60));
        assert_eq!(deadlines.begin(), Duration::from_secs(30));
        for kind in [CallKind::Quick, CallKind::Reading, CallKind::Usage] {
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
            Duration::from_millis(200),
            Duration::from_millis(300),
            3,
        );

        assert_eq!(deadlines.startup(), Duration::from_secs(5));
        assert_eq!(deadlines.begin(), Duration::from_secs(1));
        assert_eq!(deadlines.call(CallKind::Quick), Duration::from_millis(100));
        assert_eq!(
            deadlines.call(CallKind::Reading),
            Duration::from_millis(200)
        );
        assert_eq!(deadlines.call(CallKind::Usage), Duration::from_millis(300));
        assert_eq!(deadlines.margin(), 3);
    }
}
