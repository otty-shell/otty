//! The Add account dialog (spec 2026-11-23-accounts-apart-from-profiles,
//! Decision 6, with the owner's prototype): the provider of the account,
//! picked from the provider parts that are on, and how to add it. A part
//! whose manifest offers "Log in with <agent>" makes OTTY's own login:
//! when the provider is picked, the part is asked for the agent's login
//! command for a new own login's folder, and Continue makes that empty
//! folder, saves the own login in the saved profiles and runs the command in a
//! terminal tab the feature watches (`login_tabs.rs`). OTTY never handles
//! a password or a login flow itself. "Paste a key" is shown off, it comes
//! later (Decision 10). With no provider part on, the dialog offers Plugins
//! mode.

mod event;
mod model;
mod reducer;
mod state;
mod view;

pub use event::AddAccountIntent;
pub(crate) use model::AddAccountDialogViewModel;
pub(crate) use reducer::{folder_made, log_in_label, open, prepared, reduce};
pub(crate) use state::AddAccountDialog;
pub(crate) use view::{AddAccountDialogProps, view};
