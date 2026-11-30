//! The dialog of a key a plugin part asks for with an `ask-key` need with
//! a slot (spec 2026-11-19-agent-plugins, issue 20), such as the admin key
//! that reads the bill of an organization: named by the part's label, with
//! its hint and its page, and where the key is kept, a file or an
//! environment variable. OTTY saves only the path or the variable name in
//! the saved profiles, for the account under the part's slot, never the key.
//! The dialog waits for the save, and a failed save shows in it.

mod event;
pub(crate) mod key_place_field;
mod model;
mod reducer;
mod state;
mod view;

pub use event::KeyDialogIntent;
pub(crate) use model::KeyDialogViewModel;
pub(crate) use reducer::{close_after_save, open, reduce};
pub(crate) use state::KeyDialog;
pub(crate) use view::{KeyDialogProps, view};
