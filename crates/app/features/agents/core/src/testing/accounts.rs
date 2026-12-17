//! Made-up accounts, own logins, keys and the limits of a subscription.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use otty_agents::{
    Account, AccountKind, AccountUsage, AgentCommand, AgentId, Billing,
    ExtraUsage, FoundAccounts, FoundIn, GivenKey, KeyRef, LimitWindow, Limits,
    OwnLogin, Profile, ProfileStatus, ProviderId, Registry, SourceError,
    Subscription, UsagePart, WindowId,
};

use super::profiles::{claude, codex, connected, loaded_profiles};
use super::{agents, at, claude_id, codex_id, env, now, registry};
use crate::agents_setup::AgentsSetup;
use crate::event::{AgentsIntent, AgentsOutcome};
use crate::state::AgentsState;
use crate::testing::reduce;
use crate::types::LoadedProfiles;

/// A key of OpenAI the OpenAI plugin found in the default Codex profile,
/// known by the fingerprint of the key.
pub(crate) fn key_account() -> Account {
    Account::new(
        "openai",
        ProviderId::new("openai"),
        "key:made-up-0001",
        "key ••••0001",
        AccountKind::Key,
        vec![found_in(codex_id(), "/home/user/.codex")],
    )
}

/// The profile folder `folder` of the agent `agent`, where a provider part
/// found an account.
pub(crate) fn found_in(agent: AgentId, folder: &str) -> FoundIn {
    FoundIn::profile(agent, PathBuf::from(folder))
}

/// `account` as its part found it in the folders `found_in`.
pub(crate) fn found_in_folders(
    account: &Account,
    found_in: Vec<FoundIn>,
) -> Account {
    Account::new(
        account.plugin(),
        account.provider().clone(),
        account.key().id(),
        account.name(),
        account.kind(),
        found_in,
    )
    .with_plan(account.plan().map(String::from))
    .with_needs(account.needs().to_vec())
}

/// The admin key the provider part of Anthropic asks for under the slot
/// `admin`, for the bill of an organization.
pub(crate) fn key_ask() -> otty_agents::KeyAsk {
    let need =
        otty_agents::fixtures::key_need("anthropic", "anthropic", "admin");

    match need.action() {
        otty_agents::PartNeedAction::AskKey(ask) => ask.clone(),
        _ => unreachable!("the fixture asks for a key"),
    }
}

/// The need of the Anthropic part that asks for the admin key of the
/// [`organization`]: the bill reads with it.
pub(crate) fn bill_key_needed() -> SourceError {
    SourceError::NeedsUser(Box::new(otty_agents::fixtures::key_need(
        "anthropic",
        "anthropic",
        "admin",
    )))
}

/// The need of the Codex part of the OpenAI plugin whose login expired:
/// the read waits for the user to run Codex, which renews it.
pub(crate) fn login_expired() -> SourceError {
    let need = otty_agents::PartNeed::new(
        otty_agents::fixtures::plugin_part("openai", "codex"),
        "login-expired",
        "The login expired",
        "Open Codex: it renews the login.",
        otty_agents::PartNeedAction::Run(AgentCommand::new("codex")),
    );

    SourceError::NeedsUser(Box::new(need))
}

/// The need of the Tealcloud part whose key the provider refused: the
/// button opens the page of the keys.
pub(crate) fn refused_key_need() -> SourceError {
    let need = otty_agents::PartNeed::new(
        otty_agents::fixtures::plugin_part("tealcloud", "tealcloud"),
        "new-key",
        "The key was refused",
        "Make a new key on its page.",
        otty_agents::PartNeedAction::OpenPage(String::from(
            "https://platform.tealcloud.example/api_keys",
        )),
    );

    SourceError::NeedsUser(Box::new(need))
}

/// Limits with one window, "5 hours", `percent` used, that resets an hour
/// after [`now`].
pub(crate) fn five_hour_limits(percent: f64) -> Limits {
    let resets_at = now() + Duration::from_secs(3600);

    let window = LimitWindow::new(WindowId::hours(5), percent, Some(resets_at));

    Limits::new(
        Billing::Subscription(Subscription::new(vec![window], None, None)),
        None,
    )
}

/// A reading of a subscription, as in the review of PR #140: the
/// five-hour window `five_hours` and the weekly one `weekly` used, in
/// percent, the extra usage `extra` spent in dollars, and the parts named
/// `missing`. A value left `None` is absent from the reading.
pub(crate) fn subscription_reading(
    five_hours: Option<f64>,
    weekly: Option<f64>,
    extra: Option<f64>,
    missing: Vec<UsagePart>,
) -> Result<AccountUsage, SourceError> {
    let windows = [
        (WindowId::hours(5), five_hours),
        (WindowId::days(7), weekly),
    ]
    .into_iter()
    .filter_map(|(id, percent)| Some(LimitWindow::new(id, percent?, None)))
    .collect();
    let extra = extra.map(|spent| {
        ExtraUsage::new(Some(spent), None, Some(String::from("USD")))
    });
    let usage = Subscription::new(windows, None, extra);

    Ok(limits_usage(
        Limits::new(Billing::Subscription(usage), None).with_missing(missing),
    ))
}

/// A subscription reading of the five-hour window `percent` used, the
/// credits `credits` left and the extra usage `extra` spent in dollars, each
/// on its own, with the parts named `missing`.
pub(crate) fn five_hours_and_credits(
    percent: Option<f64>,
    credits: Option<f64>,
    extra: Option<f64>,
    missing: Vec<UsagePart>,
) -> AccountUsage {
    let windows = percent
        .map(|percent| LimitWindow::new(WindowId::hours(5), percent, None))
        .into_iter()
        .collect();
    let credits = credits
        .map(|left| otty_agents::Credits::new(Some(left), None, None, None));
    let extra = extra.map(|spent| {
        ExtraUsage::new(Some(spent), None, Some(String::from("USD")))
    });
    let usage = Subscription::new(windows, credits, extra);

    limits_usage(
        Limits::new(Billing::Subscription(usage), None).with_missing(missing),
    )
}

/// The answer of a read while Agents mode was away that OTTY deferred: it
/// started no program for it.
pub(crate) fn deferred_usage() -> Result<AccountUsage, SourceError> {
    Err(SourceError::NotAvailable(
        otty_agents::Unavailable::ProgramsNotStartedAway,
    ))
}

/// Agents mode on screen with the [`chatgpt_login`] found in Codex.
pub(crate) fn chatgpt_on_screen() -> AgentsState {
    with_accounts(
        &[(codex(), connected(), vec![chatgpt_login()])],
        AgentsSetup::default(),
    )
}

/// The usage of a subscription whose provider part read `limits`.
pub(crate) fn limits_usage(limits: Limits) -> AccountUsage {
    AccountUsage::Limits(limits)
}

/// The answer of a read of the usage of `account` that ended at
/// `read_at`.
pub(crate) fn usage_loaded(
    account: &Account,
    usage: Result<AccountUsage, SourceError>,
    read_at: SystemTime,
) -> AgentsIntent {
    AgentsIntent::AccountUsageLoaded(crate::types::LoadedAccountUsage {
        account: account.clone(),
        usage,
        read_at,
        waits_for_screen: false,
    })
}

/// The answer of a read of `account` while Agents mode was away that ended
/// at `read_at` with `usage`, although OTTY refused to start a program for
/// it: one read on screen catches up the rest.
pub(crate) fn usage_loaded_refused(
    account: &Account,
    usage: AccountUsage,
    read_at: SystemTime,
) -> AgentsIntent {
    AgentsIntent::AccountUsageLoaded(crate::types::LoadedAccountUsage {
        account: account.clone(),
        usage: Ok(usage),
        read_at,
        waits_for_screen: true,
    })
}

/// Whether `outcomes` ask for the usage of `account`.
pub(crate) fn asks_usage_of(
    outcomes: &[AgentsOutcome],
    account: &Account,
) -> bool {
    outcomes.iter().any(|outcome| {
        matches!(outcome, AgentsOutcome::LoadAccountUsage { account: read, .. }
            if read.is_same_account(account))
    })
}

/// Codex logged in to the [`chatgpt_login`], with `limits` read at
/// `at(10)`.
pub(crate) fn chatgpt_with_limits(limits: Limits) -> AgentsState {
    let mut state = with_accounts(
        &[(codex(), connected(), vec![chatgpt_login()])],
        AgentsSetup::default(),
    );
    let _ = reduce(
        &mut state,
        usage_loaded(&chatgpt_login(), Ok(limits_usage(limits)), at(10)),
    );

    state
}

/// A made-up Anthropic Console organization, paid per token, the
/// Anthropic plugin found in the default Claude Code folder.
pub(crate) fn organization() -> Account {
    Account::new(
        "anthropic",
        ProviderId::new("anthropic"),
        "org:made-up-org",
        "dev@example.com",
        AccountKind::Organization,
        vec![found_in(claude_id(), "/home/user/.claude")],
    )
}

/// A made-up Anthropic Console organization with the id `id`, read by the
/// made-up plugin `example`, found in the default Claude Code folder.
pub(crate) fn made_up_organization(id: &str) -> Account {
    Account::new(
        "example",
        ProviderId::new("anthropic"),
        format!("org:{id}"),
        "dev@example.com",
        AccountKind::Organization,
        vec![found_in(claude_id(), "/home/user/.claude")],
    )
}

/// A made-up Claude subscription the Anthropic plugin found in the
/// default Claude Code folder.
pub(crate) fn claude_login() -> Account {
    Account::new(
        "anthropic",
        ProviderId::new("anthropic"),
        "claude:made-up-account",
        "dev@example.com",
        AccountKind::Subscription,
        vec![found_in(claude_id(), "/home/user/.claude")],
    )
}

/// A made-up key the provider part `provider` of the plugin of the same
/// id found in the Claude Code folder.
pub(crate) fn found_key(provider: &str) -> Account {
    Account::new(
        provider,
        ProviderId::new(provider),
        format!("key:made-up-{provider}"),
        "key ••••a1f3",
        AccountKind::Key,
        vec![found_in(claude_id(), "/home/user/.claude")],
    )
}

/// Claude Code with the key `account` found in it, whose own read
/// answered `usage` at `at(10)`.
pub(crate) fn with_key_read(
    account: &Account,
    usage: Result<otty_agents::AccountUsage, SourceError>,
) -> AgentsState {
    let mut state = with_accounts(
        &[(claude(), connected(), vec![account.clone()])],
        AgentsSetup::default(),
    );
    let _ = reduce(
        &mut state,
        AgentsIntent::AccountUsageLoaded(crate::types::LoadedAccountUsage {
            account: account.clone(),
            usage,
            read_at: at(10),
            waits_for_screen: false,
        }),
    );

    state
}

/// A made-up ChatGPT subscription the OpenAI plugin found in the default
/// Codex folder.
pub(crate) fn chatgpt_login() -> Account {
    chatgpt_login_in("/home/user/.codex")
}

/// The [`chatgpt_login`] as found in the Codex folder `folder`.
pub(crate) fn chatgpt_login_in(folder: &str) -> Account {
    Account::new(
        "openai",
        ProviderId::new("openai"),
        "chatgpt:made-up-account",
        "you@example.com",
        AccountKind::Subscription,
        vec![found_in(codex_id(), folder)],
    )
}

/// OTTY's own login of Codex of the tests, made by the OpenAI part.
pub(crate) fn codex_own_login() -> OwnLogin {
    OwnLogin::new("6f0c1e2a", "openai", ProviderId::new("openai"), codex_id())
}

/// A second own login of Codex of the tests, made by the OpenAI part.
pub(crate) fn second_codex_own_login() -> OwnLogin {
    OwnLogin::new("7a1d2b3c", "openai", ProviderId::new("openai"), codex_id())
}

/// OTTY's own login of Claude Code of the tests, made by the Anthropic
/// part.
pub(crate) fn claude_own_login() -> OwnLogin {
    OwnLogin::new(
        "6f0c1e2a",
        "anthropic",
        ProviderId::new("anthropic"),
        claude_id(),
    )
}

/// The folder of the installed plugins of the tests, which holds OTTY's
/// own logins.
pub(crate) const PLUGINS_FOLDER: &str = "/home/user/.local/share/otty/plugins";

/// The folder of [`codex_own_login`] in the folder of the OpenAI plugin.
pub(crate) const OWN_LOGIN_FOLDER: &str =
    "/home/user/.local/share/otty/plugins/openai/accounts/6f0c1e2a";

/// The [`chatgpt_login`] as found in OTTY's own login only.
pub(crate) fn chatgpt_own_login() -> Account {
    let own = FoundIn::own_login("6f0c1e2a", OWN_LOGIN_FOLDER);

    found_in_folders(&chatgpt_login(), vec![own])
}

/// The [`chatgpt_login`] as found in `~/.codex` and in OTTY's own login.
pub(crate) fn chatgpt_login_in_both() -> Account {
    let own = FoundIn::own_login("6f0c1e2a", OWN_LOGIN_FOLDER);
    let codex = found_in(codex_id(), "/home/user/.codex");

    found_in_folders(&chatgpt_login(), vec![codex, own])
}

/// Agents mode entered with Codex connected, [`codex_own_login`] saved in
/// `saved`, and `accounts` found by the provider parts.
pub(crate) fn with_own_login_in(
    accounts: Vec<Account>,
    saved: AgentsSetup,
) -> AgentsState {
    let mut state = AgentsState::new(agents(), registry(), env());
    let _ = reduce(&mut state, AgentsIntent::Enter);

    let saved = saved.with_own_login(codex_own_login());
    let mut loaded = loaded_profiles(&[(codex(), connected())], saved);
    loaded.accounts = FoundAccounts::new(accounts, Vec::new());
    let _ = reduce(&mut state, AgentsIntent::ProfilesLoaded(loaded));

    state
}

/// [`with_own_login_in`] with nothing else in the agents setup.
pub(crate) fn with_own_login(accounts: Vec<Account>) -> AgentsState {
    with_own_login_in(accounts, AgentsSetup::default())
}

/// The key the user gave for [`organization`] under the slot `admin`,
/// after a need of its provider part asked for it: the variable
/// `ANTHROPIC_ORG_KEY`.
pub(crate) fn given_key() -> GivenKey {
    GivenKey::new("admin", KeyRef::EnvVar(String::from("ANTHROPIC_ORG_KEY")))
}

/// What the agents setup holds with the [`given_key`] of the
/// [`organization`].
pub(crate) fn saved_with_given_key() -> AgentsSetup {
    let given = given_key();

    AgentsSetup::default().with_given_key_of(
        &organization(),
        given.slot(),
        Some(given.key().clone()),
    )
}

/// Agents mode entered, with `profiles` read from `saved`, each with the
/// accounts found in it.
pub(crate) fn with_accounts(
    profiles: &[(Profile, ProfileStatus, Vec<Account>)],
    saved: AgentsSetup,
) -> AgentsState {
    with_accounts_in(registry(), profiles, saved)
}

/// [`with_accounts`] with `registry` naming the agents and providers.
pub(crate) fn with_accounts_in(
    registry: Arc<Registry>,
    profiles: &[(Profile, ProfileStatus, Vec<Account>)],
    saved: AgentsSetup,
) -> AgentsState {
    let mut state = AgentsState::new(agents(), registry, env());
    let _ = reduce(&mut state, AgentsIntent::Enter);
    let _ = reduce(&mut state, profiles_with_accounts_loaded(profiles, saved));

    state
}

/// Agents mode away, as at the start of OTTY, with `profiles` read, each
/// with the accounts found in it: the reads of their usage may not start
/// the agent's program.
pub(crate) fn with_accounts_in_background(
    profiles: &[(Profile, ProfileStatus, Vec<Account>)],
) -> AgentsState {
    let mut state = AgentsState::new(agents(), registry(), env());
    let _ = reduce(&mut state, AgentsIntent::LoadInBackground);
    let _ = reduce(
        &mut state,
        profiles_with_accounts_loaded(profiles, AgentsSetup::default()),
    );

    state
}

/// Limits with nothing in them, as a read gives that could not read
/// them: no window and no credits.
pub(crate) fn no_limits_usage() -> AccountUsage {
    limits_usage(Limits::new(
        Billing::Subscription(Subscription::default()),
        None,
    ))
}

/// The answer of a profiles read that found `profiles`, each with the
/// accounts a provider part found in its folder, and `saved` in
/// the agents setup. An account given for two profiles is one account found
/// in both folders, as its part tells it.
pub(crate) fn profiles_with_accounts_loaded(
    profiles: &[(Profile, ProfileStatus, Vec<Account>)],
    saved: AgentsSetup,
) -> AgentsIntent {
    let shown: Vec<_> = profiles
        .iter()
        .map(|(profile, status, _)| (profile.clone(), status.clone()))
        .collect();
    let mut accounts: Vec<Account> = Vec::new();
    for (profile, _, found) in profiles {
        let place = FoundIn::profile(
            profile.agent().clone(),
            profile.config_dir().to_path_buf(),
        );
        for account in found {
            match accounts
                .iter_mut()
                .find(|kept| kept.is_same_account(account))
            {
                Some(kept) => {
                    let mut places = kept.found_in().to_vec();
                    places.push(place.clone());
                    *kept = found_in_folders(kept, places);
                },
                None => accounts
                    .push(found_in_folders(account, vec![place.clone()])),
            }
        }
    }

    let loaded = LoadedProfiles {
        accounts: FoundAccounts::new(accounts, Vec::new()),
        ..loaded_profiles(&shown, saved)
    };
    AgentsIntent::ProfilesLoaded(loaded)
}
