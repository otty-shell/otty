//! The remove dialog: it asks before a profile leaves the list, or before
//! OTTY's own login of an account is removed with its folder. What it asks
//! about is kept in the state of the mode; Remove and Cancel are the
//! actions of a profile and of an own login.

mod model;
mod view;

pub(crate) use model::RemoveDialogViewModel;
pub(crate) use view::{RemoveDialogProps, view};
