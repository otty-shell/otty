//! The keyring dialog over the window: which parts would read which
//! services of the system keyring, with Not now and Allow.

mod event;
mod model;
mod view;

pub use event::KeyringDialogIntent;
pub(crate) use model::KeyringDialogViewModel;
pub(crate) use view::{KeyringDialogProps, view};
