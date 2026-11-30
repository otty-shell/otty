//! The Rename dialog of an account or a profile (spec 2026-11-19,
//! Decision 7): one field with the name. The name of an account is the
//! user's own, kept by the account in the saved profiles; an empty name, or its
//! own, gives it back its provider and login. The name of a profile must
//! be its own among the profiles and is saved as an edit of the profile.
//! The dialog waits for the save, and a failed save shows in it.

mod event;
mod model;
mod reducer;
mod state;
mod view;

pub use event::RenameIntent;
pub(crate) use model::RenameDialogViewModel;
pub(crate) use reducer::{
    close_after_save, open_for_account, open_for_profile, reduce,
};
pub(crate) use state::RenameDialog;
pub(crate) use view::{NAME_FIELD_ID, RenameDialogProps, view};
