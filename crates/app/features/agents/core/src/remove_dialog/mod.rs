//! The remove dialog: it asks before an added profile leaves the list, or
//! before OTTY's own login of an account is removed with its folder.
//! Remove removes it, and Cancel removes nothing.

mod event;
mod model;
mod reducer;
mod state;
mod view;

pub use event::RemoveDialogIntent;
pub(crate) use model::RemoveDialogViewModel;
pub(crate) use reducer::{open_for_own_login, open_for_profile, reduce};
pub(crate) use state::Removal;
pub(crate) use view::{RemoveDialogProps, view};
