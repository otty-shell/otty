//! Made-up sessions, the folders of their projects and what starts them.

use std::path::{Path, PathBuf};

use otty_agents::{
    AgentCommand, AgentSession, Profile, SessionId, SourceError, SourceFailure,
    SourceId, Unavailable,
};

use super::at;
use super::profiles::{claude, codex, connected, read, with_profiles};
use crate::event::{AgentsIntent, AgentsOutcome};
use crate::state::AgentsState;
use crate::testing::reduce;
use crate::types::{
    FolderAsker, FolderQuery, LoadedFolder, LoadedSessions, SessionsRead,
};

/// A session `id` titled after it, in `folder`, changed at `seconds`.
pub(crate) fn session(id: &str, folder: &str, seconds: u64) -> AgentSession {
    AgentSession::new(
        SessionId::new(id),
        PathBuf::from(folder),
        format!("Title of {id}"),
        at(seconds),
    )
}

/// A session `id` titled `title` in `/work/otty`, changed at `seconds`.
pub(crate) fn titled_session(
    id: &str,
    title: &str,
    seconds: u64,
) -> AgentSession {
    AgentSession::new(
        SessionId::new(id),
        PathBuf::from("/work/otty"),
        title,
        at(seconds),
    )
}

/// A failure of the session files of a profile: the plugin part that
/// reads them finds none.
pub(crate) fn no_files() -> SourceFailure {
    let no_sessions =
        Err(SourceError::NotAvailable(Unavailable::NoSessionFiles));

    match otty_agents::fixtures::walked::<()>([(
        SourceId::AgentPart,
        no_sessions,
    )]) {
        Err(failures) => failures.into_iter().next().expect("one failure"),
        Ok(_) => unreachable!("the source never answers"),
    }
}

/// The answer of a sessions read of `profile` that found `sessions`.
pub(crate) fn sessions_loaded(
    profile: &Profile,
    sessions: Vec<AgentSession>,
) -> AgentsIntent {
    AgentsIntent::SessionsLoaded(LoadedSessions {
        profile: profile.clone(),
        sessions: SessionsRead::Read(sessions),
        missing_folders: Vec::new(),
    })
}

/// The default Claude Code and Codex profiles, connected, with sessions in
/// `/work/otty` from both and in `/work/site` from Claude Code.
pub(crate) fn two_agents_with_sessions() -> AgentsState {
    let mut state =
        with_profiles(&[(claude(), connected()), (codex(), connected())]);
    read(
        &mut state,
        &claude(),
        vec![
            session("c1", "/work/otty", 100),
            session("c2", "/work/site", 300),
        ],
    );
    read(&mut state, &codex(), vec![session("x1", "/work/otty", 200)]);

    state
}

/// The folders of the projects of `state`, in their order.
pub(crate) fn folders(state: &AgentsState) -> Vec<&Path> {
    state
        .profiles()
        .projects()
        .iter()
        .map(|project| project.folder())
        .collect()
}

/// What the folder field of `asker` asks about the typed `folder`: the
/// folders in `list_in` whose name starts with `prefix`.
pub(crate) fn folder_query(
    asker: FolderAsker,
    folder: &str,
    list_in: &str,
    prefix: &str,
) -> FolderQuery {
    FolderQuery {
        asker,
        folder: PathBuf::from(folder),
        list_in: PathBuf::from(list_in),
        prefix: String::from(prefix),
    }
}

/// The answer about `query`: whether its folder is there, and the folders
/// it suggests.
pub(crate) fn loaded_folder(
    query: FolderQuery,
    is_folder: bool,
    suggestions: &[&str],
) -> LoadedFolder {
    LoadedFolder {
        query,
        is_folder,
        suggestions: suggestions.iter().map(PathBuf::from).collect(),
    }
}

/// The answer about `query` as it reaches Agents mode.
pub(crate) fn folder_looked_up(
    query: FolderQuery,
    is_folder: bool,
    suggestions: &[&str],
) -> AgentsIntent {
    AgentsIntent::FolderLookedUp(loaded_folder(query, is_folder, suggestions))
}

/// Select the project of `folder`.
pub(crate) fn select_project(state: &mut AgentsState, folder: &str) {
    let _ = reduce(state, AgentsIntent::SelectProject(PathBuf::from(folder)));
}

/// The terminal tab titled `title` that runs `command` in `folder`.
pub(crate) fn open_tab(
    title: &str,
    folder: &str,
    command: AgentCommand,
) -> AgentsOutcome {
    AgentsOutcome::OpenTab {
        title: String::from(title),
        folder: PathBuf::from(folder),
        command,
    }
}

/// The tab that fixes what a profile needs: it runs `command` in `folder`
/// and is titled `title`; once it closes, the profiles are read again.
pub(crate) fn open_fix_tab(
    title: &str,
    folder: &str,
    command: AgentCommand,
) -> AgentsOutcome {
    AgentsOutcome::OpenFixTab {
        title: String::from(title),
        folder: PathBuf::from(folder),
        command,
    }
}

/// `outcomes`, each ask of a launch answered as the io crate answers it:
/// the agent asked for its command, here on the test's thread, and the
/// answer reduced.
#[allow(
    clippy::disallowed_methods,
    reason = "the tests answer the launch the io crate answers"
)]
pub(crate) fn answer_launches(
    state: &mut AgentsState,
    outcomes: Vec<AgentsOutcome>,
) -> Vec<AgentsOutcome> {
    let mut answered = Vec::new();

    for outcome in outcomes {
        let AgentsOutcome::Launch(ask) = outcome else {
            answered.push(outcome);
            continue;
        };
        let launched = state
            .agent(ask.profile.agent())
            .map(|agent| agent.launch(&ask.profile, ask.session.as_ref()))
            .expect("the agent of the profile");
        answered
            .extend(reduce(state, AgentsIntent::Launched { ask, launched }));
    }

    answered
}

/// [`reduce`], each ask of a launch answered ([`answer_launches`]).
pub(crate) fn reduce_launched(
    state: &mut AgentsState,
    intent: AgentsIntent,
) -> Vec<AgentsOutcome> {
    let outcomes = reduce(state, intent);

    answer_launches(state, outcomes)
}
