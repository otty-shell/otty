//! Made-up profiles and Agents mode with them read and saved.

use std::path::PathBuf;
use std::sync::Arc;

use jiff::tz::TimeZone;
use otty_agents::{
    Account, AgentCommand, AgentSession, FoundAccounts, Profile, ProfileId,
    ProfileStatus, Registry,
};
use otty_app_i18n::{self as i18n, Key};

use super::accounts::{chatgpt_login, profiles_with_accounts_loaded};
use super::sessions::sessions_loaded;
use super::{SESSION_VERSION, agents, at, claude_id, codex_id, env};
use crate::agents_setup::AgentsSetup;
use crate::event::{AgentsIntent, AgentsOutcome};
use crate::file_errors::{AgentsSetupError, SaveError};
use crate::state::AgentsState;
use crate::testing::reduce;
use crate::types::{LoadedProfile, LoadedProfiles};

/// The default Claude Code profile in `/home/user/.claude`.
pub(crate) fn claude() -> Profile {
    Profile::default_for(
        claude_id(),
        "Claude Code",
        PathBuf::from("/home/user/.claude"),
    )
}

/// A Claude Code profile the user added, in `/home/user/.claude-work`.
pub(crate) fn claude_work() -> Profile {
    Profile::added(
        ProfileId::new("claude-code-work"),
        claude_id(),
        "Claude Code (Work)",
        PathBuf::from("/home/user/.claude-work"),
    )
}

/// The default Codex profile in `/home/user/.codex`.
pub(crate) fn codex() -> Profile {
    Profile::default_for(
        codex_id(),
        "Codex",
        PathBuf::from("/home/user/.codex"),
    )
}

/// A Codex profile the user added, in `/home/user/.codex-work`.
pub(crate) fn codex_work() -> Profile {
    Profile::added(
        ProfileId::new("codex-work"),
        codex_id(),
        "Codex (Work)",
        PathBuf::from("/home/user/.codex-work"),
    )
}

/// The status of a profile that can be used.
pub(crate) fn connected() -> ProfileStatus {
    ProfileStatus::Connected
}

/// `profile` nobody is logged in with, with the need its agent part gives:
/// a run of the agent's login, such as `codex login`.
pub(crate) fn not_logged_in(profile: &Profile) -> ProfileStatus {
    otty_agents::fixtures::not_logged_in(profile)
}

/// The need the part `part` of the OpenAI plugin gives when the login of
/// `~/.codex` expired: the agent part `codex` on the profile, the provider
/// part `openai` on the account found there. Both give the same title,
/// text and command, `codex login` in that folder (spec
/// 2026-11-23-accounts-apart-from-profiles, Decision 9).
pub(crate) fn codex_login_expired(part: &str) -> otty_agents::PartNeed {
    let login = AgentCommand::new("codex")
        .with_arg("login")
        .with_env("CODEX_HOME", "/home/user/.codex");

    otty_agents::PartNeed::new(
        otty_agents::fixtures::plugin_part("openai", part),
        "login-expired",
        "The login expired",
        "Codex logs in again in a terminal tab.",
        otty_agents::PartNeedAction::Run(login),
    )
}

/// The Codex profile of `~/.codex` whose login expired, as its agent part
/// tells it, and the [`chatgpt_login`] found there with the need its
/// provider part gives.
pub(crate) fn codex_with_expired_login()
-> (Profile, ProfileStatus, Vec<Account>) {
    let status = ProfileStatus::NotLoggedIn(Some(Box::new(
        codex_login_expired("codex"),
    )));
    let account =
        chatgpt_login().with_needs(vec![codex_login_expired("openai")]);

    (codex(), status, vec![account])
}

/// Agents mode entered, with `profiles` read.
pub(crate) fn with_profiles(
    profiles: &[(Profile, ProfileStatus)],
) -> AgentsState {
    with_agents_setup(profiles, AgentsSetup::default())
}

/// Agents mode entered, with `profiles` read from `saved`.
pub(crate) fn with_agents_setup(
    profiles: &[(Profile, ProfileStatus)],
    saved: AgentsSetup,
) -> AgentsState {
    let mut state =
        AgentsState::new(agents(), crate::testing::registry(), env());
    let _ = reduce(&mut state, AgentsIntent::Enter);
    let _ = reduce(&mut state, profiles_loaded_from(profiles, saved));

    state
}

/// The answer of a profiles read that found `profiles`.
pub(crate) fn profiles_loaded(
    profiles: &[(Profile, ProfileStatus)],
) -> AgentsIntent {
    profiles_loaded_from(profiles, AgentsSetup::default())
}

/// The answer of a profiles read that found `profiles` and `saved` in
/// the agents setup.
pub(crate) fn profiles_loaded_from(
    profiles: &[(Profile, ProfileStatus)],
    saved: AgentsSetup,
) -> AgentsIntent {
    AgentsIntent::ProfilesLoaded(loaded_profiles(profiles, saved))
}

/// The answer of a profiles read that found `profiles` just now.
pub(crate) fn fresh_profiles_loaded(
    profiles: &[(Profile, ProfileStatus)],
) -> AgentsIntent {
    AgentsIntent::ProfilesLoaded(LoadedProfiles {
        read_at: super::real_now(),
        ..loaded_profiles(profiles, AgentsSetup::default())
    })
}

/// The answer of a profiles read that found `profiles` and could not read
/// the agents setup because the store said `problem`, when there is one.
pub(crate) fn profiles_loaded_with_problem(
    profiles: &[(Profile, ProfileStatus)],
    problem: Option<&str>,
) -> AgentsIntent {
    AgentsIntent::ProfilesLoaded(LoadedProfiles {
        problem: problem.map(|problem| AgentsSetupError::new(problem.into())),
        ..loaded_profiles(profiles, AgentsSetup::default())
    })
}

/// Read `sessions` of `profile` into `state`.
pub(crate) fn read(
    state: &mut AgentsState,
    profile: &Profile,
    sessions: Vec<AgentSession>,
) {
    let _ = reduce(state, sessions_loaded(profile, sessions));
}

/// Agents mode entered with the registry `registry`, with `profiles` read.
pub(crate) fn with_registry_and_profiles(
    registry: Arc<Registry>,
    profiles: &[(Profile, ProfileStatus)],
) -> AgentsState {
    let mut state = AgentsState::new(agents(), registry, env());
    let _ = reduce(&mut state, AgentsIntent::Enter);
    let _ = reduce(
        &mut state,
        profiles_loaded_from(profiles, AgentsSetup::default()),
    );

    state
}

/// The answer of a profiles read that found `profiles`, each with the
/// accounts found in it, the profiles the user hid, `hidden`, which were
/// not read, and `saved` in the agents setup.
pub(crate) fn profiles_with_hidden_loaded(
    profiles: &[(Profile, ProfileStatus, Vec<Account>)],
    hidden: &[Profile],
    saved: AgentsSetup,
) -> AgentsIntent {
    let AgentsIntent::ProfilesLoaded(mut loaded) =
        profiles_with_accounts_loaded(profiles, saved)
    else {
        unreachable!("a profiles read is made");
    };
    loaded.hidden_profiles = hidden.to_vec();

    AgentsIntent::ProfilesLoaded(loaded)
}

/// `loaded`, the answer of a profiles read, with `versions` as the
/// versions of the agents of its profiles, in their order.
pub(crate) fn with_versions(
    loaded: AgentsIntent,
    versions: &[Option<&str>],
) -> AgentsIntent {
    let AgentsIntent::ProfilesLoaded(mut loaded) = loaded else {
        panic!("a profiles read is given");
    };
    for (entry, version) in loaded.profiles.iter_mut().zip(versions) {
        entry.version = version.map(String::from);
    }

    AgentsIntent::ProfilesLoaded(loaded)
}

/// What a profiles read long ago found: `profiles`, each with the version
/// [`SESSION_VERSION`] from its sessions, and `saved` in the agents setup.
pub(crate) fn loaded_profiles(
    profiles: &[(Profile, ProfileStatus)],
    saved: AgentsSetup,
) -> LoadedProfiles {
    LoadedProfiles {
        profiles: profiles
            .iter()
            .map(|(profile, status)| LoadedProfile {
                profile: profile.clone(),
                status: status.clone(),
                version: Some(String::from(SESSION_VERSION)),
            })
            .collect(),
        hidden_profiles: Vec::new(),
        accounts: FoundAccounts::default(),
        saved: Some(saved),
        problem: None,
        time_zone: Some(TimeZone::UTC),
        read_at: at(0),
    }
}

/// Saved profiles whose found report was already shown, so no report
/// opens over the window.
pub(crate) fn report_shown() -> AgentsSetup {
    AgentsSetup::default().with_found_report_shown()
}

/// The outcome that writes `saved` to the agents setup.
pub(crate) fn save(saved: AgentsSetup) -> AgentsOutcome {
    AgentsOutcome::SaveProfiles {
        saved,
        create_dirs: Vec::new(),
    }
}

/// A save of the agents setup that failed: the disk is full.
pub(crate) fn disk_full() -> SaveError {
    SaveError::NotWritten(AgentsSetupError::new(String::from("disk full")))
}

/// What the user is told of [`disk_full`].
pub(crate) fn disk_full_text() -> String {
    io_failed_text(Key::TplAgentsSaveFailed, "disk full")
}

/// What the user is told in the template `key` when the agents setup
/// fail with the I/O error `reason`, such as "I/O error: disk full".
pub(crate) fn io_failed_text(key: Key, reason: &str) -> String {
    let io_error = i18n::t(Key::ErrIoPrefix);

    i18n::with_error(key, &format!("{io_error}{reason}"))
}
