//! The I/O of the Settings dialog: reading and writing the saved settings,
//! which OTTY keeps in its state database (`otty-app-state`).
//!
//! The settings feature says when the settings are read or written; this
//! crate does it. The read at start gives the saved settings right away,
//! before the first frame; the reads and writes of the open dialog are
//! [`Task`](iced::Task)s that end in a
//! [`SettingsIntent`](otty_app_settings::SettingsIntent). The binary only
//! calls them and wraps the intents into its message.

mod saved;

pub use saved::{read, read_at_start, write};
