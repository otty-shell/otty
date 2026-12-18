//! The plain values of OTTY plugins that the app shows and keeps (issue 04
//! of spec 2026-11-27-agents-review-followups).
//!
//! A [`PluginPart`] names a part of a plugin in reports, and a
//! [`PluginFailure`] says which call of it gave no answer and of which
//! [`PluginFailureKind`]; a part's card keeps its [`LastFailure`]. A
//! [`ProcessStop`] says why OTTY starts the plugin process no more.
//!
//! The installer records each [`InstalledPlugin`] with its
//! [`InstalledPart`]s, its [`Source`] and so its [`Trust`]. It lists the
//! catalog of the registry as a [`CatalogListing`], says what the catalog
//! says of an installed version as a [`VersionMark`], and keeps the last
//! catalog it read as a [`KeptCatalog`]. Before an install it gives an
//! [`InstallPlan`], while it works an [`InstallStep`], after an update
//! check an [`UpdateReport`], and when it refuses an [`InstallError`]. The errors of the engine and of the plugin process
//! live in their own crates; an install error keeps only the text of why a
//! plugin did not compile.
//!
//! Every request OTTY sends names itself with the one [`USER_AGENT`].
//!
//! The values are made by `otty-plugin-host`, `otty-plugin-process` and
//! `otty-plugin-releases`, which run and install plugins; this crate holds
//! no engine, network or disk code, so the app's core crates show the
//! values without building them.

mod catalog;
mod file_limits;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod icon_problem;
mod install_error;
mod install_plan;
mod install_step;
mod installed_files_error;
mod installed_plugin;
mod last_failure;
mod plugin_failure;
mod plugin_part;
mod plugin_records;
mod process_stop;
mod repository_url;
mod source;
mod update_report;
mod user_agent;

pub use crate::catalog::{
    CatalogEntry, CatalogFreshness, CatalogListing, KeptCatalog, VersionMark,
};
pub use crate::file_limits::{
    MAX_ICON_BYTES, MAX_MANIFEST_BYTES, MAX_WASM_BYTES,
};
pub use crate::icon_problem::IconProblem;
pub use crate::install_error::{DiskWork, InstallError};
pub use crate::install_plan::InstallPlan;
pub use crate::install_step::InstallStep;
pub use crate::installed_files_error::InstalledFilesError;
pub use crate::installed_plugin::{FileHashes, InstalledPart, InstalledPlugin};
pub use crate::last_failure::LastFailure;
pub use crate::plugin_failure::{PluginFailure, PluginFailureKind};
pub use crate::plugin_part::PluginPart;
pub use crate::plugin_records::PluginRecords;
pub use crate::process_stop::ProcessStop;
pub use crate::repository_url::{OFFICIAL_ORGANIZATION, RepositoryUrl};
pub use crate::source::{Source, Trust};
pub use crate::update_report::{
    SkipReason, SkippedVersion, UpdateOutcome, UpdateReport,
};
pub use crate::user_agent::USER_AGENT;
