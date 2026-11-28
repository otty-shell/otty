//! The shape of `otty-plugin.toml` as `toml` reads it, before any check.
//! Unknown fields are refused, so a misspelt field is never dropped
//! silently.

use serde::Deserialize;

/// The whole manifest.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawManifest {
    pub(crate) plugin: RawPlugin,
    #[serde(default)]
    pub(crate) agents: RawAgentsDomain,
}

/// The parts of the `agents` domain: `[[agents.agent]]` and
/// `[[agents.provider]]`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawAgentsDomain {
    #[serde(default)]
    pub(crate) agent: Vec<RawAgent>,
    #[serde(default)]
    pub(crate) provider: Vec<RawProvider>,
}

/// `[plugin]`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawPlugin {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) description: Option<String>,
    pub(crate) repository: Option<String>,
    pub(crate) license: Option<String>,
    #[serde(default)]
    pub(crate) authors: Vec<String>,
    pub(crate) wasm: String,
}

/// One `[[agents.agent]]`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawAgent {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) icon: Option<String>,
    pub(crate) program: Option<String>,
    #[serde(default)]
    pub(crate) program_places: Vec<String>,
    pub(crate) tested_version: Option<String>,
    pub(crate) folder_env: Option<String>,
    pub(crate) install: Option<RawInstall>,
    #[serde(default)]
    pub(crate) keyring: Vec<String>,
}

/// `[agents.agent.install]`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawInstall {
    #[serde(default)]
    pub(crate) command: Vec<String>,
    pub(crate) page: Option<String>,
}

/// One `[[agents.provider]]`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawProvider {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) icon: Option<String>,
    #[serde(default)]
    pub(crate) hosts: Vec<String>,
    pub(crate) usage_page: Option<String>,
    pub(crate) plan_usage_page: Option<String>,
    pub(crate) priced_as: Option<String>,
    pub(crate) program: Option<String>,
    #[serde(default)]
    pub(crate) program_places: Vec<String>,
    #[serde(default)]
    pub(crate) logins: Vec<RawLogins>,
}

/// One `[[agents.provider.logins]]`: an agent part of the same plugin
/// whose profiles the provider part reads its accounts in. `log_in`
/// offers Add account → "Log in with" that agent part, OTTY's own login.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawLogins {
    pub(crate) agent: String,
    pub(crate) folder_env: Option<String>,
    #[serde(default)]
    pub(crate) log_in: bool,
}
