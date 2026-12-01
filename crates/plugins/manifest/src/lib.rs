//! The plugin manifest, `otty-plugin.toml` (spec 2026-11-19-agent-plugins,
//! "What a plugin is").
//!
//! A [`Manifest`] names the plugin and its parts, [`AgentPart`] and
//! [`ProviderPart`]: what each is, its program and how to install it, and
//! which agent parts a provider part finds its accounts in
//! ([`LoginRule`]). It declares no permissions: a plugin has full access,
//! and the registry of reviewed plugins is what protects the user (ADR
//! 0002). It names no [`Contract`]: the SDK a plugin is built with decides
//! the version of each, and [`ExportedApi`] reads them from the export
//! names of the `.wasm`, which is where "Needs a newer OTTY"
//! ([`ContractError`]) comes from. It reads them with `wasmparser` alone,
//! so the host, the installer and the registry's tool follow one rule and
//! the tool builds without wasmtime. Every page a plugin names passes
//! [`is_plugin_page`]: `https` with a host, and every plugin and part id
//! [`is_valid_id`].

mod agent_program;
mod contract;
mod contract_error;
mod environment;
mod exported_api;
mod login_rule;
mod manifest;
mod part;
mod plugin_page;
#[cfg(test)]
mod testing;
mod version;

pub use crate::agent_program::{
    ProgramInstall, ProgramInstallError, ProgramPlace, ProgramPlaceError,
};
pub use crate::contract::{Contract, ContractVersion, known_versions};
pub use crate::contract_error::ContractError;
pub use crate::environment::{Environment, is_variable_name};
pub use crate::exported_api::ExportedApi;
pub use crate::login_rule::LoginRule;
pub use crate::manifest::{
    AgentPart, MANIFEST_FILE, Manifest, ManifestError, ManifestPart,
    PluginInfo, ProviderPart,
};
pub use crate::part::{PartKind, PartRef, is_valid_id};
pub use crate::plugin_page::is_plugin_page;
pub use crate::version::PluginVersion;
