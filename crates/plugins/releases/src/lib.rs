//! Installs, updates and removes OTTY plugins (spec
//! 2026-11-19-agent-plugins, Decisions 4 and 10, "Install and update
//! flow"; ADR 0002, point 2; issue 10 of spec 2026-11-27-plugins-on-trust).
//!
//! A plugin comes from the catalog of the registry, by its id
//! ([`Installer::find_in_catalog`]), or from a local folder that holds a
//! built copy ([`Installer::find_local`]); OTTY carries no plugin of its
//! own, and installs nothing from a link that is not in the registry.
//! [`Installer::refresh_catalog`] reads `registry.json` at most once an
//! hour and keeps it in the plugin records, so the next start knows which
//! versions are blocked even with no network; [`Installer::catalog`] lists
//! it for the Add plugin dialog, each tile with the icon the catalog names,
//! downloaded with the catalog, checked and kept in OTTY's cache by its
//! SHA-256, and [`Installer::mark_of`] says whether an
//! installed version is yanked or blocked. The newest version that is not
//! a pre-release, not yanked or blocked, and whose contracts this OTTY
//! knows is the one installed; each of its files must have the SHA-256 the
//! catalog lists.
//!
//! An [`InstallPlan`](otty_plugin_types::InstallPlan) holds what the
//! install dialog shows: the manifest and "Official", "Community" or
//! "Local". Two plugins may serve one id or host: every part that is on
//! reads (issue 29), so nothing is asked. [`Installer::install`] checks
//! the size of the files, the icons and the `.wasm`, keeps them in
//! `<plugins folder>/<id>/<version>/`, compiles the plugin into the cache
//! and keeps its record through
//! [`PluginRecords`](otty_plugin_types::PluginRecords), which the app's
//! state store implements.
//!
//! [`Installer::check_updates`] runs once a day and
//! [`Installer::check_update`] on demand: a newer version installs on its
//! own, with no question, since a plugin has full access and an update can
//! do anything an install can (ADR 0002). The network is behind
//! [`HttpClient`] and the compiler behind [`PluginCompiler`], so the rules
//! are tested without either. The plain values it records and reports,
//! such as the installed plugins and the report of an update check, are in
//! `otty-plugin-types`.
//!
//! Inside [`Installer::with_steps`] each work reports every
//! [`InstallStep`](otty_plugin_types::InstallStep) it reaches, a download
//! with the bytes that came, so a window can show how far it is.
//!
//! At every load the app reads an installed plugin with
//! [`InstalledFiles::read`], and its `.wasm` again with
//! [`InstalledFiles::read_wasm`] for the load itself: its manifest and
//! `.wasm` must have the SHA-256 OTTY recorded at the install, the update
//! or the Reload that put them there, or the plugin is not loaded.

mod catalog;
mod catalog_icons;
mod choose;
mod compiler;
mod download;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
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
pub use crate::package::MANIFEST_FILE;
