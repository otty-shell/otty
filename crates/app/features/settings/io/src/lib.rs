//! The I/O of the Settings dialog: reading and writing the saved settings,
//! which OTTY keeps in its state database (`otty-app-state`), and the
//! export and the import of the settings, the launches and the pinned modes
//! through the system's own file dialogs.
//!
//! The settings feature says when the settings are read or written and
//! when to export or import; this crate does it. The read at start gives
//! the saved settings right away, before the first frame; the reads and
//! writes of the open dialog are [`Task`](iced::Task)s that end in a
//! [`SettingsIntent`](otty_app_settings::SettingsIntent), and an import ends
//! in an [`ImportAnswer`], whose parts the binary gives to each feature.
//! The binary only calls them and wraps the answers into its message.

#[cfg(target_os = "linux")]
mod dialog_support;
mod export;
mod file_dialog;
mod import;
mod saved;

pub use export::export;
pub use import::{ImportAnswer, import};
pub use saved::{read, read_at_start, write};
