//! The plugin manifest, `otty-plugin.toml`, and the permissions of each
//! part of a plugin (spec 2026-11-19-agent-plugins, "What a plugin is" and
//! "Permissions").
//!
//! A [`Manifest`] names the plugin and its parts, [`AgentPart`] and
//! [`ProviderPart`], each with its own [`PartPermissions`]. Each part
//! lists what it may do as [`PermissionLine`]s, the data the install and
//! update dialogs build their words from and an update is compared by,
//! and the [`AccessLevel`] they give it: Limited or Full access.
//! It names no
//! [`Contract`]: the SDK a plugin is built with decides the version of
//! each, and `otty-plugin-host` reads them from the `.wasm`, which is
//! where "Needs a newer OTTY" comes from.
//! [`Permissions`] are the permissions of one part made concrete for an
//! [`Environment`]: they answer whether that part may read a path, run a
//! program, call a host, open a key place or compare a key with a prefix,
//! and whether a command a part returned is one of its [`StartRule`]s. A
//! provider part's [`LoginRule`]s add what it reads inside the
//! [`LoginFolder`]s OTTY gives it for one call. Every page a plugin names
//! passes [`is_plugin_page`]: `https` with a host.

mod agent_program;
mod contract;
mod environment;
mod glob_overlap;
mod manifest;
mod part;
mod path_glob;
mod permissions;
mod plugin_page;
#[cfg(test)]
mod testing;
mod version;

pub use crate::agent_program::{ProgramInstall, ProgramPlace};
pub use crate::contract::{Contract, ContractVersion, known_versions};
pub use crate::environment::Environment;
pub use crate::manifest::{
    AgentPart, Manifest, ManifestError, PluginInfo, ProviderPart,
};
pub use crate::part::{Domain, PartKind, PartRef};
pub use crate::path_glob::{FolderGlob, GlobProblem, PathGlob};
pub use crate::permissions::{
    AccessLevel, JsonPointer, KeyColumn, KeyPlace, KeyRule, KeyringRule,
    LoginFolder, LoginKeys, LoginRule, PartPermissions, PermissionLine,
    Permissions, ProgramRule, StartRefusal, StartRule, read_whole_by,
};
pub use crate::plugin_page::is_plugin_page;
pub use crate::version::PluginVersion;
