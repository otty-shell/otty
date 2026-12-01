//! What the project screen does with the sessions of the selected project:
//! the search and the sort of its table, the selected session, Continue
//! with a double press, Enter or the row menu, the other items of the row
//! menu (Show statistics opens the statistics dialog), New session, and the
//! folder opened in a terminal tab (spec Decisions 3, 6 and 14).

use std::path::{Path, PathBuf};

use otty_agents::{AgentSession, Profile, ProjectSession};
use otty_ui_kit::components::tag_search::TagSearchAction;

use crate::event::{AgentsOutcome, SessionAction};
use crate::menus::AgentsMenu;
use crate::sessions::launch::{LaunchAsk, LaunchThen};
use crate::sessions::sessions_table::SessionKey;
use crate::sessions::stats_dialog;
use crate::state::AgentsState;

/// Do what the user did in the search over the table of the selected
/// project.
pub(crate) fn search(state: &mut AgentsState, action: TagSearchAction) {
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
pub(crate) fn select(state: &mut AgentsState, index: usize) -> bool {
    let Some(key) = shown_key(state, index) else {
        return false;
    };

    state.table_mut().select(key);
    true
}

/// Open the page of the profile of the session at `index` of the shown
/// table; nothing when there is no such row.
pub(crate) fn open_profile(state: &mut AgentsState, index: usize) {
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
pub(crate) fn open(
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
pub(crate) fn continue_selected(state: &mut AgentsState) -> Vec<AgentsOutcome> {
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
pub(crate) fn open_menu(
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
pub(crate) fn act(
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
pub(crate) fn open_project_folder(state: &AgentsState) -> Vec<AgentsOutcome> {
    let Some(folder) = state.openable_selected_folder() else {
        return Vec::new();
    };

    vec![AgentsOutcome::OpenFolder(folder.to_path_buf())]
}

/// Start a new session in the selected project: right away with the only
/// profile that can start one, else open the list of the profiles at the
/// pointer.
pub(crate) fn new_session(state: &mut AgentsState) -> Vec<AgentsOutcome> {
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
pub(crate) fn open_new_session_menu(
    state: &mut AgentsState,
) -> Vec<AgentsOutcome> {
    if !state.can_start_in_selected_project() {
        return Vec::new();
    }

    state.open_menu(AgentsMenu::NewSession);
    vec![AgentsOutcome::MenuOpened]
}

/// Start a new session of `profile` in the selected project.
pub(crate) fn new_session_with(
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
/// when there is none, in `folder`, once the agent gave its command. It is
/// named after the session, or the profile for a new one. The profile is
/// found by its id and starts as it is shown now, in its folder now. A
/// profile that can not start gives no tab. The New session dialog starts
/// its tab here too.
pub(crate) fn open_tab(
    state: &mut AgentsState,
    profile: &Profile,
    session: Option<&AgentSession>,
    folder: &Path,
) -> Vec<AgentsOutcome> {
    let Some(shown) = state.profiles().get(profile) else {
        return Vec::new();
    };
    let profile = &shown.profile().clone();

    let title = match session {
        Some(session) => session.title().to_string(),
        None => profile.name().to_string(),
    };
    let then = LaunchThen::Tab {
        title,
        folder: folder.to_path_buf(),
    };

    ask_launch(state, profile, session, then)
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

    let then = LaunchThen::Split {
        title: entry.session().title().to_string(),
        folder,
    };

    ask_launch(state, entry.profile(), Some(entry.session()), then)
}

/// Copy the command that continues the session of `entry`, as its tab
/// would run it, even while its program is not found or its folder is
/// gone: the user may run it elsewhere. Nothing for an agent OTTY does
/// not know.
fn copy_resume_command(
    state: &mut AgentsState,
    entry: &ProjectSession,
) -> Vec<AgentsOutcome> {
    if state.agent(entry.profile().agent()).is_none() {
        return Vec::new();
    }

    vec![AgentsOutcome::Launch(LaunchAsk {
        profile: entry.profile().clone(),
        session: Some(entry.session().id().clone()),
        then: LaunchThen::Copy,
    })]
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

/// Asks the agent of `profile` for the command that continues `session`,
/// or starts a new session when there is none, for `then`; the answer
/// does the rest ([`crate::sessions::launch::launched`]). Nothing when the profile
/// can not start or its agent is not known.
fn ask_launch(
    state: &AgentsState,
    profile: &Profile,
    session: Option<&AgentSession>,
    then: LaunchThen,
) -> Vec<AgentsOutcome> {
    if !state.profiles().can_start(profile) {
        return Vec::new();
    }
    if state.agent(profile.agent()).is_none() {
        let agent = profile.agent().as_str();
        log::debug!("no agent {agent} to start");
        return Vec::new();
    }

    vec![AgentsOutcome::Launch(LaunchAsk {
        profile: profile.clone(),
        session: session.map(|session| session.id().clone()),
        then,
    })]
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced::{Point, Size};
    use otty_agents::{AgentCommand, ProfileId, ProfileStatus};
    use otty_ui_kit::components::context_menu::MenuPlace;

    use super::*;
    use crate::event::AgentsIntent;
    use crate::sessions::session_column::SessionColumn;
    use crate::testing::{
        claude, claude_id, claude_work, codex, codex_work, connected,
        open_menu, open_tab, read, reduce_launched as reduce, select_project,
        session, two_agents_with_sessions, with_profiles,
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

        let _ = reduce(
            &mut state,
            AgentsIntent::SortSessions(SessionColumn::Title.index()),
        );

        assert_eq!(newest_first, ["x1", "c1"]);
        assert_eq!(shown_ids(&state), ["c1", "x1"]);
    }

    #[test]
    fn a_tag_filters_the_table_of_its_project_and_each_project_keeps_its_own() {
        let mut state = otty_selected();

        add_tag(&mut state, "Profile:Codex");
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

        add_tag(&mut state, "Profile:Codex");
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
                title: String::from("Title of c1"),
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

    /// A profile is found by its id, so a copy from before a move of its
    /// folder starts the session as the profile is now: in its new folder.
    #[test]
    fn a_new_session_starts_with_the_profile_as_it_is_now() {
        let mut state = with_profiles(&[(claude_work(), connected())]);
        read(
            &mut state,
            &claude_work(),
            vec![session("c1", "/work/otty", 1)],
        );
        select_project(&mut state, "/work/otty");
        let before_move = Profile::added(
            claude_work().id().clone(),
            claude_id(),
            "Claude Code (Old)",
            PathBuf::from("/home/user/.claude-old"),
        );

        let outcomes =
            reduce(&mut state, AgentsIntent::NewSessionWith(before_move));

        assert_eq!(
            outcomes,
            vec![open_tab(
                "Claude Code (Work)",
                "/work/otty",
                AgentCommand::new("claude")
                    .with_env("CLAUDE_CONFIG_DIR", "/home/user/.claude-work"),
            )]
        );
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
            ProfileId::new("stranger"),
            otty_agents::AgentId::new("stranger"),
            "Stranger",
            PathBuf::from("/home/user/.stranger"),
        );
        let mut state = with_profiles(&[(stranger.clone(), connected())]);
        read(&mut state, &stranger, vec![session("s1", "/work/otty", 1)]);

        assert!(continue_session(&mut state, "/work/otty", "s1").is_empty());
    }
}
