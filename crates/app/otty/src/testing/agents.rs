//! Agents mode in the states the tests start from: made-up profiles and
//! sessions, told to the feature as if they were read. Nothing is read
//! from disk and no agent's program runs.

use std::path::PathBuf;
use std::time::SystemTime;

use otty_agents::{AgentId, AgentSession, Profile, ProfileStatus, SessionId};
use otty_app_agents::{
    AgentsCtx, AgentsIntent, LaunchAsk, LaunchThen, LoadedProfile,
    LoadedProfiles, LoadedSessions, SessionsRead,
};
use otty_app_domain::mode::Mode;
use otty_app_modes::ModesIntent;
use otty_app_slots::Component;
use otty_ui_term::settings::{LocalSessionOptions, SessionKind};

use crate::app::App;
use crate::dispatch::{self, AgentPlace};
use crate::message::AppEvent;

/// The project folder of the made-up sessions.
pub(crate) const PROJECT: &str = "/work/otty";
/// The title of the made-up sessions.
pub(crate) const SESSION_TITLE: &str = "Fix the tabs";

/// The answer to the ask of a launch of a new session of `profile`, or
/// of `session`, in a tab named `title` in `folder`, as the io crate gives
/// it: the agent asked for its command here, on the test's thread.
pub(crate) fn launched_in_tab(
    app: &App,
    profile: Profile,
    session: Option<&str>,
    title: &str,
    folder: PathBuf,
) -> AppEvent {
    let ask = LaunchAsk {
        profile,
        session: session.map(SessionId::new),
        then: LaunchThen::Tab {
            title: title.to_string(),
            folder,
        },
    };
    let launched =
        otty_agents::agent_of(app.agents.known_agents(), ask.profile.agent())
            .expect("the agent of the profile")
            .launch(&ask.profile, ask.session.as_ref());

    AppEvent::Agents(AgentsIntent::Launched { ask, launched })
}

/// The session of an agent's command as it comes back built off the UI
/// thread: a tab named `title` that starts the made-up agent in `folder`.
pub(crate) fn session_built_in_tab(title: &str, folder: PathBuf) -> AppEvent {
    let options = LocalSessionOptions::default()
        .with_program("/usr/bin/codex")
        .with_working_directory(folder);
    let place = AgentPlace::Tab {
        title: title.to_string(),
    };

    AppEvent::AgentSessionBuilt(Box::new(dispatch::AgentSession::new(
        place,
        SessionKind::from_local_options(options),
    )))
}

/// The default Codex profile in a made-up home folder.
pub(crate) fn codex_profile() -> Profile {
    Profile::default_for(
        AgentId::new("codex"),
        "Codex",
        PathBuf::from("/home/user/.codex"),
    )
}

/// The news that `profiles` were read, each with its state, and an
/// the agents setup that say the Found by OTTY report was shown, so it does
/// not open over the tests.
pub(crate) fn profiles_loaded(
    profiles: Vec<(Profile, ProfileStatus)>,
) -> AgentsIntent {
    loaded(
        profiles,
        otty_app_agents::AgentsSetup::default().with_found_report_shown(),
    )
}

/// The news that `profiles` were read on the first start: an empty
/// the agents setup, so the Found by OTTY report opens.
pub(crate) fn first_start_profiles_loaded(
    profiles: Vec<(Profile, ProfileStatus)>,
) -> AgentsIntent {
    loaded(profiles, otty_app_agents::AgentsSetup::default())
}

/// The news that no profile was read, with `saved` in the agents setup.
pub(crate) fn saved_loaded(
    saved: otty_app_agents::AgentsSetup,
) -> AgentsIntent {
    loaded(Vec::new(), saved)
}

/// The news that `profile` has one session, `id`, titled
/// [`SESSION_TITLE`] in [`PROJECT`].
pub(crate) fn one_session_loaded(profile: Profile, id: &str) -> AgentsIntent {
    let session = AgentSession::new(
        SessionId::new(id),
        PathBuf::from(PROJECT),
        SESSION_TITLE,
        SystemTime::UNIX_EPOCH,
    );

    AgentsIntent::SessionsLoaded(LoadedSessions {
        profile,
        sessions: SessionsRead::Read(vec![session]),
        missing_folders: Vec::new(),
    })
}

/// Nobody is logged in with the profile: the need of the Codex part runs
/// `codex login`.
pub(crate) fn not_logged_in() -> ProfileStatus {
    let login = otty_agents::AgentCommand::new("codex").with_arg("login");

    ProfileStatus::NotLoggedIn(Some(Box::new(
        otty_agents::fixtures::login_need("openai", "codex", login),
    )))
}

/// The text the Codex part gives in the need of [`not_logged_in`].
const NOT_LOGGED_IN_TEXT: &str = "Nobody is logged in with this config folder.";

/// The line of the need of [`not_logged_in`]: the part's text and the
/// whole command its button runs.
pub(crate) fn not_logged_in_line() -> String {
    let runs = otty_app_i18n::filled(
        otty_app_i18n::Key::TplAgentsNeedRunsCommand,
        &[("command", "'codex' 'login'")],
    );

    format!("{NOT_LOGGED_IN_TEXT} {runs}")
}

/// Show Agents mode in `app` and tell it that [`codex_profile`] was read,
/// not logged in: a session can start with it.
pub(crate) fn show_codex(app: &mut App) {
    let _ = dispatch::dispatch(
        app,
        AppEvent::Modes(ModesIntent::Select(Mode::Agents)),
    );
    let loaded = profiles_loaded(vec![(codex_profile(), not_logged_in())]);

    let _ = dispatch::dispatch(app, AppEvent::Agents(loaded));
}

/// The ctx of an Agents intent handled now, with the pointer at the top
/// left corner of an empty main area, no pane of Terminal mode and no
/// shell told.
pub(crate) fn agents_ctx() -> AgentsCtx<'static> {
    AgentsCtx {
        cursor: iced::Point::ORIGIN,
        screen_size: iced::Size::ZERO,
        has_local_pane: false,
        local_folder: None,
        shell: "",
        now: SystemTime::now(),
        new_profile_id: otty_agents::ProfileId::new("new-profile"),
    }
}

/// Show Agents mode in `app` as [`show_codex`] does, with one Codex
/// session, `c1`, in [`PROJECT`].
pub(crate) fn show_codex_with_a_session(app: &mut App) {
    show_codex(app);

    let _ = app.agents.reduce(
        one_session_loaded(codex_profile(), "c1"),
        crate::testing::agents::agents_ctx(),
    );
}

/// The news that `profiles` were read, each with its state, and `saved`
/// in the agents setup.
fn loaded(
    profiles: Vec<(Profile, ProfileStatus)>,
    saved: otty_app_agents::AgentsSetup,
) -> AgentsIntent {
    let profiles = profiles
        .into_iter()
        .map(|(profile, status)| LoadedProfile {
            profile,
            status,
            version: None,
        })
        .collect();

    AgentsIntent::ProfilesLoaded(LoadedProfiles {
        profiles,
        hidden_profiles: Vec::new(),
        accounts: otty_agents::FoundAccounts::default(),
        saved: Some(saved),
        problem: None,
        time_zone: None,
        read_at: SystemTime::UNIX_EPOCH,
    })
}
