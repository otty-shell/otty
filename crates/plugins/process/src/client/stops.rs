//! How a stop of the plugin process reads: why it ended, what the
//! requests it had begun tell of whose fault it was, and what each request
//! that was not answered fails with.

use std::collections::{BTreeSet, HashMap};

use otty_plugin_types::ProcessStop;

use super::running::Pending;
use crate::blame::Stop;
use crate::request_error::Unanswered;

/// How a process ended.
pub(super) enum Ending {
    /// It ended, or sent or took what OTTY can not read or write, for this
    /// reason.
    Exited(String),
    /// These requests ran past their margin.
    Hung(BTreeSet<u64>),
    /// It did not set up and load the plugins in time.
    StartedLate,
    /// It ran no request it had begun and did not begin a waiting one in
    /// time: it no longer reads its requests. No plugin's code ran.
    Unresponsive,
    /// It is another build than OTTY.
    Mismatch,
}

impl Ending {
    /// The reason in plain words, for the log and the failed requests.
    pub(super) fn reason(&self) -> String {
        match self {
            Ending::Exited(reason) => reason.clone(),
            Ending::Hung(_) => "a call ran far past its deadline".to_string(),
            Ending::StartedLate => {
                "it did not load the plugins in time".to_string()
            },
            Ending::Unresponsive => {
                "it did not begin the requests sent to it".to_string()
            },
            Ending::Mismatch => stop_text(ProcessStop::OttyUpdated).to_string(),
        }
    }
}

/// What the requests `pending` of a process that ended as `ending` tell
/// of its stop. Only those it began count: the plugin of a hung one; the
/// plugin that was loading; else the one plugin whose requests ran. A
/// begun request of no plugin, such as the setup, leaves the stop
/// unattributed.
pub(super) fn stop_of(
    pending: &HashMap<u64, Pending>,
    ending: &Ending,
) -> Stop {
    let begun = || pending.values().filter(|pending| pending.has_begun());

    match ending {
        Ending::Hung(hung) => {
            let plugins: BTreeSet<String> = hung
                .iter()
                .filter_map(|id| pending.get(id))
                .filter(|pending| pending.has_begun())
                .filter_map(|pending| pending.plugin().map(String::from))
                .collect();
            match plugins.is_empty() {
                true => Stop::Unattributed,
                false => Stop::Hung(plugins),
            }
        },
        Ending::Exited(_) => {
            let loading = begun()
                .find(|pending| pending.is_load())
                .and_then(|pending| pending.plugin().map(String::from));
            if loading.is_none()
                && begun().any(|pending| pending.plugin().is_none())
            {
                return Stop::Unattributed;
            }
            let running = begun()
                .filter_map(|pending| pending.plugin().map(String::from))
                .collect();

            Stop::Exited { loading, running }
        },
        _ => Stop::Unattributed,
    }
}

/// What the request `id`, `pending`, fails with after the process ended as
/// `ending` for `reason`: its fault when it began and its plugin is one of
/// `culprits`, a stop for anyone else.
pub(super) fn failure_of(
    id: u64,
    pending: &Pending,
    ending: &Ending,
    culprits: &BTreeSet<String>,
    reason: &str,
) -> Unanswered {
    let is_culprit = pending.has_begun()
        && pending
            .plugin()
            .is_some_and(|plugin| culprits.contains(plugin));

    match ending {
        Ending::Hung(hung) if is_culprit && hung.contains(&id) => {
            Unanswered::TooSlow(pending.deadline())
        },
        Ending::Exited(_) if is_culprit => {
            Unanswered::Crashed(reason.to_string())
        },
        _ => Unanswered::Stopped(reason.to_string()),
    }
}

/// Why OTTY starts the process no more, in plain words.
pub(super) fn stop_text(stop: ProcessStop) -> &'static str {
    match stop {
        ProcessStop::TooOften => {
            "it stopped too often; Restart plugins in Plugins mode starts it"
        },
        ProcessStop::OttyUpdated => "OTTY was updated; restart OTTY",
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::super::running::testing::{begun, load, pending, quick};
    use super::super::unanswered::call_error;
    use super::*;
    use crate::blame::Blame;
    use crate::part_call_error::PartCallError;

    fn exited() -> Ending {
        Ending::Exited("it ended".to_string())
    }

    /// Only the requests the process began tell whose fault a stop was;
    /// the load that began names its plugin.
    #[test]
    fn only_begun_requests_count_and_a_begun_load_names_its_plugin() {
        let requests = HashMap::from([
            (1, begun(&load(), Some("opencode"))),
            (2, pending(&quick(), Some("openai"), false)),
        ]);

        let stop = stop_of(&requests, &exited());

        assert_eq!(
            stop,
            Stop::Exited {
                loading: Some("opencode".to_string()),
                running: BTreeSet::from(["opencode".to_string()]),
            }
        );
    }

    /// The reviewer's case: a crash while the setup or a removal of a
    /// compiled plugin ran is no plugin's, not the plugin that happened to
    /// run beside it.
    #[test]
    fn a_begun_request_of_no_plugin_leaves_the_stop_unattributed() {
        let requests = HashMap::from([
            (1, begun(&quick(), None)),
            (2, begun(&quick(), Some("openai"))),
        ]);

        let stop = stop_of(&requests, &exited());

        assert_eq!(stop, Stop::Unattributed);
    }

    /// A compile names the plugin being installed.
    #[test]
    fn a_begun_compile_names_the_plugin_being_installed() {
        let requests =
            HashMap::from([(1, begun(&quick(), Some("new-plugin")))]);

        let stop = stop_of(&requests, &exited());

        assert_eq!(
            stop,
            Stop::Exited {
                loading: None,
                running: BTreeSet::from(["new-plugin".to_string()]),
            }
        );
    }

    /// A hang of a request the process never began is no plugin's.
    #[test]
    fn a_hang_of_requests_not_begun_is_unattributed() {
        let requests =
            HashMap::from([(1, pending(&quick(), Some("openai"), false))]);

        let stop = stop_of(&requests, &Ending::Hung(BTreeSet::from([1])));

        assert_eq!(stop, Stop::Unattributed);
    }

    /// The culprit's request fails as its fault; every other as a stop.
    #[test]
    fn only_the_culprit_fails_as_its_fault() {
        let culprit = begun(&quick(), Some("a"));
        let other = begun(&quick(), Some("b"));
        let culprits = BTreeSet::from(["a".to_string()]);

        let culprit_why =
            failure_of(1, &culprit, &exited(), &culprits, "it ended");
        let other_why = failure_of(2, &other, &exited(), &culprits, "it ended");

        assert!(matches!(culprit_why, Unanswered::Crashed(_)));
        assert!(matches!(
            call_error(&other_why),
            PartCallError::ProcessStopped(_)
        ));
    }

    /// A process that began no request in time ran no plugin's code:
    /// nobody is blamed or paused, the stop counts towards the limit of
    /// stops, and each waiting call fails as a stop, not as its part's
    /// fault.
    #[test]
    fn an_unresponsive_process_blames_nobody() {
        let requests =
            HashMap::from([(1, pending(&quick(), Some("openai"), false))]);
        let ending = Ending::Unresponsive;

        let stop = stop_of(&requests, &ending);
        let verdict = Blame::default().stopped(&stop, Instant::now());
        let why = failure_of(
            1,
            &requests[&1],
            &ending,
            verdict.culprits(),
            &ending.reason(),
        );

        assert_eq!(stop, Stop::Unattributed);
        assert!(verdict.is_unattributed() && verdict.paused().is_empty());
        assert!(matches!(call_error(&why), PartCallError::ProcessStopped(_)));
    }
}
