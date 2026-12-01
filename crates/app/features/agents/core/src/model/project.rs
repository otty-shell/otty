use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use otty_agents::{Profile, Project};
use otty_app_domain::folder_path::{
    distinct_folder_names, folder_name, tilde_path,
};
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::icons;
use otty_ui_kit::components::data_table::{ColumnSort, TableCell, TableColumn};
use otty_ui_kit::components::tag_search::{Suggestion, TagKey, TagSearch};

use super::FactViewModel;
use super::entry_icon::{EntryIcon, agent_icon};
use super::time_text::date_time_or_unknown;
use crate::menus::AgentsMenu;
use crate::sessions::session_column::SessionColumn;
use crate::sessions::sessions_table::{self, TableSession};
use crate::sessions::stats_dialog::can_show_project_stats;
use crate::state::AgentsState;

/// The project screen: the title row with the folder name and New
/// session, Project info, the search over the sessions table, and the
/// table (spec Decision 6, spec 2026-11-19 Decision 6). The path of the
/// folder is in Project info only (issue 38).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectViewModel<'a> {
    /// The last part of the folder path.
    pub(crate) name: String,
    /// Whether the folder no longer exists: nothing can open in it.
    pub(crate) is_missing: bool,
    /// Whether New session can start: the folder exists and a profile can
    /// start a session.
    pub(crate) can_start: bool,
    /// Whether the list of the profiles of New session is open.
    pub(crate) is_new_session_menu_open: bool,
    /// Whether Project statistics can open: a profile with a session in
    /// the project reads statistics, even while the folder is gone.
    pub(crate) can_show_stats: bool,
    /// Project info: the path, the profiles, the sessions and the last
    /// activity.
    pub(crate) info: ProjectInfoViewModel,
    /// The search of this project: the field's text and the tags.
    pub(crate) search: &'a TagSearch,
    /// The keys of the search in the interface language; the tags read
    /// their shown names here.
    pub(crate) keys: Vec<TagKey>,
    /// What the open suggestion list shows; empty while it is closed.
    pub(crate) suggestions: Vec<Suggestion>,
    /// The columns of the table.
    pub(crate) columns: Vec<TableColumn>,
    /// The sessions the search lets through, in the order of `sort`.
    pub(crate) rows: Vec<Vec<TableCell>>,
    /// Position of the selected session among `rows`.
    pub(crate) selected: Option<usize>,
    /// The column the table is sorted by and the way.
    pub(crate) sort: ColumnSort,
    /// Shown instead of rows when the search lets no session through.
    pub(crate) empty_message: Option<String>,
}

impl<'a> ProjectViewModel<'a> {
    /// The screen of the selected `project`, with the ages of its sessions
    /// counted up to `now`.
    pub(crate) fn from_project(
        state: &'a AgentsState,
        project: &'a Project,
        now: SystemTime,
    ) -> Self {
        let folder = project.folder();
        let is_missing = state.profiles().is_missing(folder);
        let table = state.table();
        let search = table.search(folder);

        let shown = state.shown_sessions();
        let selected = table.selected().and_then(|key| {
            shown.iter().position(|session| key.is_of(session.entry()))
        });
        let rows = shown
            .iter()
            .map(|session| {
                let icon = agent_icon(state, session.entry().profile().agent());
                cells(session, &icon, now)
            })
            .collect();
        let empty_message = shown
            .is_empty()
            .then(|| i18n::t(Key::AgentsSessionsNothingMatches).to_string());
        // The schema lists every session, so it is built only while the
        // suggestions are open.
        let schema = search.is_open().then(|| state.session_schema());
        let suggestions = schema
            .flatten()
            .map(|schema| search.suggestions(&schema))
            .unwrap_or_default();
        let is_new_session_menu_open = state
            .menu()
            .is_some_and(|open| *open.menu() == AgentsMenu::NewSession);

        Self {
            name: project_name(state, folder),
            is_missing,
            can_start: state.can_start_in_selected_project(),
            is_new_session_menu_open,
            can_show_stats: can_show_project_stats(state),
            info: ProjectInfoViewModel::of(state, project),
            search,
            keys: sessions_table::keys(),
            suggestions,
            columns: session_columns(),
            rows,
            selected,
            sort: table.sort(),
            empty_message,
        }
    }
}

/// Project info: the folder path, a chip for each profile with a session
/// in the project, how many sessions there are and when the last one
/// changed. No account: nothing links a profile to an account
/// (spec 2026-11-23-accounts-apart-from-profiles, Decision 1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProjectInfoViewModel {
    /// The whole folder path, the home folder written as `~`.
    pub(crate) path: String,
    /// The profiles with a session in the project, in their order.
    pub(crate) profiles: Vec<ProjectProfileViewModel>,
    /// Sessions and Last activity.
    pub(crate) facts: Vec<FactViewModel>,
}

impl ProjectInfoViewModel {
    /// The info of `project`. The session list tells when each session
    /// last changed, not when it started, so there is no first activity
    /// here; the statistics popup reads the true one.
    fn of(state: &AgentsState, project: &Project) -> Self {
        let home = state.env().home();
        let time_zone = state.time_zone();
        let sessions = project.sessions();
        let profiles = state
            .profiles()
            .shown()
            .iter()
            .filter(|shown| {
                sessions.iter().any(|entry| {
                    entry.profile().is_same_profile(shown.profile())
                })
            })
            .map(|shown| ProjectProfileViewModel {
                profile: shown.profile().clone(),
                icon: agent_icon(state, shown.profile().agent()),
                name: shown.profile().name().to_string(),
            })
            .collect();

        let last = sessions
            .iter()
            .map(|entry| entry.session().changed_at())
            .max();

        Self {
            path: tilde_path(project.folder(), home),
            profiles,
            facts: vec![
                FactViewModel::new(
                    i18n::t(Key::AgentsSessions),
                    sessions.len().to_string(),
                ),
                FactViewModel::new(
                    i18n::t(Key::AgentsStatsLastActivity),
                    date_time_or_unknown(last, time_zone),
                ),
            ],
        }
    }
}

/// One chip of the profiles of a project; a press opens the profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectProfileViewModel {
    /// The profile, sent when the chip is pressed.
    pub(crate) profile: Profile,
    /// The icon of its agent.
    pub(crate) icon: EntryIcon,
    /// The profile name.
    pub(crate) name: String,
}

/// The name of every project of `state`, keyed by its folder: the last
/// part of the folder path, with as many parent folders as it takes to
/// tell projects of the same folder name apart, such as "a/otty" and
/// "b/otty". The names are counted over every project, not only the ones
/// the search shows, so a name does not change while the user filters.
pub(crate) fn project_names(state: &AgentsState) -> HashMap<&Path, String> {
    let folders: Vec<&Path> = state
        .profiles()
        .projects()
        .iter()
        .map(Project::folder)
        .collect();
    let names = distinct_folder_names(&folders, Some(state.env().home()));

    folders.into_iter().zip(names).collect()
}

/// The name of the project in `folder`, as [`project_names`] names it; a
/// folder that is no project of `state` is named by its last part.
pub(crate) fn project_name(state: &AgentsState, folder: &Path) -> String {
    match project_names(state).remove(folder) {
        Some(name) => name,
        None => folder_name(folder, Some(state.env().home())),
    }
}

/// The columns of the sessions table with their width shares and least
/// widths, as the canvas draws them; every column sorts.
pub(crate) fn session_columns() -> Vec<TableColumn> {
    SessionColumn::ALL
        .into_iter()
        .map(|column| {
            TableColumn::new(i18n::t(column.title()), column.share())
                .min_width(column.min_width())
                .sortable(true)
        })
        .collect()
}

/// The cells of a session in the order of the columns: its title, its
/// profile with the agent's `icon` as a link to the profile, its agent
/// and how long ago it changed. The table draws only SVG icons, so an
/// agent with none shows the icon of Agents mode.
fn cells(
    session: &TableSession<'_>,
    icon: &EntryIcon,
    now: SystemTime,
) -> Vec<TableCell> {
    let icon = icon.svg_or(icons::MODE_AGENTS);

    SessionColumn::ALL
        .into_iter()
        .map(|column| match column {
            SessionColumn::Profile => {
                TableCell::icon_link(icon.clone(), session.profile_name())
            },
            SessionColumn::Agent => TableCell::muted(session.agent_name()),
            SessionColumn::Updated => TableCell::muted(i18n::time_ago_since(
                now,
                session.changed_at(),
            )),
            _ => TableCell::plain(session.title()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::ProfileStatus;
    use otty_app_theme::icons;
    use otty_ui_kit::components::tag_search::TagSearchAction;

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::model::MainAreaViewModel;
    use crate::model::time_text::date_time_text;
    use crate::sessions::stats_dialog::StatsDialogViewModel;
    use crate::testing::{
        at, chatgpt_login, claude, claude_work, codex, connected, now,
        organization, read, reduce, session, with_accounts, with_profiles,
    };
    use crate::types::LoadedSessions;

    /// Claude Code and Codex, with c1 two minutes ago and x1 half a minute
    /// ago in `/work/otty`, which is selected.
    fn otty() -> AgentsState {
        let mut state =
            with_profiles(&[(claude(), connected()), (codex(), connected())]);
        read(
            &mut state,
            &claude(),
            vec![session("c1", "/work/otty", 1_000_000 - 120)],
        );
        read(
            &mut state,
            &codex(),
            vec![session("x1", "/work/otty", 1_000_000 - 30)],
        );
        let _ = reduce(
            &mut state,
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
        );

        state
    }

    fn project(state: &AgentsState) -> ProjectViewModel<'_> {
        match MainAreaViewModel::from_state(state, now()) {
            MainAreaViewModel::Project(project) => *project,
            other => panic!("expected a project, got {other:?}"),
        }
    }

    #[test]
    fn the_table_lists_each_session_with_its_agent_profile_and_age() {
        let state = otty();

        let project = project(&state);

        assert_eq!(project.name, "otty");
        assert!(!project.is_missing);
        assert!(project.can_start);
        assert_eq!(project.columns, session_columns());
        assert_eq!(project.sort, crate::sessions::session_sort::newest_first());
        let profile = |icon: &str, name: &str| {
            TableCell::icon_link(
                crate::testing::agent_icon(icon).svg_or(icons::MODE_AGENTS),
                name,
            )
        };
        assert_eq!(
            project.rows,
            vec![
                vec![
                    TableCell::plain("Title of x1"),
                    profile("codex", "Codex"),
                    TableCell::muted("Codex"),
                    TableCell::muted(i18n::t(Key::JustNow)),
                ],
                vec![
                    TableCell::plain("Title of c1"),
                    profile("claude-code", "Claude Code"),
                    TableCell::muted("Claude Code"),
                    TableCell::muted(i18n::with_count(Key::TplMinutesAgo, 2)),
                ],
            ]
        );
        assert_eq!(project.selected, None);
        assert_eq!(project.empty_message, None);
    }

    /// Owner, issue 34: no Branch column; a session's branch is not shown.
    /// Spec 2026-11-19, Decision 6: the Profile column, with the agent
    /// icon and a link, comes before Agent.
    #[test]
    fn the_columns_are_title_profile_agent_and_updated() {
        let titles: Vec<String> = session_columns()
            .iter()
            .map(|column| column.title().to_string())
            .collect();

        assert_eq!(
            titles,
            [
                i18n::t(Key::AgentsColumnTitle),
                i18n::t(Key::AgentsProfile),
                i18n::t(Key::AgentsAgent),
                i18n::t(Key::AgentsColumnUpdated),
            ]
        );
    }

    /// Spec 2026-11-19, Decision 6: Project info has the path, the
    /// profiles with a session in the project, the sessions and the last
    /// activity. Spec 2026-11-23, Decision 1: it names no
    /// account, though its profiles are logged in to some.
    #[test]
    fn project_info_names_its_profiles_sessions_and_activity() {
        let mut state = with_accounts(
            &[
                (claude(), connected(), vec![organization()]),
                (codex(), connected(), vec![chatgpt_login()]),
                (claude_work(), connected(), vec![organization()]),
            ],
            AgentsSetup::default(),
        );
        read(
            &mut state,
            &claude(),
            vec![
                session("c1", "/home/user/otty", 1_000_000 - 7_200),
                session("c2", "/home/user/otty", 1_000_000 - 120),
            ],
        );
        read(
            &mut state,
            &codex(),
            vec![session("x1", "/home/user/otty", 1_000_000 - 3_600)],
        );
        read(
            &mut state,
            &claude_work(),
            vec![session("w1", "/home/user/site", 1_000_000)],
        );
        let _ = reduce(
            &mut state,
            AgentsIntent::SelectProject(PathBuf::from("/home/user/otty")),
        );

        let info = project(&state).info;

        assert_eq!(info.path, "~/otty");
        assert_eq!(
            info.profiles,
            [
                ProjectProfileViewModel {
                    profile: claude(),
                    icon: crate::testing::agent_icon("claude-code"),
                    name: String::from("Claude Code"),
                },
                ProjectProfileViewModel {
                    profile: codex(),
                    icon: crate::testing::agent_icon("codex"),
                    name: String::from("Codex"),
                },
            ]
        );
        let utc = jiff::tz::TimeZone::UTC;
        let when = |seconds| date_time_text(at(seconds), Some(&utc));
        assert_eq!(
            info.facts,
            [
                FactViewModel::new(i18n::t(Key::AgentsSessions), "3".into()),
                FactViewModel::new(
                    i18n::t(Key::AgentsStatsLastActivity),
                    when(1_000_000 - 120)
                ),
            ]
        );
    }

    /// Owner: the session list tells only when each session last changed,
    /// not when the first one started, so Project info shows no First
    /// activity; the statistics popup has the true one.
    #[test]
    fn project_info_has_no_first_activity() {
        let state = otty();

        let info = project(&state).info;

        let first = i18n::t(Key::AgentsStatsFirstActivity);
        assert!(info.facts.iter().all(|fact| fact.label != first));
    }

    /// The title of a project and of its statistics popup tell it from a
    /// project of the same folder name by their parent folders.
    #[test]
    fn the_title_of_a_project_tells_it_from_one_of_the_same_folder_name() {
        let mut state = with_profiles(&[(claude(), connected())]);
        read(
            &mut state,
            &claude(),
            vec![
                session("c1", "/work/a/otty", 2),
                session("c2", "/work/b/otty", 1),
            ],
        );
        let _ = reduce(
            &mut state,
            AgentsIntent::SelectProject(PathBuf::from("/work/b/otty")),
        );
        let title = project(&state).name;

        let _ = reduce(&mut state, AgentsIntent::ShowProjectStats);
        let popup = StatsDialogViewModel::from_state(&state, now())
            .expect("the popup is open");

        assert_eq!(title, "b/otty");
        assert_eq!(popup.title, "b/otty");
    }

    #[test]
    fn the_selected_session_is_marked_where_the_sort_puts_it() {
        let mut state = otty();
        let _ = reduce(&mut state, AgentsIntent::SelectSession(0));
        let _ = reduce(
            &mut state,
            AgentsIntent::SortSessions(SessionColumn::Title.index()),
        );

        let project = project(&state);

        assert_eq!(project.selected, Some(1), "x1 comes after c1 by title");
    }

    #[test]
    fn a_search_that_lets_nothing_through_says_so_and_suggests_while_open() {
        let mut state = otty();
        for action in [
            TagSearchAction::Focused,
            TagSearchAction::InputChanged(String::from("profile")),
        ] {
            let _ = reduce(&mut state, AgentsIntent::SessionSearch(action));
        }

        let project = project(&state);

        assert!(project.rows.is_empty());
        assert_eq!(
            project.empty_message.as_deref(),
            Some(i18n::t(Key::AgentsSessionsNothingMatches))
        );
        assert_eq!(project.search.input(), "profile");
        assert!(!project.suggestions.is_empty(), "the Profile key is one");
        assert_eq!(project.keys, sessions_table::keys());
    }

    #[test]
    fn a_missing_project_can_not_start_a_session() {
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
        let _ = reduce(
            &mut state,
            AgentsIntent::SelectProject(PathBuf::from("/work/gone")),
        );

        let project = project(&state);

        assert!(project.is_missing);
        assert!(!project.can_start);
        assert!(project.can_show_stats, "the history is still there");
        assert_eq!(project.rows.len(), 1, "its sessions still show");
    }

    #[test]
    fn a_project_of_agents_that_read_statistics_can_show_them() {
        let state = otty();

        assert!(project(&state).can_show_stats);
    }

    #[test]
    fn a_project_of_an_agent_that_reads_no_statistics_can_not_show_them() {
        let stranger = otty_agents::Profile::default_for(
            otty_agents::AgentId::new("stranger"),
            "Stranger",
            PathBuf::from("/home/user/.stranger"),
        );
        let mut state = with_profiles(&[(stranger.clone(), connected())]);
        read(&mut state, &stranger, vec![session("s1", "/work/otty", 1)]);
        let _ = reduce(
            &mut state,
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
        );

        assert!(!project(&state).can_show_stats);
    }

    #[test]
    fn a_project_whose_profiles_can_not_start_offers_no_new_session() {
        let mut state =
            with_profiles(&[(claude(), ProfileStatus::ProgramNotFound)]);
        read(&mut state, &claude(), vec![session("c1", "/work/otty", 1)]);
        let _ = reduce(
            &mut state,
            AgentsIntent::SelectProject(PathBuf::from("/work/otty")),
        );

        assert!(!project(&state).can_start);
    }

    #[test]
    fn the_new_session_button_is_lit_while_its_list_is_open() {
        let mut state = otty();
        let closed = project(&state).is_new_session_menu_open;

        let _ = reduce(&mut state, AgentsIntent::NewSession);

        assert!(!closed);
        assert!(project(&state).is_new_session_menu_open);
    }
}
