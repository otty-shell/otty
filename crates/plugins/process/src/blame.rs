//! Whose fault a stop of the plugin process was (ADR 0002, point 3). Only
//! a certain culprit counts: the plugin of a call that hung, the plugin
//! being loaded or installed when the process died, or the one plugin
//! whose requests were running then. When several plugins were running,
//! or a request of no plugin was, nobody is struck: the plugins become
//! suspects, and their requests run one at a time until a stop names a
//! single one, or each of them has answered [`CLEAN_CALLS`] calls.
//!
//! A plugin that was the certain culprit of [`STRIKE_LIMIT`] stops within
//! [`STRIKE_WINDOW`] is paused, whatever it answered between them (owner,
//! 2026-11-27); one that died while it was loaded is paused at once. A
//! plugin with a strike in the window runs alone too, so its next stop
//! names it again.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

/// How many answers a suspect gives before its calls run side by side
/// with the others again.
pub(crate) const CLEAN_CALLS: u32 = 3;

/// How many stops with a plugin as the certain culprit pause it.
pub(crate) const STRIKE_LIMIT: usize = 3;

/// The sliding window the strikes of a plugin are counted in.
pub(crate) const STRIKE_WINDOW: Duration = Duration::from_secs(5 * 60);

/// How a process stopped, as the requests it had begun tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stop {
    /// These plugins' requests ran past their margin.
    Hung(BTreeSet<String>),
    /// The process ended or crashed while it loaded `loading`, if it did,
    /// and while requests of `running` had begun and not answered.
    Exited {
        /// The plugin being loaded.
        loading: Option<String>,
        /// The plugins whose requests ran.
        running: BTreeSet<String>,
    },
    /// The process did not set up and load the plugins in time, ran a
    /// request of no plugin, ran nothing at all, or stopped beginning the
    /// requests sent to it: nobody is blamed.
    Unattributed,
}

/// What a stop leads to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Verdict {
    culprits: BTreeSet<String>,
    paused: Vec<String>,
    is_unattributed: bool,
}

impl Verdict {
    /// The plugins whose running requests caused the stop: their calls
    /// count as failed; every other call that ran does not.
    pub(crate) fn culprits(&self) -> &BTreeSet<String> {
        &self.culprits
    }

    /// The plugins to pause and leave out of the next process.
    pub(crate) fn paused(&self) -> &[String] {
        &self.paused
    }

    /// Whether the stop had no certain culprit, so it counts towards the
    /// limit of stops of the process; a certain culprit's stop counts
    /// towards that plugin's strikes instead.
    pub(crate) fn is_unattributed(&self) -> bool {
        self.is_unattributed
    }

    /// The verdict of a stop with no certain culprit.
    fn unattributed() -> Self {
        Self {
            is_unattributed: true,
            ..Self::default()
        }
    }
}

/// The recent strikes of each plugin and the suspects of the last stops.
#[derive(Debug, Default)]
pub(crate) struct Blame {
    strikes: BTreeMap<String, VecDeque<Instant>>,
    suspects: BTreeMap<String, u32>,
}

impl Blame {
    /// Whether a request of `plugin` runs while no other plugin's runs at
    /// `now`: it is a suspect, or it has a strike in the window.
    pub(crate) fn is_suspect(&self, plugin: &str, now: Instant) -> bool {
        let has_strike = self.strikes.get(plugin).is_some_and(|strikes| {
            strikes
                .iter()
                .any(|at| now.duration_since(*at) < STRIKE_WINDOW)
        });

        has_strike || self.suspects.contains_key(plugin)
    }

    /// The process stopped at `at` as `stop` tells: what follows.
    pub(crate) fn stopped(&mut self, stop: &Stop, at: Instant) -> Verdict {
        match stop {
            Stop::Hung(plugins) => self.struck(plugins, at),
            Stop::Exited {
                loading: Some(plugin),
                ..
            } => {
                self.forget(plugin);
                Verdict {
                    culprits: BTreeSet::from([plugin.clone()]),
                    paused: vec![plugin.clone()],
                    is_unattributed: false,
                }
            },
            Stop::Exited { running, .. } if running.len() == 1 => {
                self.struck(running, at)
            },
            Stop::Exited { running, .. } => {
                for plugin in running {
                    self.suspects.insert(plugin.clone(), CLEAN_CALLS);
                }
                Verdict::unattributed()
            },
            Stop::Unattributed => Verdict::unattributed(),
        }
    }

    /// `plugin` answered a call: a suspect is one answer nearer to
    /// running freely. Its strikes stay until they leave the window.
    pub(crate) fn answered(&mut self, plugin: &str) {
        let Some(left) = self.suspects.get_mut(plugin) else {
            return;
        };

        *left = left.saturating_sub(1);
        if *left == 0 {
            self.suspects.remove(plugin);
        }
    }

    /// Forgets what is known of `plugin`, as when it is paused.
    pub(crate) fn forget(&mut self, plugin: &str) {
        self.strikes.remove(plugin);
        self.suspects.remove(plugin);
    }

    /// One more strike at `at` for each of `culprits`; those with
    /// [`STRIKE_LIMIT`] strikes in the window are paused.
    fn struck(&mut self, culprits: &BTreeSet<String>, at: Instant) -> Verdict {
        let mut paused = Vec::new();

        for plugin in culprits {
            self.suspects.remove(plugin);
            let strikes = self.strikes.entry(plugin.clone()).or_default();
            strikes.retain(|struck| at.duration_since(*struck) < STRIKE_WINDOW);
            strikes.push_back(at);
            if strikes.len() >= STRIKE_LIMIT {
                paused.push(plugin.clone());
            }
        }
        for plugin in &paused {
            self.forget(plugin);
        }

        Verdict {
            culprits: culprits.clone(),
            paused,
            is_unattributed: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugins(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    fn exited(running: &[&str]) -> Stop {
        Stop::Exited {
            loading: None,
            running: plugins(running),
        }
    }

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn the_one_plugin_running_at_three_crashes_in_the_window_is_paused() {
        let mut blame = Blame::default();
        let start = Instant::now();

        let first = blame.stopped(&exited(&["anthropic"]), start);
        let second = blame.stopped(&exited(&["anthropic"]), after(start, 60));
        let third = blame.stopped(&exited(&["anthropic"]), after(start, 120));

        assert_eq!(first.culprits(), &plugins(&["anthropic"]));
        assert!(first.paused().is_empty() && second.paused().is_empty());
        assert_eq!(third.paused(), ["anthropic"]);
        assert!(!third.is_unattributed());
    }

    /// Owner, decision A: answers between the stops do not save a plugin
    /// that keeps stopping the process.
    #[test]
    fn answers_between_the_crashes_do_not_reset_the_strikes() {
        let mut blame = Blame::default();
        let start = Instant::now();

        blame.stopped(&exited(&["anthropic"]), start);
        blame.answered("anthropic");
        blame.stopped(&exited(&["anthropic"]), after(start, 10));
        blame.answered("anthropic");
        let third = blame.stopped(&exited(&["anthropic"]), after(start, 20));

        assert_eq!(third.paused(), ["anthropic"]);
    }

    #[test]
    fn strikes_older_than_the_window_are_forgotten() {
        let mut blame = Blame::default();
        let start = Instant::now();

        blame.stopped(&exited(&["anthropic"]), start);
        blame.stopped(&exited(&["anthropic"]), after(start, 10));
        let later =
            blame.stopped(&exited(&["anthropic"]), start + STRIKE_WINDOW);

        assert!(later.paused().is_empty());
    }

    /// The plugin of the call that hung is struck; the others that ran
    /// are not.
    #[test]
    fn a_hang_strikes_the_plugin_of_the_hung_call() {
        let mut blame = Blame::default();

        let verdict =
            blame.stopped(&Stop::Hung(plugins(&["openai"])), Instant::now());

        assert_eq!(verdict.culprits(), &plugins(&["openai"]));
        assert!(!verdict.is_unattributed());
    }

    /// Several plugins running at a crash: nobody is struck; they are
    /// suspects until a crash names one or each answers three calls. A
    /// struck plugin runs alone while its strike is in the window.
    #[test]
    fn a_crash_with_several_running_makes_suspects_and_strikes_nobody() {
        let mut blame = Blame::default();
        let now = Instant::now();

        let verdict = blame.stopped(&exited(&["a", "b", "c"]), now);
        let are_suspects = ["a", "b", "c"].map(|id| blame.is_suspect(id, now));
        for _ in 0..CLEAN_CALLS {
            blame.answered("b");
        }
        let named = blame.stopped(&exited(&["a"]), now);

        assert!(verdict.culprits().is_empty());
        assert!(verdict.is_unattributed());
        assert_eq!(are_suspects, [true; 3]);
        assert!(!blame.is_suspect("b", now));
        assert!(blame.is_suspect("c", now));
        assert_eq!(named.culprits(), &plugins(&["a"]));
        assert!(
            blame.is_suspect("a", now),
            "a plugin with a strike runs alone"
        );
        assert!(!blame.is_suspect("a", now + STRIKE_WINDOW));
    }

    /// A plugin that took the process down while it was loaded is paused
    /// at once.
    #[test]
    fn a_crash_during_a_load_pauses_the_plugin_at_once() {
        let mut blame = Blame::default();

        let verdict = blame.stopped(
            &Stop::Exited {
                loading: Some("opencode".to_string()),
                running: plugins(&["opencode", "openai"]),
            },
            Instant::now(),
        );

        assert_eq!(verdict.paused(), ["opencode"]);
        assert_eq!(verdict.culprits(), &plugins(&["opencode"]));
    }

    #[test]
    fn a_stop_with_nothing_running_blames_nobody_and_counts() {
        let mut blame = Blame::default();

        let idle = blame.stopped(&exited(&[]), Instant::now());
        let startup = blame.stopped(&Stop::Unattributed, Instant::now());

        assert!(idle.culprits().is_empty() && idle.is_unattributed());
        assert!(startup.culprits().is_empty() && startup.is_unattributed());
    }
}
