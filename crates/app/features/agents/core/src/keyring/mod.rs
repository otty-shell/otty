//! The system keyring (spec 2026-11-19, Decision 8): an agent part may
//! name the services of the system keyring where its agent keeps keys, and
//! its plugin reads them through the plugin host. A plugin has full access
//! (ADR 0002), but a keyring read may make the system ask the user to
//! unlock it, so the user allows the keyring per plugin in the keyring
//! dialog, and the agents setup keeps the ids of the plugins allowed (issue
//! 07 of spec 2026-11-25-agents-review). A plugin reads nothing there
//! before; the user is asked only while a part that is on names a service
//! and its plugin is not allowed yet, so a plugin installed later is asked
//! and one allowed before is not. Removing a plugin takes the
//! keyring back from it at once and forgets its allowance.
//!
//! A read may make the system ask the user to unlock the keyring, so the
//! plugins are let read it only once Agents mode is on screen: at the first
//! Enter of a run that finds an allowance, or at once after Allow. The
//! profiles are then read again, and the keys the parts find in the
//! keyring are listed with the others.

mod allowance;
mod dialog;

pub(crate) use allowance::{
    give_allowed, open_dialog, parts_to_allow, reduce, take_back,
};
pub use dialog::KeyringDialogIntent;
pub(crate) use dialog::{KeyringDialogProps, KeyringDialogViewModel, view};
