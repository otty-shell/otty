//! The page of one profile in the main area (spec 2026-11-19, Decision
//! 6): what it needs from the user, a line with a plain fact, the usage
//! block and its facts. No line under the title, and no accounts: nothing
//! links a profile to an account (spec
//! 2026-11-23-accounts-apart-from-profiles, Decision 1). Where a number
//! comes from is the plugin's business (issue 19 of spec
//! 2026-11-19-agent-plugins).

use std::path::Path;
use std::time::SystemTime;

use otty_agents::{AgentSession, Profile, ProfileStatus, SourceFailure};
use otty_app_domain::folder_path::tilde_path;
use otty_app_i18n::{self as i18n, Key};

use super::entry_icon::{EntryIcon, agent_icon};
use super::needs::{NeedViewModel, needs_of_profile};
use super::numbers_card::NumbersCard;
use super::read_by::profile_read_by;
use super::usage_block::{UsageBlockViewModel, UsageSubject};
use super::usage_groups::UsageSource;
use super::{FactViewModel, UNKNOWN};
use crate::failure_text::failure_reasons;
use crate::last_good::KeptAnswer;
use crate::profiles::profile_state::ProfileState;
use crate::state::AgentsState;
use crate::usage::UsageTab;

/// The page of one profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProfilePageViewModel {
    /// The profile, sent with the buttons.
    pub(crate) profile: Profile,
    /// The icon of the agent.
    pub(crate) icon: EntryIcon,
    /// The profile name.
    pub(crate) name: String,
    /// What the profile needs from the user; the block shows only when
    /// there is any.
    pub(crate) needs: Vec<NeedViewModel>,
    /// A plain fact, not a task, such as "Coder has no sessions yet".
    pub(crate) info: Option<String>,
    /// Why the sessions could not be read, when the last read failed.
    pub(crate) failure: Option<String>,
    /// The Usage card: a spinner while the tokens are counted, the usage
    /// block once they were, or "Numbers not found" when the agent can not
    /// count them; `None` for a hidden profile, which is not read.
    pub(crate) usage: Option<NumbersCard<UsageBlockViewModel>>,
    /// Profile info: Agent, Version, Folder, Projects, Sessions and Read
    /// by.
    pub(crate) facts: Vec<FactViewModel>,
}

impl ProfilePageViewModel {
    /// Build the page of the shown profile `shown` at `now`, the time the
    /// ages count from.
    pub(crate) fn of(
        state: &AgentsState,
        shown: &ProfileState,
        now: SystemTime,
    ) -> Self {
        let profile = shown.profile();
        let agent = state.agent_name(profile.agent());

        Self {
            profile: profile.clone(),
            icon: agent_icon(state, profile.agent()),
            name: profile.name().to_string(),
            needs: needs_of_profile(state, shown),
            info: info(agent, shown),
            failure: shown.failures().map(failure_text),
            usage: Some(usage_card(state, shown, now)),
            facts: facts(state, shown),
        }
    }

    /// The page of the profile the user hid: nothing of it is read, so
    /// under the title it says so, and Profile info has only its agent and
    /// its folder.
    pub(crate) fn hidden(state: &AgentsState, profile: &Profile) -> Self {
        let home = state.env().home();
        let facts = vec![
            FactViewModel::new(
                i18n::t(Key::AgentsAgent),
                state.agent_name(profile.agent()).to_string(),
            ),
            FactViewModel::new(
                i18n::t(Key::AgentsFieldFolder),
                tilde_path(profile.config_dir(), home),
            ),
        ];

        Self {
            profile: profile.clone(),
            icon: agent_icon(state, profile.agent()),
            name: profile.name().to_string(),
            needs: Vec::new(),
            info: Some(i18n::t(Key::AgentsHiddenProfileNote).to_string()),
            failure: None,
            usage: None,
            facts,
        }
    }
}

/// The Usage card of `shown` at `now`: "Numbers not found" while its agent
/// counts no tokens, a spinner while nothing was counted yet, only why the
/// count failed while no count ended well, and the last good numbers
/// greyed after a failed count.
fn usage_card(
    state: &AgentsState,
    shown: &ProfileState,
    now: SystemTime,
) -> NumbersCard<UsageBlockViewModel> {
    let title = i18n::t(Key::AgentsUsage);
    let spend = shown.spend();
    if !spend.has_counter() {
        return NumbersCard::NotFound { title };
    }

    let kept = spend.kept();
    let counted = match kept {
        KeptAnswer::Nothing => return NumbersCard::Loading { title },
        KeptAnswer::OnlyFailure(_) => None,
        KeptAnswer::Answer { value, .. } => Some(value),
    };

    let sources: Vec<UsageSource> = counted
        .map(|counted| UsageSource {
            name: shown.profile().name(),
            spend: counted,
        })
        .into_iter()
        .collect();
    let subject =
        UsageSubject::of(state, &sources, None, &UsageTab::PROFILE_PAGE);
    let block = UsageBlockViewModel::of(&subject, state.usage(), now);

    let block = match kept {
        KeptAnswer::OnlyFailure(error) => block.only_failure(error),
        KeptAnswer::Answer {
            read_at,
            failure: Some(error),
            ..
        } => block.with_stale(read_at, error, state.time_zone()),
        _ => block,
    };
    NumbersCard::Numbers(block)
}

/// The line of a plain fact once the sessions were read and there are
/// none: the agent is installed but not used yet when its agent part says
/// no one logged in, else it has no sessions yet. Whatever accounts were
/// found in its folder change nothing (spec
/// 2026-11-23-accounts-apart-from-profiles, Decision 1).
fn info(agent: &str, shown: &ProfileState) -> Option<String> {
    if !shown.sessions().is_some_and(<[_]>::is_empty) {
        return None;
    }

    let is_unused = matches!(shown.status(), ProfileStatus::NotLoggedIn(_));
    let key = if is_unused {
        Key::TplAgentsInstalledNotUsed
    } else {
        Key::TplAgentsNoSessionsYet
    };

    Some(i18n::filled(key, &[("agent", agent)]))
}

/// Profile info: the agent, its version, the folder, once the sessions
/// were read how many projects and sessions there are ("—" before), and
/// the plugin that reads the agent.
fn facts(state: &AgentsState, shown: &ProfileState) -> Vec<FactViewModel> {
    let profile = shown.profile();
    let home = state.env().home();
    let version = state.profiles().version_of(shown).unwrap_or(UNKNOWN);
    let sessions = shown.sessions();

    let projects = sessions.map_or_else(
        || String::from(UNKNOWN),
        |sessions| {
            let mut folders: Vec<&Path> =
                sessions.iter().map(AgentSession::folder).collect();
            folders.sort();
            folders.dedup();
            folders.len().to_string()
        },
    );
    let count = sessions.map_or_else(
        || String::from(UNKNOWN),
        |sessions| sessions.len().to_string(),
    );

    vec![
        FactViewModel::new(
            i18n::t(Key::AgentsAgent),
            state.agent_name(profile.agent()).to_string(),
        ),
        FactViewModel::new(
            i18n::t(Key::AgentsColumnVersion),
            version.to_string(),
        ),
        FactViewModel::new(
            i18n::t(Key::AgentsFieldFolder),
            tilde_path(profile.config_dir(), home),
        ),
        FactViewModel::new(i18n::t(Key::AgentsProjects), projects),
        FactViewModel::new(i18n::t(Key::AgentsSessions), count),
        profile_read_by(state, profile.agent()),
    ]
}

/// The note of a failed read of the sessions: each way of reading them
/// and why it failed, such as "files: not available: no session files".
fn failure_text(failures: &[SourceFailure]) -> String {
    i18n::with_error(Key::TplAgentsSessionsFailed, &failure_reasons(failures))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::{
        Account, DaySpend, ModelTokens, ProjectModelTokens, ProviderRef, Spend,
        TokenCount,
    };

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::model::NeedFixViewModel;
    use crate::need::NeedAction;
    use crate::testing::{
        SESSION_VERSION, at_list_prices, chatgpt_login, claude, codex,
        connected, month_spend, not_logged_in, now, price_table, read, reduce,
        session, set_prices, spend_loaded, tokens_and_money, usage_loaded,
        with_accounts,
    };
    use crate::types::SpendCount;
    use crate::usage::{UsagePeriod, UsageTab};

    /// 1 000 tokens of gpt-5 in otty today, 2026-11-16, through OpenAI.
    fn spend() -> Spend {
        let tokens =
            ModelTokens::new(Some("gpt-5"), TokenCount::new(1_000, 0, 0), 1)
                .with_provider(Some(ProviderRef::of_id("openai")))
                .with_money(at_list_prices(1_000));
        let part = ProjectModelTokens::new(
            Some(PathBuf::from("/work/otty")),
            tokens.clone(),
        );

        Spend::new(
            vec![
                DaySpend::new(jiff::civil::date(2026, 11, 16), vec![tokens])
                    .with_parts(vec![part]),
            ],
            Vec::new(),
        )
    }

    /// Codex of `status` with `accounts`, its sessions read and its
    /// tokens of [`spend`] counted.
    fn codex_with(
        status: ProfileStatus,
        accounts: Vec<Account>,
        spent: Spend,
    ) -> AgentsState {
        let mut state = with_accounts(
            &[(codex(), status, accounts)],
            AgentsSetup::default(),
        );
        read(
            &mut state,
            &codex(),
            vec![
                session("c1", "/work/otty", 999_820),
                session("c2", "/work/site", 500),
                session("c3", "/work/otty", 400),
            ],
        );
        let _ = reduce(
            &mut state,
            spend_loaded(&codex(), SpendCount::Counted(spent), now()),
        );
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));

        state
    }

    fn page(state: &AgentsState) -> ProfilePageViewModel {
        let shown = state.selected_profile().expect("a profile is selected");

        ProfilePageViewModel::of(state, shown, now())
    }

    /// The usage block of `card`, when the card shows numbers.
    fn numbers(
        card: Option<NumbersCard<UsageBlockViewModel>>,
    ) -> Option<UsageBlockViewModel> {
        match card? {
            NumbersCard::Numbers(block) => Some(block),
            _ => None,
        }
    }

    /// The Usage card with its spinner.
    fn loading_usage() -> Option<NumbersCard<UsageBlockViewModel>> {
        Some(NumbersCard::Loading {
            title: i18n::t(Key::AgentsUsage),
        })
    }

    /// The Usage card that says "Numbers not found".
    fn usage_not_found() -> Option<NumbersCard<UsageBlockViewModel>> {
        Some(NumbersCard::NotFound {
            title: i18n::t(Key::AgentsUsage),
        })
    }

    /// Owner, 2026-12-02: the Usage card stays while the tokens are
    /// counted, with a spinner, and says "Numbers not found" when the agent
    /// can not count them.
    #[test]
    fn the_usage_card_loads_then_finds_no_numbers_without_a_counter() {
        let mut state = with_accounts(
            &[(codex(), connected(), Vec::new())],
            AgentsSetup::default(),
        );
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));
        let counting = page(&state).usage;

        let _ = reduce(
            &mut state,
            spend_loaded(&codex(), SpendCount::NoCounter, now()),
        );
        let no_counter = page(&state).usage;

        assert_eq!(counting, loading_usage());
        assert_eq!(no_counter, usage_not_found());
    }

    /// A hidden profile is not read: its page has no Usage card.
    #[test]
    fn a_hidden_profile_has_no_usage_card() {
        let state = with_accounts(
            &[(codex(), connected(), Vec::new())],
            AgentsSetup::default(),
        );

        let vm = ProfilePageViewModel::hidden(&state, &codex());

        assert_eq!(vm.usage, None);
    }

    fn fact(key: Key, value: &str) -> FactViewModel {
        FactViewModel::new(i18n::t(key), String::from(value))
    }

    /// Spec 2026-11-23, Decision 1: the page of a profile logged in to an
    /// account shows its usage and its info, and no account: there is no
    /// Pays through, and the tabs have no By account.
    #[test]
    fn a_subscription_shows_its_usage_and_its_info_and_no_account() {
        let state = codex_with(connected(), vec![chatgpt_login()], spend());

        let vm = page(&state);

        assert_eq!(vm.name, "Codex");
        assert_eq!(vm.icon, crate::testing::agent_icon("codex"));
        assert!(vm.needs.is_empty());
        assert_eq!(vm.info, None);
        let usage = numbers(vm.usage).expect("the usage shows");
        assert_eq!(usage.period, UsagePeriod::SevenDays);
        assert_eq!(usage.tab, UsageTab::ByModel);
        assert_eq!(usage.tabs, [UsageTab::ByProject, UsageTab::ByModel]);
        assert_eq!(
            vm.facts,
            [
                fact(Key::AgentsAgent, "Codex"),
                fact(Key::AgentsColumnVersion, SESSION_VERSION),
                fact(Key::AgentsFieldFolder, "~/.codex"),
                fact(Key::AgentsProjects, "2"),
                fact(Key::AgentsSessions, "3"),
                FactViewModel::linked(
                    i18n::t(Key::AgentsFieldReadBy),
                    String::from("OpenAI 0.1.0"),
                    String::from("openai")
                ),
            ]
        );
    }

    /// Review 8: ~/work/api is named "work/api" in the list of projects,
    /// next to ~/api, so the By project tab of a profile names it so too,
    /// even when only it has tokens in the period.
    #[test]
    fn a_project_has_one_name_on_the_by_project_tab_and_in_the_list() {
        let api = "/home/user/work/api";
        let tokens =
            ModelTokens::new(Some("gpt-5"), TokenCount::new(1_000, 0, 0), 1);
        let part = ProjectModelTokens::new(Some(PathBuf::from(api)), tokens);
        let spent = Spend::new(
            vec![
                DaySpend::new(jiff::civil::date(2026, 11, 16), Vec::new())
                    .with_parts(vec![part]),
            ],
            Vec::new(),
        );
        let mut state = codex_with(connected(), Vec::new(), spent);
        read(
            &mut state,
            &codex(),
            vec![
                session("c1", api, 500),
                session("c2", "/home/user/api", 400),
            ],
        );
        let _ =
            reduce(&mut state, AgentsIntent::ShowUsageTab(UsageTab::ByProject));

        let usage = numbers(page(&state).usage).expect("the usage shows");

        let rows: Vec<(&str, &str)> = usage
            .rows
            .iter()
            .map(|row| (row.key.as_str(), row.name.as_str()))
            .collect();
        assert_eq!(rows, [(api, "work/api")]);
        assert_eq!(
            crate::model::project::project_name(&state, Path::new(api)),
            "work/api"
        );
    }

    /// Codex of `status` with no sessions, `accounts` found in its folder
    /// and the usage of each of them read and failed, selected.
    fn unused_codex_with(
        status: ProfileStatus,
        accounts: Vec<Account>,
    ) -> AgentsState {
        let mut state = with_accounts(
            &[(codex(), status, accounts.clone())],
            AgentsSetup::default(),
        );
        read(&mut state, &codex(), Vec::new());
        for account in &accounts {
            let down = otty_agents::SourceError::Network(String::from("down"));
            let _ = reduce(&mut state, usage_loaded(account, Err(down), now()));
        }
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));

        state
    }

    /// Issue 11 of spec 2026-11-23-accounts-apart-from-profiles: nothing
    /// of a profile's page depends on the accounts found in its folder or
    /// on what was read of them, logged in or not.
    #[test]
    fn a_profile_page_is_the_same_with_and_without_accounts() {
        for status in [connected(), not_logged_in(&codex())] {
            let with = unused_codex_with(
                status.clone(),
                vec![chatgpt_login(), crate::testing::key_account()],
            );
            let without = unused_codex_with(status.clone(), Vec::new());

            assert_eq!(page(&with), page(&without), "{status:?}");
        }
    }

    /// The last good numbers stay greyed after a failed count; a count
    /// that never ended well shows only its failure.
    #[test]
    fn a_failed_count_keeps_the_last_good_usage_or_shows_the_failure() {
        let mut state = codex_with(connected(), vec![chatgpt_login()], spend());
        let down = || {
            SpendCount::Failed(otty_agents::SourceError::Network(String::from(
                "down",
            )))
        };
        let _ = reduce(&mut state, spend_loaded(&codex(), down(), now()));
        let stale =
            numbers(page(&state).usage).expect("the last good usage stays");
        let mut never = with_accounts(
            &[(codex(), connected(), vec![chatgpt_login()])],
            AgentsSetup::default(),
        );
        let _ = reduce(&mut never, spend_loaded(&codex(), down(), now()));
        let _ = reduce(&mut never, AgentsIntent::SelectProfile(codex()));
        let failed = numbers(page(&never).usage).expect("the failure shows");

        assert!(stale.is_stale);
        assert_eq!(stale.rows.len(), 1);
        assert!(stale.failure.is_some());
        assert!(failed.rows.is_empty());
        assert_eq!(failed.line, None);
        assert!(failed.failure.is_some());
    }

    fn in_days(amount: &str, count: &str) -> Option<String> {
        Some(i18n::filled(
            Key::TplAgentsAmountInDays,
            &[("amount", amount), ("count", count)],
        ))
    }

    /// Issue 14 of spec 2026-11-23: the money shows next to the tokens,
    /// "…" while the prices are not read, then the money of a profile
    /// logged in with a subscription too: its tokens at API prices, with
    /// "~" in the total and the mark "at API prices" (Decision 3).
    #[test]
    fn the_money_of_a_subscription_shows_next_to_its_tokens() {
        let mut state =
            codex_with(connected(), vec![chatgpt_login()], month_spend());

        let before = numbers(page(&state).usage).expect("the usage shows");
        set_prices(&mut state, price_table());
        let priced = numbers(page(&state).usage).expect("the usage shows");

        assert_eq!(before.line, in_days(&tokens_and_money("700K", "…"), "7"));
        assert_eq!(before.rows[0].money, "…");
        assert_eq!(before.money_kind, None);
        assert_eq!(
            priced.line,
            in_days(&tokens_and_money("700K", "~$0.88"), "7")
        );
        assert_eq!(priced.rows[0].tokens, "700K");
        assert_eq!(priced.rows[0].money, "$0.88");
        let mark = priced
            .money_kind
            .as_ref()
            .and_then(crate::model::MoneyKind::mark)
            .expect("the money is marked");
        assert_eq!(mark.label, i18n::t(Key::AgentsApiPricesMark));
    }

    /// Issue 14: the bars of the page are as tall as their tokens, and the
    /// tooltip of a bar says the tokens and the money.
    #[test]
    fn the_bars_are_as_tall_as_their_tokens_and_say_both() {
        let mut state = codex_with(connected(), Vec::new(), month_spend());
        set_prices(&mut state, price_table());

        let usage = numbers(page(&state).usage).expect("the usage shows");

        assert_eq!(usage.bars[6].value, 100_000, "tokens, not micro-dollars");
        assert_eq!(
            usage.bars[6].tip,
            i18n::filled(
                Key::TplAgentsBarTip,
                &[
                    ("point", "Nov 16"),
                    ("amount", &tokens_and_money("100K", "~$0.13"))
                ]
            )
        );
    }

    /// The usage block of the page after each intent of `intents`.
    fn usage_after(
        state: &mut AgentsState,
        intents: &[AgentsIntent],
    ) -> Vec<UsageBlockViewModel> {
        intents
            .iter()
            .map(|intent| {
                let _ = reduce(state, intent.clone());
                numbers(page(state).usage).expect("the usage shows")
            })
            .collect()
    }

    /// Owner, 2026-11-23: the period switch of the page. Today has a bar
    /// per hour, 7 and 30 days a bar per day with today the last, and the
    /// total under the title follows.
    #[test]
    fn each_period_shows_its_own_bars_and_total() {
        let mut state =
            codex_with(connected(), vec![chatgpt_login()], month_spend());

        let shown = usage_after(
            &mut state,
            &[
                AgentsIntent::PickPeriod(UsagePeriod::Today),
                AgentsIntent::PickPeriod(UsagePeriod::ThirtyDays),
                AgentsIntent::PickPeriod(UsagePeriod::SevenDays),
            ],
        );

        let [today, month, week] = shown.as_slice() else {
            panic!("three blocks: {shown:?}");
        };
        let today_word = i18n::t(Key::AgentsToday).to_string();
        assert_eq!(today.period, UsagePeriod::Today);
        assert_eq!(today.bars.len(), 24);
        assert_eq!(today.bars[9].value, 100_000);
        assert_eq!(
            today.line,
            Some(i18n::filled(
                Key::TplAgentsAmountToday,
                &[("amount", &tokens_and_money("100K", "…"))]
            ))
        );
        assert_eq!(
            today.axis,
            Some((String::from("00:00"), String::from("23:00")))
        );
        assert_eq!(month.period, UsagePeriod::ThirtyDays);
        assert_eq!(month.bars.len(), 30);
        assert_eq!(month.line, in_days(&tokens_and_money("3M", "…"), "30"));
        assert_eq!(month.current, Some(29), "today is the last bar");
        assert_eq!(
            month.axis,
            Some((String::from("Oct 18"), today_word.clone()))
        );
        assert_eq!(week.period, UsagePeriod::SevenDays);
        assert_eq!(week.bars.len(), 7);
        assert_eq!(week.line, in_days(&tokens_and_money("700K", "…"), "7"));
        assert_eq!(week.axis, Some((String::from("Nov 10"), today_word)));
    }

    /// The module doc of `usage.rs`: the choices of the profile pages are
    /// the same for every profile. A period picked on one page shows on
    /// the next and on the first again.
    #[test]
    fn the_choices_stay_when_another_profile_shows() {
        let mut state = with_accounts(
            &[
                (codex(), connected(), Vec::new()),
                (claude(), connected(), Vec::new()),
            ],
            AgentsSetup::default(),
        );
        for profile in [codex(), claude()] {
            let _ = reduce(
                &mut state,
                spend_loaded(
                    &profile,
                    SpendCount::Counted(month_spend()),
                    now(),
                ),
            );
        }
        set_prices(&mut state, price_table());
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));

        let shown = usage_after(
            &mut state,
            &[
                AgentsIntent::PickPeriod(UsagePeriod::Today),
                AgentsIntent::SelectProfile(claude()),
                AgentsIntent::SelectProfile(codex()),
            ],
        );

        for usage in &shown[1..] {
            assert_eq!(usage.period, UsagePeriod::Today);
            assert_eq!(usage.bars.len(), 24);
        }
    }

    #[test]
    fn a_profile_with_no_sessions_says_so_in_its_info_line() {
        let mut used = with_accounts(
            &[(codex(), connected(), vec![chatgpt_login()])],
            AgentsSetup::default(),
        );
        read(&mut used, &codex(), Vec::new());
        let _ = reduce(&mut used, AgentsIntent::SelectProfile(codex()));
        let mut unused = with_accounts(
            &[(codex(), crate::testing::not_logged_in(&codex()), Vec::new())],
            AgentsSetup::default(),
        );
        read(&mut unused, &codex(), Vec::new());
        let _ = reduce(&mut unused, AgentsIntent::SelectProfile(codex()));

        let used = page(&used);
        let unused = page(&unused);

        assert_eq!(
            used.info,
            Some(i18n::filled(
                Key::TplAgentsNoSessionsYet,
                &[("agent", "Codex")]
            ))
        );
        assert_eq!(
            unused.info,
            Some(i18n::filled(
                Key::TplAgentsInstalledNotUsed,
                &[("agent", "Codex")]
            ))
        );
        assert_eq!(unused.needs.len(), 1);
        assert_eq!(
            unused.needs[0].fix,
            Some(NeedFixViewModel {
                label: i18n::filled(
                    Key::TplAgentsNeedRun,
                    &[("command", "codex login")]
                ),
                action: Some(NeedAction::Run {
                    title: String::from("Codex"),
                    command: otty_agents::AgentCommand::new("codex")
                        .with_arg("login"),
                }),
            })
        );
        assert!(unused.facts.contains(&fact(Key::AgentsSessions, "0")));
    }

    /// Issue 12 of spec 2026-11-23-accounts-apart-from-profiles: an added
    /// folder that is there but still empty, which the agent part finds
    /// (OpenCode needs no login), says plainly that it has no sessions
    /// yet, with no need and no error.
    #[test]
    fn an_empty_found_profile_has_no_sessions_yet_and_no_error() {
        let work = crate::testing::codex_work();
        let mut state = with_accounts(
            &[(work.clone(), connected(), Vec::new())],
            AgentsSetup::default(),
        );
        read(&mut state, &work, Vec::new());
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(work));

        let vm = page(&state);

        assert!(vm.needs.is_empty(), "{:?}", vm.needs);
        assert_eq!(vm.failure, None);
        assert_eq!(
            vm.info,
            Some(i18n::filled(
                Key::TplAgentsNoSessionsYet,
                &[("agent", "Codex")]
            ))
        );
        assert!(vm.facts.contains(&fact(Key::AgentsSessions, "0")));
    }

    #[test]
    fn before_the_sessions_are_read_the_counts_are_dashes() {
        let mut state = with_accounts(
            &[(codex(), connected(), Vec::new())],
            AgentsSetup::default(),
        );
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));

        let vm = page(&state);

        assert!(vm.facts.contains(&fact(Key::AgentsProjects, UNKNOWN)));
        assert!(vm.facts.contains(&fact(Key::AgentsSessions, UNKNOWN)));
        assert_eq!(vm.info, None);
        assert_eq!(vm.usage, loading_usage(), "nothing was counted yet");
    }

    #[test]
    fn a_failed_read_of_the_sessions_says_why() {
        let mut state = with_accounts(
            &[(codex(), connected(), Vec::new())],
            AgentsSetup::default(),
        );
        let _ = reduce(
            &mut state,
            AgentsIntent::SessionsLoaded(crate::types::LoadedSessions {
                profile: codex(),
                sessions: crate::types::SessionsRead::Failed(vec![
                    crate::testing::no_files(),
                ]),
                missing_folders: Vec::new(),
            }),
        );
        let _ = reduce(&mut state, AgentsIntent::SelectProfile(codex()));

        let vm = page(&state);

        assert_eq!(
            vm.failure,
            Some(i18n::with_error(
                Key::TplAgentsSessionsFailed,
                &format!(
                    "{}: not available: no session files",
                    i18n::t(Key::AgentsSourcePlugin)
                )
            ))
        );
    }
}
