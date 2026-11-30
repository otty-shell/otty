//! Everything the OTTY app remembers, in one SQLite database: `state.db`
//! in the app's data folder (issue 08 of spec 2026-11-27-plugins-on-trust).
//!
//! The binary opens the [`Store`] once at start, before the first frame,
//! and hands it to the io crates, which call it from their background
//! works, never from the window's thread. Each group of tables (settings,
//! quick launches, pinned modes, plugins, agents, prices) has one read and
//! one write, which take and give the plain values the features already
//! use. A write replaces the rows of its group in one transaction, so a
//! write that fails halfway changes nothing.
//!
//! Export and Import of the Settings dialog read the settings, the tree of
//! launches and the pinned modes into one [`ExportFile`] and import one in
//! a single transaction (issue 09).
//!
//! # Example
//!
//! ```no_run
//! use std::path::Path;
//!
//! use otty_app_settings::SettingsData;
//! use otty_app_state::Store;
//!
//! let store = Store::open(Path::new("/home/user/.local/share/otty"))?;
//!
//! store.write_settings(&SettingsData::defaults("/bin/zsh"))?;
//! let (settings, _) = store.read_settings("/bin/sh")?.into_parts();
//!
//! assert_eq!(settings.terminal_shell(), "/bin/zsh");
//! # Ok::<(), otty_app_state::StateError>(())
//! ```

mod app_values;
mod backup;
mod error;
mod export_file;
mod migrations;
mod opening;
mod pinned_modes;
mod plugin_records;
mod plugins;
mod prices;
mod quick_launches;
mod saved_profiles;
mod settings;
mod store;
#[cfg(test)]
mod testing;
mod transfer;

pub use crate::error::StateError;
pub use crate::export_file::{ExportFile, ExportFileError};
pub use crate::opening::OpenNotice;
pub use crate::store::{STATE_FILE, Store};
pub use crate::transfer::Imported;
