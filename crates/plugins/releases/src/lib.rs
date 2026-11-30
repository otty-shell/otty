//! Installs, updates and removes OTTY plugins (spec
//! 2026-11-19-agent-plugins, Decisions 4, 9 and 10, "Install and update
//! flow").
//!
//! A plugin comes from the GitHub releases of its repository
//! ([`Installer::find_release`]) or from a local folder that holds a built
//! copy ([`Installer::find_local`]); OTTY carries no plugin of its own. An
//! [`InstallPlan`](otty_plugin_types::InstallPlan) holds what the
//! install dialog shows: the manifest and "Official", "Community" or
//! "Local". Two plugins may serve one id or host: every part that is on
//! reads (issue 29), so nothing is asked. [`Installer::install`] downloads
//! or copies the files,
//! checks their size, the icons and the `.wasm`, keeps them in
//! `<plugins folder>/<id>/<version>/`, compiles the plugin into the cache
//! and keeps its record through [`PluginRecords`](otty_plugin_types::PluginRecords),
//! which the app's state store implements.
//!
//! [`Installer::check_updates`] runs once a day and
//! [`Installer::check_update`] on demand: a newer release installs on its
//! own, with no question, since a plugin has full access and an update
//! can do anything an install can (ADR 0002). The network is behind [`HttpClient`] and the compiler behind
//! [`PluginCompiler`], so the rules are tested without either. The plain
//! values it records and reports, such as the installed plugins and the
//! report of an update check, are in `otty-plugin-types`.
//!
//! Inside [`Installer::with_steps`] each work reports every
//! [`InstallStep`](otty_plugin_types::InstallStep) it reaches, a download with the bytes that came, so a
//! window can show how far it is.
//!
//! At every load the app reads an installed plugin with
//! [`InstalledFiles::read`], and its `.wasm` again with
//! [`InstalledFiles::read_wasm`] for the load itself: its manifest and
//! `.wasm` must have the SHA-256 OTTY recorded at the install, the update
//! or the Reload that put them there, or the plugin is not loaded.

mod choose;
mod compiler;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod github;
mod http;
mod icon;
mod installed_files;
mod installer;
mod package;
#[cfg(test)]
mod testing;

pub use crate::compiler::{CompilerError, PluginCompiler};
pub use crate::http::{HttpBody, HttpClient, HttpError, UreqClient};
pub use crate::installed_files::InstalledFiles;
pub use crate::installer::Installer;
pub use crate::installer::updates::UPDATE_CHECK_EVERY;
pub use crate::package::{MANIFEST_FILE, MAX_WASM_BYTES};
