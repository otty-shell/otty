//! The plain values of OTTY plugins that the app shows and keeps (issue 04
//! of spec 2026-11-27-agents-review-followups).
//!
//! A [`PluginPart`] names a part of a plugin in reports, and a
//! [`PluginFailure`] says which call of it gave no answer and of which
//! [`PluginFailureKind`]; a part's card keeps its [`LastFailure`]. A
//! [`ProcessStop`] says why OTTY starts the plugin process no more.
//!
//! The errors that cross the plugin process are here too (issue 17): the
//! engine's [`EngineError`], why a plugin did not load, [`LoadError`],
//! with the [`ContractError`] of its exports, why the process refused a
//! request, [`Refusal`], and why a request got no answer, [`Unanswered`]
//! and [`RequestError`]. The installer keeps them in a [`CompilerError`].
//!
//! The installer records each [`InstalledPlugin`] with its
//! [`InstalledPart`]s, its [`Source`] and so its [`Trust`]. Before an
//! install it gives an [`InstallPlan`], while it works an [`InstallStep`],
//! after an update check an [`UpdateReport`], and when it refuses an
//! [`InstallError`].
//!
//! The values are made by `otty-plugin-host`, `otty-plugin-process` and
//! `otty-plugin-releases`, which run and install plugins; this crate holds
//! no engine, network or disk code, so the app's core crates show the
//! values without building them.

mod compiler_error;
mod contract_error;
mod engine_error;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod icon_problem;
mod install_error;
mod install_plan;
mod install_step;
mod installed_files_error;
mod installed_plugin;
mod last_failure;
mod load_error;
mod plugin_failure;
mod plugin_part;
mod plugin_records;
mod process_stop;
mod refusal;
mod repository_url;
mod source;
mod unanswered;
mod update_report;

pub use crate::compiler_error::CompilerError;
pub use crate::contract_error::ContractError;
pub use crate::engine_error::EngineError;
pub use crate::icon_problem::{IconProblem, MAX_ICON_BYTES};
pub use crate::install_error::{DiskWork, InstallError};
pub use crate::install_plan::{InstallPlan, PlanFiles, ReleaseFile};
pub use crate::install_step::InstallStep;
pub use crate::installed_files_error::InstalledFilesError;
pub use crate::installed_plugin::{FileHashes, InstalledPart, InstalledPlugin};
pub use crate::last_failure::LastFailure;
pub use crate::load_error::LoadError;
pub use crate::plugin_failure::{PluginFailure, PluginFailureKind};
pub use crate::plugin_part::PluginPart;
pub use crate::plugin_records::PluginRecords;
pub use crate::process_stop::ProcessStop;
pub use crate::refusal::Refusal;
pub use crate::repository_url::{OFFICIAL_ORGANIZATION, RepositoryUrl};
pub use crate::source::{Source, Trust};
pub use crate::unanswered::{RequestError, Unanswered};
pub use crate::update_report::{SkippedRelease, UpdateOutcome, UpdateReport};
