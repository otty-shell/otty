//! What the project screen does with the sessions of the selected project:
//! the search and the sort of its table, the selected session, Continue
//! with a double press, Enter or the row menu, the other items of the row
//! menu (Show statistics opens the statistics dialog), New session, and the
//! folder opened in a terminal tab (spec Decisions 3, 6 and 14).

use std::path::{Path, PathBuf};

use otty_agents::{AgentCommand, AgentSession, Profile, ProjectSession};
use otty_ui_kit::components::tag_search::TagSearchAction;

use super::event::{AgentsOutcome, SessionAction};
use super::menus::AgentsMenu;
use super::refused_commands::refused_on_profile;
use super::sessions_table::SessionKey;
use super::state::AgentsState;
use super::stats_dialog;

/// Do what the user did in the search over the table of the selected
/// project.
pub(super) fn search(state: &mut AgentsState, action: TagSearchAction) {
    let Some(schema) = state.session_schema() else {
        return;
    };
    let Some(folder) = state.selected_folder().map(Path::to_path_buf) else {
        return;
    };

    state.table_mut().perform_search(&folder, action, &schema);
}

/// Select the session at `index` of the shown table; `false` when there is
/// no such row.
pub(super) fn select(state: &mut AgentsState, index: usize) -> bool {
    let Some(key) = shown_key(state, index) else {
        return false;
    };

    state.table_mut().select(key);
    true
}

/// Open the page of the profile of the session at `index` of the shown
/// table; nothing when there is no such row.
pub(super) fn open_profile(state: &mut AgentsState, index: usize) {
    let profile = state
        .shown_sessions()
        .get(index)
        .map(|session| session.entry().profile().clone());
    let Some(profile) = profile else {
        return;
    };

    state.select_profile(&profile);
}

/// Select the session at `index` of the shown table and continue it in a
/// terminal tab.
pub(super) fn open(
    state: &mut AgentsState,
    index: usize,
) -> Vec<AgentsOutcome> {
    if !select(state, index) {
        return Vec::new();
    }

    continue_selected(state)
}

/// Continue the selected session of the project on screen in a terminal
/// tab: Enter does it. Nothing happens outside Agents mode, or while the
/// selected session is not shown in the table.
pub(super) fn continue_selected(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    if !state.is_active() {
        return Vec::new();
    }
    let Some(key) = state.table().selected() else {
        return Vec::new();
    };

    let shown = state.shown_sessions();
    let entry = shown.iter().find(|session| key.is_of(session.entry()));
    let Some(entry) = entry.map(|session| session.entry().clone()) else {
        return Vec::new();
    };

    continue_in_tab(state, &entry)
}

/// Select the session at `index` of the shown table and open its menu at
/// the pointer.
pub(super) fn open_menu(
    state: &mut AgentsState,
    index: usize,
) -> Vec<AgentsOutcome> {
    let Some(key) = shown_key(state, index) else {
        return Vec::new();
    };

    state.table_mut().select(key.clone());
    state.open_menu(AgentsMenu::Session(key));
    vec![AgentsOutcome::MenuOpened]
}

/// Do what the item `action` of the open session menu stands for, and
/// close the menu. A session that is no longer in the selected project
/// does nothing.
pub(super) fn act(
    state: &mut AgentsState,
    action: SessionAction,
) -> Vec<AgentsOutcome> {
    let key = match state.menu().map(|open| open.menu()) {
        Some(AgentsMenu::Session(key)) => key.clone(),
        _ => return Vec::new(),
    };
    let _ = state.close_menu();

    let Some(entry) = project_session(state, &key).cloned() else {
        return Vec::new();
    };

    match action {
        SessionAction::Continue => continue_in_tab(state, &entry),
        SessionAction::ContinueInSplit => continue_in_split(state, &entry),
        SessionAction::CopyResumeCommand => copy_resume_command(state, &entry),
        SessionAction::CopySessionId => {
            let id = entry.session().id().as_str().to_string();
            vec![AgentsOutcome::CopyText(id)]
        },
        SessionAction::ShowStatistics => {
            stats_dialog::show_session(state, &entry)
        },
    }
}

/// Open the folder of the selected project in a terminal tab with the
/// user's shell, unless the folder is gone.
pub(super) fn open_project_folder(state: &AgentsState) -> Vec<AgentsOutcome> {
    let Some(folder) = state.openable_selected_folder() else {
        return Vec::new();
    };

    vec![AgentsOutcome::OpenFolder(folder.to_path_buf())]
}

/// Start a new session in the selected project: right away with the only
/// profile that can start one, else open the list of the profiles at the
/// pointer.
pub(super) fn new_session(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    let Some(folder) = state.openable_selected_folder().map(Path::to_path_buf)
    else {
        return Vec::new();
    };

    let profiles: Vec<Profile> =
        state.profiles().startable().into_iter().cloned().collect();
    match profiles.as_slice() {
        [] => Vec::new(),
        [profile] => open_tab(state, profile, None, &folder),
        _ => {
            state.open_menu(AgentsMenu::NewSession);
            vec![AgentsOutcome::MenuOpened]
        },
    }
}

/// Open the list of the profiles a new session can start with, while the
/// selected project can start one.
pub(super) fn open_new_session_menu(
    state: &mut AgentsState,
) -> Vec<AgentsOutcome> {
    if !state.can_start_in_selected_project() {
        return Vec::new();
    }

    state.open_menu(AgentsMenu::NewSession);
    vec![AgentsOutcome::MenuOpened]
}

/// Start a new session of `profile` in the selected project.
pub(super) fn new_session_with(
    state: &mut AgentsState,
    profile: &Profile,
) -> Vec<AgentsOutcome> {
    let Some(folder) = state.openable_selected_folder().map(Path::to_path_buf)
    else {
        return Vec::new();
    };

    open_tab(state, profile, None, &folder)
}

/// The terminal tab that starts `session` of `profile`, or a new session
/// when there is none, in `folder`. It is named after the session, or the
/// profile for a new one. A profile that can not start gives no tab, and
/// a command its part's manifest does not allow gives none either: the
/// profile's page shows the need, and a notification tells it. The New
/// session dialog starts its tab here too.
pub(crate) fn open_tab(
    state: &mut AgentsState,
    profile: &Profile,
    session: Option<&AgentSession>,
    folder: &Path,
) -> Vec<AgentsOutcome> {
    let command = match launch_command(state, profile, session) {
        Ok(command) => command,
        Err(outcomes) => return outcomes,
    };

    let title = match session {
        Some(session) => session.title().to_string(),
        None => profile.name().to_string(),
    };

    vec![AgentsOutcome::OpenTab {
        title,
        folder: folder.to_path_buf(),
        command,
    }]
}

/// The key of the session at `index` of the shown table.
fn shown_key(state: &AgentsState, index: usize) -> Option<SessionKey> {
    let shown = state.shown_sessions();

    shown
        .get(index)
        .map(|session| SessionKey::of(session.entry()))
}

/// The session of `key` among all the sessions of the selected project,
/// whatever its search lets through.
fn project_session<'a>(
    state: &'a AgentsState,
    key: &SessionKey,
) -> Option<&'a ProjectSession> {
    let project = state.selected_project()?;

    project.sessions().iter().find(|entry| key.is_of(entry))
}

/// Continue the session of `entry` in a terminal tab in the selected
/// project, while it can be continued.
fn continue_in_tab(
    state: &mut AgentsState,
    entry: &ProjectSession,
) -> Vec<AgentsOutcome> {
    let Some(folder) = continue_folder(state, entry) else {
        return Vec::new();
    };

    open_tab(state, entry.profile(), Some(entry.session()), &folder)
}

/// Continue the session of `entry` in a new pane next to the focused pane
/// of the terminal tab in front; in a new tab when Terminal mode has no
/// such pane.
fn continue_in_split(
    state: &mut AgentsState,
    entry: &ProjectSession,
) -> Vec<AgentsOutcome> {
    if !state.has_local_pane() {
        return continue_in_tab(state, entry);
    }
    let Some(folder) = continue_folder(state, entry) else {
        return Vec::new();
    };

    match launch_command(state, entry.profile(), Some(entry.session())) {
        Ok(command) => vec![AgentsOutcome::OpenSplit { folder, command }],
        Err(outcomes) => outcomes,
    }
}

/// Copy the command that continues the session of `entry`, as its tab
/// would run it, even while its program is not found or its folder is
/// gone: the user may run it elsewhere. Nothing for an agent OTTY does
/// not know. A command its part's manifest does not allow is not copied:
/// it is refused as Continue refuses it.
fn copy_resume_command(
    state: &mut AgentsState,
    entry: &ProjectSession,
) -> Vec<AgentsOutcome> {
    let Some(agent) = state.agent(entry.profile().agent()) else {
        return Vec::new();
    };

    let launched = agent.launch(entry.profile(), Some(entry.session().id()));

    match launched {
        Ok(command) => vec![AgentsOutcome::CopyCommand(command)],
        Err(refused) => {
            vec![refused_on_profile(state, entry.profile(), refused)]
        },
    }
}

/// The folder the session of `entry` continues in, the selected
/// project's, while [`AgentsState::can_continue`] lets it.
fn continue_folder(
    state: &AgentsState,
    entry: &ProjectSession,
) -> Option<PathBuf> {
    if !state.can_continue(entry) {
        return None;
    }

    state.openable_selected_folder().map(Path::to_path_buf)
}

/// The command that continues `session` of `profile`, or starts a new
/// session when there is none; a command that starts clears the refused
/// commands of its part. Else the outcomes to report in its place: none
/// when the profile can not start or its agent is not known, the
/// notification of a command its part's manifest does not allow, whose
/// need the profile's page shows.
fn launch_command(
    state: &mut AgentsState,
    profile: &Profile,
    session: Option<&AgentSession>,
) -> Result<AgentCommand, Vec<AgentsOutcome>> {
    if !state.profiles().can_start(profile) {
        return Err(Vec::new());
    }
    let Some(agent) = state.agent(profile.agent()) else {
        let agent = profile.agent().as_str();
        log::debug!("no agent {agent} to start");
        return Err(Vec::new());
    };

    let launched = agent.launch(profile, session.map(AgentSession::id));
    let part = agent.entry().part().clone();

    match launched {
        Ok(command) => {
            state.refused_mut().started(part.plugin(), part.part());
            Ok(command)
        },
        Err(refused) => Err(vec![refused_on_profile(state, profile, refused)]),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced::{Point, Size};
    use otty_agents::{AgentCommand, ProfileStatus};
    use otty_ui_kit::components::context_menu::MenuPlace;

    use super::*;
    use crate::event::AgentsIntent;
    use crate::reducer::reduce;
    use crate::testing::{
        TITLE_COLUMN, claude, claude_work, codex, codex_work, connected,
        open_menu, open_tab, read, select_project, session,
        two_agents_with_sessions, with_profiles,
    };
    use crate::types::LoadedSessions;

    /// Agents mode with the sessions of [`two_agents_with_sessions`] and
    /// `/work/otty` selected: its table shows x1, then c1.
    fn otty_selected() -> AgentsState {
        let mut state = two_agents_with_sessions();
        select_project(&mut state, "/work/otty");

        state
    }

    fn shown_ids(state: &AgentsState) -> Vec<String> {
        state
            .shown_sessions()
            .iter()
            .map(|session| session.id().as_str().to_string())
            .collect()
    }

    fn place() -> MenuPlace {
        MenuPlace::new(Point::new(300.0, 200.0), Size::new(1200.0, 800.0))
    }

    fn resume_c1() -> AgentCommand {
        AgentCommand::new("claude")
            .with_arg("--resume")
            .with_arg("c1")
    }

    fn c1_tab() -> AgentsOutcome {
        AgentsOutcome::OpenTab {
            title: String::from("Title of c1"),
            folder: PathBuf::from("/work/otty"),
            command: resume_c1(),
        }
    }

    /// Open the menu of the row at `index` and press `action` in it.
    fn act_on_row(
        state: &mut AgentsState,
        index: usize,
        action: SessionAction,
    ) -> Vec<AgentsOutcome> {
        let _ = reduce(state, AgentsIntent::OpenSessionMenu(index));

        reduce(state, AgentsIntent::SessionMenu(action))
    }

    fn search(state: &mut AgentsState, action: TagSearchAction) {
        let _ = reduce(state, AgentsIntent::SessionSearch(action));
    }

    /// Add the tag `text` to the search of the selected project, as Enter
    /// does with no suggestion.
    fn add_tag(state: &mut AgentsState, text: &str) {
        search(state, TagSearchAction::InputChanged(text.to_string()));
        search(state, TagSearchAction::Close);
        search(state, TagSearchAction::Apply);
    }

    /// Select the project of `folder` and double-press the row of its
    /// session `id`; a session the table does not show is a row past the
    /// end.
    fn continue_session(
        state: &mut AgentsState,
        folder: &str,
        id: &str,
    ) -> Vec<AgentsOutcome> {
        select_project(state, folder);
        let index = state
            .shown_sessions()
            .iter()
            .position(|session| session.id().as_str() == id);

        reduce(
            state,
            AgentsIntent::OpenSession(index.unwrap_or(usize::MAX)),
        )
    }

    #[test]
    fn the_table_shows_the_newest_session_first_and_a_title_press_sorts_it() {
        let mut state = otty_selected();
        let newest_first = shown_ids(&state);

        let _ = reduce(&mut state, AgentsIntent::SortSessions(TITLE_COLUMN));

        assert_eq!(newest_first, ["x1", "c1"]);
        assert_eq!(shown_ids(&state), ["c1", "x1"]);
    }

    #[test]
    fn a_tag_filters_the_table_of_its_project_and_each_project_keeps_its_own() {
        let mut state = otty_selected();

        add_tag(&mut state, "Agent:Codex");
        let otty = shown_ids(&state);
        select_project(&mut state, "/work/site");
        let site = shown_ids(&state);
        select_project(&mut state, "/work/otty");

        assert_eq!(otty, ["x1"]);
        assert_eq!(site, ["c2"], "the other project has no tag");
        assert_eq!(shown_ids(&state), ["x1"], "the tag stays with its project");
    }

    #[test]
    fn enter_continues_the_selected_session_of_the_table() {
        let mut state = otty_selected();
        let nothing_selected =
            reduce(&mut state, AgentsIntent::ContinueSelected);

        let _ = reduce(&mut state, AgentsIntent::SelectSession(1));
        let continued = reduce(&mut state, AgentsIntent::ContinueSelected);

        assert!(nothing_selected.is_empty());
        assert_eq!(continued, vec![c1_tab()]);
    }

    #[test]
    fn enter_does_nothing_outside_the_mode_or_for_a_session_the_search_hides() {
        let mut state = otty_selected();
        let _ = reduce(&mut state, AgentsIntent::SelectSession(1));

        add_tag(&mut state, "Agent:Codex");
        let hidden = reduce(&mut state, AgentsIntent::ContinueSelected);
        search(&mut state, TagSearchAction::ClearTags);
        let _ = reduce(&mut state, AgentsIntent::Leave);
        let outside = reduce(&mut state, AgentsIntent::ContinueSelected);

        assert!(hidden.is_empty());
        assert!(outside.is_empty());
    }

    /// Spec 2026-11-19, Decision 6: the Profile cell of a row is a link
    /// to its profile.
    #[test]
    fn the_profile_link_of_a_row_opens_its_profile() {
        let mut state = otty_selected();

        let opened = reduce(&mut state, AgentsIntent::OpenSessionProfile(1));
        let profile = state
            .selected_profile()
            .map(|shown| shown.profile().clone());
        let past_the_end =
            reduce(&mut state, AgentsIntent::OpenSessionProfile(5));

        assert!(opened.is_empty());
        assert_eq!(profile, Some(crate::testing::claude()));
        assert!(past_the_end.is_empty());
        assert!(state.selected_profile().is_some(), "nothing changes");
    }

    #[test]
    fn a_double_press_selects_the_session_and_continues_it() {
        let mut state = otty_selected();

        let continued = reduce(&mut state, AgentsIntent::OpenSession(1));
        let past_the_end = reduce(&mut state, AgentsIntent::OpenSession(5));

        assert_eq!(continued, vec![c1_tab()]);
        assert_eq!(
            state.table().selected(),
            Some(&SessionKey::of(
                &state.profiles().projects()[1].sessions()[1]
            ))
        );
        assert!(past_the_end.is_empty());
    }

    #[test]
    fn a_right_press_selects_the_session_and_opens_its_menu_at_the_pointer() {
        let mut state = otty_selected();
        state.set_pointer(place());

        let opened = reduce(&mut state, AgentsIntent::OpenSessionMenu(0));
        let nothing = reduce(&mut state, AgentsIntent::OpenSessionMenu(9));

        assert_eq!(opened, vec![AgentsOutcome::MenuOpened]);
        assert!(nothing.is_empty());
        let open = state.menu().expect("the menu is open");
        let x1 = SessionKey::of(&state.profiles().projects()[1].sessions()[0]);
        assert_eq!(open.menu(), &AgentsMenu::Session(x1.clone()));
        assert_eq!(open.place(), place());
        assert_eq!(state.table().selected(), Some(&x1));
    }

    #[test]
    fn the_row_menu_continues_and_copies_then_closes() {
        let mut state = otty_selected();

        let continued = act_on_row(&mut state, 1, SessionAction::Continue);
        let command =
            act_on_row(&mut state, 1, SessionAction::CopyResumeCommand);
        let id = act_on_row(&mut state, 1, SessionAction::CopySessionId);

        assert_eq!(continued, vec![c1_tab()]);
        assert_eq!(command, vec![AgentsOutcome::CopyCommand(resume_c1())]);
        assert_eq!(id, vec![AgentsOutcome::CopyText(String::from("c1"))]);
        assert!(state.menu().is_none());
    }

    #[test]
    fn an_item_with_no_session_menu_open_does_nothing() {
        let mut state = otty_selected();
        let _ = reduce(&mut state, AgentsIntent::OpenFilterMenu);

        let outcomes = reduce(
            &mut state,
            AgentsIntent::SessionMenu(SessionAction::Continue),
        );

        assert!(outcomes.is_empty());
        assert!(state.menu().is_some(), "the funnel menu stays");
    }

    #[test]
    fn continue_in_a_split_splits_a_local_pane_and_else_opens_a_tab() {
        let mut state = otty_selected();

        let without_pane =
            act_on_row(&mut state, 1, SessionAction::ContinueInSplit);
        state.set_has_local_pane(true);
        let with_pane =
            act_on_row(&mut state, 1, SessionAction::ContinueInSplit);

        assert_eq!(without_pane, vec![c1_tab()]);
        assert_eq!(
            with_pane,
            vec![AgentsOutcome::OpenSplit {
                folder: PathBuf::from("/work/otty"),
                command: resume_c1(),
            }]
        );
    }

    #[test]
    fn a_profile_whose_program_is_not_found_continues_nowhere_but_copies() {
        let mut state = with_profiles(&[
            (claude(), ProfileStatus::ProgramNotFound),
            (codex(), connected()),
        ]);
        read(&mut state, &claude(), vec![session("c1", "/work/otty", 1)]);
        select_project(&mut state, "/work/otty");
        state.set_has_local_pane(true);

        let continued = act_on_row(&mut state, 0, SessionAction::Continue);
        let split = act_on_row(&mut state, 0, SessionAction::ContinueInSplit);
        let copied =
            act_on_row(&mut state, 0, SessionAction::CopyResumeCommand);
        let chosen = reduce(&mut state, AgentsIntent::NewSessionWith(claude()));
        let started = reduce(&mut state, AgentsIntent::NewSession);

        assert!(continued.is_empty());
        assert!(split.is_empty());
        assert_eq!(copied, vec![AgentsOutcome::CopyCommand(resume_c1())]);
        assert!(chosen.is_empty());
        assert_eq!(
            started,
            vec![open_tab("Codex", "/work/otty", AgentCommand::new("codex"))],
            "Codex is the only profile that can start"
        );
    }

    #[test]
    fn a_missing_folder_opens_nothing_but_its_session_can_still_be_copied() {
        let mut state = with_profiles(&[(claude(), connected())]);
        let _ = reduce(
            &mut state,
            AgentsIntent::SessionsLoaded(LoadedSessions {
                profile: claude(),
                sessions: crate::types::SessionsRead::Read(vec![session(
                    "c1",
                    "/work/gone",
                    1,
                )]),
                missing_folders: vec![PathBuf::from("/work/gone")],
            }),
        );
        select_project(&mut state, "/work/gone");
        state.set_has_local_pane(true);

        let mut opened = reduce(&mut state, AgentsIntent::OpenSession(0));
        opened.extend(reduce(&mut state, AgentsIntent::ContinueSelected));
        opened.extend(reduce(&mut state, AgentsIntent::OpenProjectFolder));
        opened.extend(reduce(&mut state, AgentsIntent::NewSession));
        opened
            .extend(reduce(&mut state, AgentsIntent::NewSessionWith(claude())));
        for action in [SessionAction::Continue, SessionAction::ContinueInSplit]
        {
            opened.extend(act_on_row(&mut state, 0, action));
        }
        let copied = act_on_row(&mut state, 0, SessionAction::CopySessionId);

        assert!(state.profiles().is_missing(Path::new("/work/gone")));
        assert!(opened.is_empty(), "got {opened:?}");
        assert_eq!(copied, vec![AgentsOutcome::CopyText(String::from("c1"))]);
    }

    #[test]
    fn the_title_row_button_opens_the_project_folder_in_a_shell_tab() {
        let mut state = otty_selected();

        let opened = reduce(&mut state, AgentsIntent::OpenProjectFolder);

        assert_eq!(
            opened,
            vec![AgentsOutcome::OpenFolder(PathBuf::from("/work/otty"))]
        );
    }

    #[test]
    fn continue_starts_the_session_of_a_default_profile_with_no_variable() {
        let mut state = two_agents_with_sessions();

        let claude_tab = continue_session(&mut state, "/work/otty", "c1");
        let codex_tab = continue_session(&mut state, "/work/otty", "x1");

        assert_eq!(
            claude_tab,
            vec![open_tab(
                "Title of c1",
                "/work/otty",
                AgentCommand::new("claude")
                    .with_arg("--resume")
                    .with_arg("c1"),
            )]
        );
        assert_eq!(
            codex_tab,
            vec![open_tab(
                "Title of x1",
                "/work/otty",
                AgentCommand::new("codex").with_arg("resume").with_arg("x1"),
            )]
        );
    }

    #[test]
    fn continue_starts_the_session_of_an_added_profile_with_its_folder() {
        let mut state = with_profiles(&[
            (claude_work(), connected()),
            (codex_work(), connected()),
        ]);
        read(
            &mut state,
            &claude_work(),
            vec![session("c1", "/work/otty", 1)],
        );
        read(
            &mut state,
            &codex_work(),
            vec![session("x1", "/work/otty", 2)],
        );

        let claude_tab = continue_session(&mut state, "/work/otty", "c1");
        let codex_tab = continue_session(&mut state, "/work/otty", "x1");

        assert_eq!(
            claude_tab,
            vec![open_tab(
                "Title of c1",
                "/work/otty",
                AgentCommand::new("claude")
                    .with_arg("--resume")
                    .with_arg("c1")
                    .with_env("CLAUDE_CONFIG_DIR", "/home/user/.claude-work"),
            )]
        );
        assert_eq!(
            codex_tab,
            vec![open_tab(
                "Title of x1",
                "/work/otty",
                AgentCommand::new("codex")
                    .with_arg("resume")
                    .with_arg("x1")
                    .with_env("CODEX_HOME", "/home/user/.codex-work"),
            )]
        );
    }

    #[test]
    fn a_new_session_with_one_profile_starts_right_away() {
        let mut state = with_profiles(&[(claude_work(), connected())]);
        read(
            &mut state,
            &claude_work(),
            vec![session("c1", "/work/otty", 1)],
        );
        select_project(&mut state, "/work/otty");

        let outcomes = reduce(&mut state, AgentsIntent::NewSession);

        assert_eq!(
            outcomes,
            vec![open_tab(
                "Claude Code (Work)",
                "/work/otty",
                AgentCommand::new("claude")
                    .with_env("CLAUDE_CONFIG_DIR", "/home/user/.claude-work"),
            )]
        );
        assert_eq!(open_menu(&state), None);
    }

    /// Coordinator, from issue 14: with more than one profile the plus
    /// opens the same list of the profiles as the chevron, at the pointer.
    #[test]
    fn a_new_session_with_two_profiles_opens_the_profiles_at_the_pointer() {
        let mut state = two_agents_with_sessions();
        select_project(&mut state, "/work/site");
        state.set_pointer(place());

        let asked = reduce(&mut state, AgentsIntent::NewSession);
        assert_eq!(asked, vec![AgentsOutcome::MenuOpened]);
        assert_eq!(open_menu(&state), Some(AgentsMenu::NewSession));
        assert_eq!(state.menu().map(|open| open.place()), Some(place()));

        let started = reduce(&mut state, AgentsIntent::NewSessionWith(codex()));

        assert_eq!(
            started,
            vec![open_tab("Codex", "/work/site", AgentCommand::new("codex"))]
        );
        assert_eq!(open_menu(&state), None);
    }

    #[test]
    fn a_new_session_needs_a_selected_project() {
        let mut state = two_agents_with_sessions();

        let outcomes = reduce(&mut state, AgentsIntent::NewSession);
        let chosen = reduce(&mut state, AgentsIntent::NewSessionWith(codex()));

        assert!(outcomes.is_empty());
        assert!(chosen.is_empty());
        assert_eq!(open_menu(&state), None);
    }

    #[test]
    fn an_unknown_session_or_project_starts_nothing() {
        let mut state = two_agents_with_sessions();

        assert!(continue_session(&mut state, "/work/otty", "nope").is_empty());
        assert!(continue_session(&mut state, "/work/none", "c1").is_empty());
        assert!(state.table().selected().is_none());
    }

    #[test]
    fn a_profile_of_an_unknown_agent_starts_nothing() {
        let stranger = Profile::added(
            otty_agents::AgentId::new("stranger"),
            "Stranger",
            PathBuf::from("/home/user/.stranger"),
        );
        let mut state = with_profiles(&[(stranger.clone(), connected())]);
        read(&mut state, &stranger, vec![session("s1", "/work/otty", 1)]);

        assert!(continue_session(&mut state, "/work/otty", "s1").is_empty());
    }

    /// Agents mode whose Claude Code part asks to continue a session with
    /// arguments its manifest does not allow
    /// ([`claude_code_stand_in_refusing_resume`]), with the session c1 of
    /// Claude Code in `/work/otty` selected.
    ///
    /// [`claude_code_stand_in_refusing_resume`]:
    ///     otty_agents::fixtures::claude_code_stand_in_refusing_resume
    fn with_refused_resume() -> AgentsState {
        let agents: crate::types::AgentList = std::sync::Arc::from(vec![
            otty_agents::fixtures::claude_code_stand_in_refusing_resume(),
            otty_agents::fixtures::codex_stand_in(),
        ]);
        let mut state = AgentsState::new(
            agents,
            crate::testing::registry(),
            crate::testing::env(),
        );
        let _ = reduce(&mut state, AgentsIntent::Enter);
        let _ = reduce(
            &mut state,
            crate::testing::profiles_loaded(&[
                (claude(), connected()),
                (codex(), connected()),
            ]),
        );
        read(
            &mut state,
            &claude(),
            vec![session("c1", "/work/otty", 100)],
        );
        select_project(&mut state, "/work/otty");

        state
    }

    /// The notification of a command of the Anthropic plugin that was
    /// refused, which opens the page of the default Claude Code profile.
    fn refused_on_claude() -> AgentsOutcome {
        AgentsOutcome::FailedWithPlace {
            text: otty_app_i18n::filled(
                otty_app_i18n::Key::TplAgentsCommandRefusedNotice,
                &[("plugin", "Anthropic")],
            ),
            place: otty_app_domain::place::AppPlace::AgentsProfile {
                agent: String::from("claude-code"),
                folder: PathBuf::from("/home/user/.claude"),
            },
        }
    }

    /// The titles of the needs of the profiles.
    fn need_titles(state: &AgentsState) -> Vec<String> {
        crate::model::profile_needs(state)
            .into_iter()
            .map(|need| format!("{}: {}", need.place, need.title))
            .collect()
    }

    /// Issue 01 of spec 2026-11-25-agents-review: Continue of a session
    /// whose part asks for a command its manifest does not allow opens no
    /// tab: the profile's page shows the need, and a notification that
    /// opens that page tells the user.
    #[test]
    fn a_refused_continue_runs_nothing_and_shows_the_need_on_the_profile() {
        let mut state = with_refused_resume();

        let outcomes = continue_session(&mut state, "/work/otty", "c1");

        let title = otty_app_i18n::after_comma(otty_app_i18n::t(
            otty_app_i18n::Key::AgentsNeedCommandRefusedTitle,
        ));
        assert_eq!(outcomes, vec![refused_on_claude()]);
        assert_eq!(need_titles(&state), [format!("Claude Code: {title}")]);
    }

    /// Issue 01: Copy resume command copies nothing the manifest does not
    /// allow; it is refused as Continue is.
    #[test]
    fn a_refused_resume_command_is_not_copied() {
        let mut state = with_refused_resume();

        let outcomes =
            act_on_row(&mut state, 0, SessionAction::CopyResumeCommand);

        assert_eq!(outcomes, vec![refused_on_claude()]);
        assert_eq!(need_titles(&state).len(), 1);
    }

    /// Issue 01: the need stays until the next command of that part
    /// starts: a new session of the same profile, which the manifest
    /// allows, opens its tab and the need goes.
    #[test]
    fn the_next_allowed_command_of_the_part_clears_the_need() {
        let mut state = with_refused_resume();
        let _ = continue_session(&mut state, "/work/otty", "c1");

        let started =
            reduce(&mut state, AgentsIntent::NewSessionWith(claude()));

        assert_eq!(
            started,
            vec![open_tab(
                "Claude Code",
                "/work/otty",
                AgentCommand::new("claude")
            )]
        );
        assert!(need_titles(&state).is_empty());
    }

    /// Issue 01: a plugin reload or update gives new readers; the need of
    /// the old part goes with them.
    #[test]
    fn a_plugin_reload_clears_the_need() {
        let mut state = with_refused_resume();
        let _ = continue_session(&mut state, "/work/otty", "c1");

        let _ = reduce(
            &mut state,
            AgentsIntent::ReadersChanged(crate::types::AgentReaders {
                agents: crate::testing::agents(),
                registry: crate::testing::registry(),
                env: crate::testing::env(),
            }),
        );

        assert!(need_titles(&state).is_empty());
    }
}
