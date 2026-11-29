//! The sessions of the agents and the projects made of them (spec
//! Decisions 3, 6, 14 and 15): the search and the funnel of the projects,
//! the sessions table of the selected project with its sort, what its rows
//! and buttons do, the command that starts or continues a session, the
//! statistics of a session or a project, and the New session dialog.

pub(crate) mod launch;
pub(crate) mod new_session_dialog;
pub(crate) mod project_filter;
pub(crate) mod project_search;
pub(crate) mod project_summary;
pub(crate) mod session_actions;
pub(crate) mod session_sort;
pub(crate) mod sessions_table;
pub(crate) mod stats_dialog;
