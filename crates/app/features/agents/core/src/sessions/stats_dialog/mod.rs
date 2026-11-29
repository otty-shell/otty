//! The statistics dialog: what it is about, a session or the selected
//! project, what was read for it and the choices of its usage block;
//! opening it asks for the read, and its answer fills it (spec Decisions
//! 14 and 15, spec 2026-11-19 Decision 6).

mod model;
mod reducer;
mod state;
mod view;

pub(crate) use model::StatsDialogViewModel;
pub(crate) use reducer::{
    apply_project, apply_session, can_show_project_stats, show_project,
    show_session,
};
pub(crate) use state::StatsDialog;
pub(crate) use view::{StatsDialogProps, view};
