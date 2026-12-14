//! The real failures of Agents mode and telling each of them once (spec
//! Decision 10).
//!
//! A real failure is one that is not an expected state: the agents setup that
//! can not be read, a config or session folder that is there but can not
//! be read, a provider part that could not read the usage of an account
//! from an answer OTTY does not expect (the agent probably changed), a
//! price table that is broken or not what OTTY expects, and a read of an
//! account on screen that found no numbers (owner, 2026-12-02). Not logged
//! in and not available are expected and never told, nor is a read while
//! Agents mode is away that found no numbers: the agent's program could
//! not start for it.
//!
//! Each answer of a read is checked: a problem that is there and was not
//! told yet is told, as [`AgentsOutcome::Failed`], or as
//! [`AgentsOutcome::FailedWithPlace`] with the account page for missing numbers; a
//! problem that is gone is forgotten, so it is told again when it comes
//! back. A failed save of the agents setup is not here: it answers the
//! user's own press every time.

use otty_agents::{
    Account, AccountKey, Profile, SourceError, SourceFailure, SourceId,
};
use otty_app_domain::place::AppPlace;
use otty_app_i18n::{self as i18n, Key};

use crate::event::AgentsOutcome;
use crate::failure_text::{agents_setup_error_text, failure_reasons};
use crate::file_errors::AgentsSetupError;
use crate::model::{AccountUsageViewModel, NumbersCard};
use crate::types::{
    LoadedAccountUsage, LoadedPrices, LoadedSessions, SessionsRead,
};

/// The problems the user was told of and that are still there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ToldProblems {
    told: Vec<Problem>,
}

impl ToldProblems {
    /// Take the check of one answer and return the notification of its
    /// problem when it is there and was not told yet. A problem that is
    /// gone is forgotten.
    pub(crate) fn tell(&mut self, check: Check) -> Vec<AgentsOutcome> {
        let Check { problem, text } = check;
        let was_told = self.told.contains(&problem);

        match text {
            Some(text) if !was_told => {
                let notification = notification(&problem, text);
                self.told.push(problem);
                vec![notification]
            },
            Some(_) => Vec::new(),
            None => {
                self.told.retain(|told| *told != problem);
                Vec::new()
            },
        }
    }
}

/// One kind of real failure checked in an answer, with the text that tells
/// it when it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Check {
    problem: Problem,
    text: Option<String>,
}

/// A real failure, by what failed and for which profile or account.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Problem {
    /// The agents setup could not be read.
    AgentsSetupUnreadable,
    /// A config or session folder of the profile is there but could not
    /// be read.
    FolderUnreadable(Profile),
    /// The provider part of the account could not read its usage from
    /// an answer OTTY does not expect.
    UsageChanged(AccountKey),
    /// The LiteLLM price table or its kept prices are broken or not what OTTY
    /// expects.
    PricesUnreadable,
    /// A read of the account that could start the agent's program found
    /// no numbers.
    NumbersNotFound(AccountKey),
}

/// The check of a read of the profiles that could not read the agents setup
/// because of `problem`; `None` when it could.
pub(crate) fn profiles(problem: Option<&AgentsSetupError>) -> Check {
    let text = problem.map(|problem| {
        i18n::with_error(
            Key::TplAgentsProfilesReadFailed,
            &agents_setup_error_text(problem),
        )
    });

    Check {
        problem: Problem::AgentsSetupUnreadable,
        text,
    }
}

/// The check of a read of the profiles that stopped before it answered:
/// the user is told the profiles could not be read, because the read
/// stopped.
pub(crate) fn profiles_read_stopped() -> Check {
    let text = i18n::with_error(
        Key::TplAgentsProfilesReadFailed,
        i18n::t(Key::AgentsReadStopped),
    );

    Check {
        problem: Problem::AgentsSetupUnreadable,
        text: Some(text),
    }
}

/// The check of a read of the sessions: a folder that is there but could
/// not be read.
pub(crate) fn sessions(loaded: &LoadedSessions) -> Check {
    let failures = match &loaded.sessions {
        SessionsRead::Failed(failures) => failures.as_slice(),
        _ => &[],
    };

    let unreadable = only(failures, |error| {
        matches!(error, SourceError::Unreadable { .. })
    });
    let text = (!unreadable.is_empty()).then(|| {
        problem_text(
            Key::TplAgentsFolderUnreadable,
            &loaded.profile,
            &unreadable,
        )
    });

    Check {
        problem: Problem::FolderUnreadable(loaded.profile.clone()),
        text,
    }
}

/// The check of a read of the usage of an account named `name`: its
/// provider part failed with an answer OTTY does not expect.
pub(crate) fn account_usage(loaded: &LoadedAccountUsage, name: &str) -> Check {
    let text = match &loaded.usage {
        Err(error @ SourceError::UnexpectedAnswer(_)) => {
            let failure =
                SourceFailure::new(SourceId::ProviderPart, error.clone());
            let reasons = failure_reasons(&[failure]);
            Some(i18n::filled(
                Key::TplAgentsLimitsChanged,
                &[("name", name), ("error", &reasons)],
            ))
        },
        _ => None,
    };

    Check {
        problem: Problem::UsageChanged(loaded.account.key().clone()),
        text,
    }
}

/// The check of a read of the list prices: a price file that is broken
/// or not what the code expects, also when a later source answered (spec
/// Decision 16). A network failure is expected and never told.
pub(crate) fn prices(loaded: &LoadedPrices) -> Check {
    let failures = match &loaded.prices {
        Ok(answer) => answer.earlier_failures(),
        Err(failures) => failures.as_slice(),
    };

    let unexpected = only(failures, |error| {
        matches!(error, SourceError::UnexpectedAnswer(_))
    });
    let text = (!unexpected.is_empty()).then(|| {
        i18n::with_error(
            Key::TplAgentsPricesUnreadable,
            &failure_reasons(&unexpected),
        )
    });

    Check {
        problem: Problem::PricesUnreadable,
        text,
    }
}

/// The check of the numbers of `account`, named `name`, after a read that
/// could start the agent's program, by its numbers `card` (owner,
/// 2026-12-02): the numbers are not found when the card says so, and
/// there when it shows them. `None` when the card tells neither, such as
/// while it loads or shows only why the read failed: what was told stays.
pub(crate) fn numbers_not_found(
    account: &Account,
    name: &str,
    card: &NumbersCard<AccountUsageViewModel>,
) -> Option<Check> {
    let text = match card {
        NumbersCard::NotFound { .. } => Some(i18n::filled(
            Key::TplAgentsNumbersNotFound,
            &[("name", name)],
        )),
        NumbersCard::Numbers(usage) if usage.has_numbers() => None,
        _ => return None,
    };

    Some(Check {
        problem: Problem::NumbersNotFound(account.key().clone()),
        text,
    })
}

/// The notification that tells `problem` with `text`: missing numbers lead
/// to the page of their account, the others to no place.
fn notification(problem: &Problem, text: String) -> AgentsOutcome {
    match problem {
        Problem::NumbersNotFound(account) => AgentsOutcome::FailedWithPlace {
            text,
            place: AppPlace::AgentsAccount {
                plugin: account.plugin().to_string(),
                account: account.id().to_string(),
            },
        },
        _ => AgentsOutcome::Failed(text),
    }
}

/// The failures among `failures` whose error is one `is_kind` picks.
fn only(
    failures: &[SourceFailure],
    is_kind: impl Fn(&SourceError) -> bool,
) -> Vec<SourceFailure> {
    failures
        .iter()
        .filter(|failure| is_kind(failure.error()))
        .cloned()
        .collect()
}

/// The text of the template `key` for `profile`, with the reasons of
/// `failures`.
fn problem_text(
    key: Key,
    profile: &Profile,
    failures: &[SourceFailure],
) -> String {
    let reasons = failure_reasons(failures);

    i18n::filled(key, &[("name", profile.name()), ("error", &reasons)])
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::{AccountUsage, Unavailable, Unexpected};

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::state::AgentsState;
    use crate::testing::{
        agents, at, chatgpt_login, claude, codex, connected, env,
        five_hour_limits, io_failed_text, limits_usage, no_limits_usage,
        prices_answer, prices_loaded, profiles_loaded_with_problem, reduce,
        sessions_loaded, subscription_reading, usage_loaded, with_accounts,
        with_accounts_in_background, with_profiles,
    };
    use crate::types::LoadedSessions;

    /// The texts of the notifications among `outcomes`, with a place or
    /// without.
    fn told(outcomes: Vec<AgentsOutcome>) -> Vec<String> {
        outcomes
            .into_iter()
            .filter_map(|outcome| match outcome {
                AgentsOutcome::Failed(text)
                | AgentsOutcome::FailedWithPlace { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    /// The notifications among `outcomes` that lead to a place, each with
    /// its place.
    fn told_at(outcomes: Vec<AgentsOutcome>) -> Vec<(String, AppPlace)> {
        outcomes
            .into_iter()
            .filter_map(|outcome| match outcome {
                AgentsOutcome::FailedWithPlace { text, place } => {
                    Some((text, place))
                },
                _ => None,
            })
            .collect()
    }

    /// The failures of one read in which each of `errors` failed its
    /// source.
    fn failures(errors: Vec<(SourceId, SourceError)>) -> Vec<SourceFailure> {
        errors
            .into_iter()
            .map(|(source, error)| SourceFailure::new(source, error))
            .collect()
    }

    fn sessions_failed(errors: Vec<(SourceId, SourceError)>) -> AgentsIntent {
        AgentsIntent::SessionsLoaded(LoadedSessions {
            profile: claude(),
            sessions: SessionsRead::Failed(failures(errors)),
            missing_folders: Vec::new(),
        })
    }

    fn unreadable() -> SourceError {
        SourceError::Unreadable {
            path: PathBuf::from("/home/user/.claude/projects"),
            detail: String::from("Permission denied"),
        }
    }

    fn unexpected() -> SourceError {
        SourceError::UnexpectedAnswer(Unexpected::NotJsonObject)
    }

    fn not_available() -> SourceError {
        SourceError::NotAvailable(Unavailable::NoSessionFiles)
    }

    #[test]
    fn an_unreadable_agents_setup_is_told_once_until_it_is_read() {
        let mut state =
            AgentsState::new(agents(), crate::testing::registry(), env());
        let profiles = [(claude(), connected())];
        let mut read = |problem: Option<&str>| {
            let _ = reduce(&mut state, AgentsIntent::Refresh);
            told(reduce(
                &mut state,
                profiles_loaded_with_problem(&profiles, problem),
            ))
        };

        let first = read(Some("database is locked"));
        let again = read(Some("database is locked"));
        let mended = read(None);
        let broken_again = read(Some("database is locked"));

        let expected = io_failed_text(
            Key::TplAgentsProfilesReadFailed,
            "database is locked",
        );
        assert_eq!(first, std::slice::from_ref(&expected));
        assert!(again.is_empty(), "the same problem is told once");
        assert!(mended.is_empty());
        assert_eq!(broken_again, [expected]);
    }

    #[test]
    fn a_folder_that_can_not_be_read_is_told_once_each_time_it_breaks() {
        let mut state = with_profiles(&[(claude(), connected())]);
        let expected = i18n::filled(
            Key::TplAgentsFolderUnreadable,
            &[
                ("name", "Claude Code"),
                (
                    "error",
                    "Plugin: can not read /home/user/.claude/projects: \
                     Permission denied",
                ),
            ],
        );

        let first = told(reduce(
            &mut state,
            sessions_failed(vec![(SourceId::AgentPart, unreadable())]),
        ));
        let again = told(reduce(
            &mut state,
            sessions_failed(vec![(SourceId::AgentPart, unreadable())]),
        ));
        let mended =
            told(reduce(&mut state, sessions_loaded(&claude(), Vec::new())));
        let broken_again = told(reduce(
            &mut state,
            sessions_failed(vec![(SourceId::AgentPart, unreadable())]),
        ));

        assert_eq!(first, std::slice::from_ref(&expected));
        assert!(again.is_empty());
        assert!(mended.is_empty());
        assert_eq!(broken_again, [expected]);
    }

    /// The ChatGPT subscription found in Codex, with nothing hidden.
    fn with_chatgpt() -> AgentsState {
        with_accounts(
            &[(codex(), connected(), vec![chatgpt_login()])],
            AgentsSetup::default(),
        )
    }

    #[test]
    fn a_part_that_reads_an_account_from_an_unexpected_answer_is_told_once() {
        let mut state = with_chatgpt();

        let first = told(reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Err(unexpected()), at(10)),
        ));
        let again = told(reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Err(unexpected()), at(20)),
        ));

        assert_eq!(first.len(), 1);
        assert!(first[0].contains("you@example.com"), "{first:?}");
        assert!(
            first[0]
                .contains("unexpected answer: the answer is not a JSON object")
        );
        assert!(again.is_empty());
    }

    /// An expired login, a part that is not available and a folder that
    /// is not there are expected.
    #[test]
    fn an_expected_state_is_never_told() {
        let mut state = with_chatgpt();

        let logged_out = told(reduce(
            &mut state,
            usage_loaded(
                &chatgpt_login(),
                Err(crate::testing::login_expired()),
                at(10),
            ),
        ));
        let not_read = told(reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Err(not_available()), at(20)),
        ));
        let no_folder = told(reduce(
            &mut state,
            sessions_failed(vec![(SourceId::AgentPart, not_available())]),
        ));

        assert!(logged_out.is_empty());
        assert!(not_read.is_empty());
        assert!(no_folder.is_empty());
    }

    #[test]
    fn a_broken_price_file_is_told_once_until_it_reads() {
        let mut state = with_profiles(&[(claude(), connected())]);
        let broken = SourceError::UnexpectedAnswer(Unexpected::NotJsonObject);
        let mut read = |failures: &[(SourceId, SourceError)]| {
            told(reduce(
                &mut state,
                prices_loaded(prices_answer(failures, None), at(10)),
            ))
        };

        let first = read(&[
            (SourceId::LiteLlmPrices, broken.clone()),
            (SourceId::KeptPrices, not_available()),
        ]);
        let again = read(&[(SourceId::LiteLlmPrices, broken.clone())]);
        let down = read(&[(
            SourceId::LiteLlmPrices,
            SourceError::Network(String::from("down")),
        )]);
        let broken_again = read(&[(SourceId::KeptPrices, broken.clone())]);

        let text = |source: Key| {
            let name = i18n::t(source);
            i18n::with_error(
                Key::TplAgentsPricesUnreadable,
                &format!("{name}: {broken}"),
            )
        };
        assert_eq!(first, [text(Key::AgentsSourceLitellmPrices)]);
        assert!(again.is_empty(), "the same problem is told once");
        assert!(down.is_empty(), "a network failure is expected");
        assert_eq!(broken_again, [text(Key::AgentsSourceKeptPrices)]);
    }

    /// Owner, 2026-12-02 (spec Decision 10 changed): a read on screen that
    /// finds no numbers is told once, and a press opens the account page.
    /// While the numbers stay missing, also through a failed read, nothing
    /// more is told; once they came back and went missing again, once
    /// more.
    #[test]
    fn numbers_not_found_on_screen_are_told_once_each_time_they_go() {
        let mut state = with_chatgpt();
        let name = crate::accounts::naming::account_name(
            state.registry(),
            state.saved(),
            &chatgpt_login(),
        );
        let mut read = |usage: Result<AccountUsage, SourceError>| {
            told_at(reduce(
                &mut state,
                usage_loaded(&chatgpt_login(), usage, at(10)),
            ))
        };

        let first = read(Ok(no_limits_usage()));
        let again = read(Ok(no_limits_usage()));
        let failed = read(Err(crate::testing::login_expired()));
        let still = read(Ok(no_limits_usage()));
        let back = read(Ok(limits_usage(five_hour_limits(42.0))));
        let gone_again = read(Ok(no_limits_usage()));

        let expected = (
            i18n::filled(Key::TplAgentsNumbersNotFound, &[("name", &name)]),
            AppPlace::AgentsAccount {
                plugin: chatgpt_login().plugin().to_string(),
                account: chatgpt_login().key().id().to_string(),
            },
        );
        assert_eq!(first, std::slice::from_ref(&expected));
        assert!(again.is_empty(), "the numbers stay missing");
        assert!(failed.is_empty(), "a failure says why on the page");
        assert!(still.is_empty(), "the numbers never came back");
        assert!(back.is_empty());
        assert_eq!(gone_again, [expected]);
    }

    /// While Agents mode is away the agent's program may not start, so a
    /// read away tells nothing: the read on screen may find the numbers.
    #[test]
    fn numbers_not_found_away_are_not_told() {
        let mut state = with_accounts_in_background(&[(
            codex(),
            connected(),
            vec![chatgpt_login()],
        )]);

        let away = told(reduce(
            &mut state,
            usage_loaded(&chatgpt_login(), Ok(no_limits_usage()), at(10)),
        ));

        assert!(away.is_empty());
    }

    /// Review of PR #140, points 1, 3 and 4: the money of a key counted at
    /// API prices has no numbers to show when the price read fails and no
    /// prices were kept. Whichever answer ends last, the usage or the
    /// prices, the cards and the notifications end the same: the user is
    /// told once.
    #[test]
    fn numbers_not_found_are_told_whichever_answer_ends_last() {
        let key = crate::testing::found_key("anthropic");
        let spent = otty_agents::Balance::new(None, None)
            .with_spent_this_month(otty_agents::Amount::new(6.0, "USD"))
            .with_spent_by_kind(Some(crate::testing::input_money(6_000_000)));
        let usage = || {
            usage_loaded(&key, Ok(AccountUsage::Balance(spent.clone())), at(10))
        };
        let prices_down = || {
            let down = SourceError::Network(String::from("down"));
            prices_loaded(
                prices_answer(
                    &[
                        (SourceId::LiteLlmPrices, down),
                        (SourceId::KeptPrices, not_available()),
                    ],
                    None,
                ),
                at(10),
            )
        };
        let on_screen = || {
            with_accounts(
                &[(claude(), connected(), vec![key.clone()])],
                AgentsSetup::default(),
            )
        };

        let mut usage_first = on_screen();
        let mut told_usage_first = told(reduce(&mut usage_first, usage()));
        told_usage_first.extend(told(reduce(&mut usage_first, prices_down())));
        let mut prices_first = on_screen();
        let mut told_prices_first =
            told(reduce(&mut prices_first, prices_down()));
        told_prices_first.extend(told(reduce(&mut prices_first, usage())));

        assert_eq!(told_prices_first.len(), 1, "{told_prices_first:?}");
        assert_eq!(told_usage_first, told_prices_first);
    }

    /// Review of PR #140, point 5: of the seven readings of one account
    /// only step 6, the genuine empty answer on screen, tells the numbers
    /// not found, once; the same answer again tells nothing. No reading
    /// that is partial or names parts missing tells anything.
    #[test]
    fn the_review_sequence_tells_numbers_not_found_once() {
        use otty_agents::UsagePart::{ExtraUsage, Window};

        let mut state = with_chatgpt();
        let five_hours = Window { minutes: 300 };
        let weekly = Window { minutes: 10_080 };
        let steps = [
            subscription_reading(Some(30.0), None, Some(10.0), vec![weekly]),
            subscription_reading(
                Some(40.0),
                Some(60.0),
                None,
                vec![ExtraUsage],
            ),
            subscription_reading(
                None,
                Some(65.0),
                Some(15.0),
                vec![five_hours],
            ),
            subscription_reading(
                None,
                None,
                None,
                vec![five_hours, weekly, ExtraUsage],
            ),
            subscription_reading(
                Some(55.0),
                Some(70.0),
                Some(18.0),
                Vec::new(),
            ),
            subscription_reading(None, None, None, Vec::new()),
            subscription_reading(None, None, None, Vec::new()),
            subscription_reading(
                Some(60.0),
                Some(75.0),
                Some(20.0),
                Vec::new(),
            ),
        ];

        let told: Vec<usize> = steps
            .into_iter()
            .map(|usage| {
                let outcomes = reduce(
                    &mut state,
                    usage_loaded(&chatgpt_login(), usage, at(10)),
                );
                told_at(outcomes).len()
            })
            .collect();

        assert_eq!(told, [0, 0, 0, 0, 0, 1, 0, 0]);
    }
}
