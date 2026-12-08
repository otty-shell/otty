//! The one place that maps each contract version a component exports to
//! the bindings this OTTY keeps for it. Which contracts a component
//! exports, and in which versions, is read by [`ExportedApi`] of
//! `otty-plugin-manifest`.
//!
//! The bindings read the WIT files of `otty-plugin-sdk`, a module per
//! version, such as `agents::agent::v0_1` for `otty:agents-agent@0.1.0`. A
//! new version, such as `agents.agent` 0.2, is added next to the old one:
//! its WIT folder in the SDK, `agents::agent::v0_2` here, a line in the map
//! below and in the list of known versions of `otty-plugin-manifest`. The
//! types of the `agents::agent` module then come from 0.2, and the 0.1 arm
//! of `AgentCalls` converts between the 0.1 types and them with `From`. The
//! old version stays as long as plugins use it.

use otty_plugin_manifest::{Contract, ContractVersion, ExportedApi};
use wasmtime::component::InstancePre;

use crate::agents::agent::AgentExports;
use crate::agents::provider::ProviderExports;
use crate::calls::CallState;
use crate::language::LanguageExports;
use crate::load_error::LoadError;

/// A version of the agent contract this OTTY has bindings for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentVersion {
    /// `otty:agents-agent@0.1`, [`crate::agents::agent::v0_1`].
    V0_1,
}

impl AgentVersion {
    /// The bindings of `version`, as the component exports it: the one
    /// place to add a new version of the agent contract.
    pub(crate) fn of(version: ContractVersion) -> Option<Self> {
        match (version.major(), version.minor()) {
            (0, 1) => Some(AgentVersion::V0_1),
            _ => None,
        }
    }
}

/// A version of the provider contract this OTTY has bindings for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProviderVersion {
    /// `otty:agents-provider@0.1`, [`crate::agents::provider::v0_1`].
    V0_1,
    /// `otty:agents-provider@0.2`, [`crate::agents::provider::v0_2`]:
    /// 0.1 with the parts of the usage a part could not read.
    V0_2,
}

impl ProviderVersion {
    /// The bindings of `version`, as the component exports it: the one
    /// place to add a new version of the provider contract.
    pub(crate) fn of(version: ContractVersion) -> Option<Self> {
        match (version.major(), version.minor()) {
            (0, 1) => Some(ProviderVersion::V0_1),
            (0, 2) => Some(ProviderVersion::V0_2),
            _ => None,
        }
    }
}

/// A version of the language receiver this OTTY has bindings for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LanguageVersion {
    /// `otty:language@0.1`, [`crate::language::v0_1`].
    V0_1,
}

impl LanguageVersion {
    /// The bindings of `version`, as the component exports it: the one
    /// place to add a new version of the language receiver.
    pub(crate) fn of(version: ContractVersion) -> Option<Self> {
        match (version.major(), version.minor()) {
            (0, 1) => Some(LanguageVersion::V0_1),
            _ => None,
        }
    }
}

/// The bindings of the contracts a plugin's component exports, each in
/// the version it exports.
pub(crate) struct ContractExports {
    agent: Option<AgentExports>,
    provider: Option<ProviderExports>,
    language: Option<LanguageExports>,
}

impl ContractExports {
    pub(crate) fn agent(&self) -> Option<&AgentExports> {
        self.agent.as_ref()
    }

    pub(crate) fn provider(&self) -> Option<&ProviderExports> {
        self.provider.as_ref()
    }

    pub(crate) fn language(&self) -> Option<&LanguageExports> {
        self.language.as_ref()
    }

    /// The exports of the component of `instance_pre` for each contract
    /// of `exported`. Refused for a contract version this OTTY has no
    /// bindings for, or an export that is not of its contract's shape.
    pub(crate) fn of_exported(
        exported: &ExportedApi,
        instance_pre: &InstancePre<CallState>,
    ) -> Result<Self, LoadError> {
        let link_error =
            |error: wasmtime::Error| LoadError::Link(error.to_string());
        let no_bindings = |contract: Contract, version: ContractVersion| {
            LoadError::Link(format!(
                "no bindings of the {contract} contract {version}"
            ))
        };

        let agent = match exported.version_of(Contract::Agent) {
            None => None,
            Some(version) => {
                let binding = AgentVersion::of(version)
                    .ok_or_else(|| no_bindings(Contract::Agent, version))?;

                Some(
                    AgentExports::new(binding, instance_pre)
                        .map_err(link_error)?,
                )
            },
        };
        let provider = match exported.version_of(Contract::Provider) {
            None => None,
            Some(version) => {
                let binding = ProviderVersion::of(version)
                    .ok_or_else(|| no_bindings(Contract::Provider, version))?;

                Some(
                    ProviderExports::new(binding, instance_pre)
                        .map_err(link_error)?,
                )
            },
        };
        let language = match exported.version_of(Contract::Language) {
            None => None,
            Some(version) => {
                let binding = LanguageVersion::of(version)
                    .ok_or_else(|| no_bindings(Contract::Language, version))?;

                Some(
                    LanguageExports::new(binding, instance_pre)
                        .map_err(link_error)?,
                )
            },
        };

        Ok(Self {
            agent,
            provider,
            language,
        })
    }
}

#[cfg(test)]
mod tests {
    use otty_plugin_manifest::known_versions;

    use super::*;
    use crate::testing::contract_version;

    #[test]
    fn every_known_contract_version_has_bindings() {
        for known in known_versions(Contract::Agent) {
            let binding = AgentVersion::of(ContractVersion::of_export(&known));

            assert!(binding.is_some(), "agent {known}");
        }
        for known in known_versions(Contract::Provider) {
            let binding =
                ProviderVersion::of(ContractVersion::of_export(&known));

            assert!(binding.is_some(), "provider {known}");
        }
        for known in known_versions(Contract::Language) {
            let binding =
                LanguageVersion::of(ContractVersion::of_export(&known));

            assert!(binding.is_some(), "language {known}");
        }
    }

    /// Issue 15 of spec 2026-11-23-accounts-apart-from-profiles: the
    /// versions of a plugin's contracts come from its exports, and they
    /// pick the bindings.
    #[test]
    fn a_plugins_contract_versions_come_from_its_exports() {
        let exported = ExportedApi::of_exports(
            [
                "otty:agents-agent/agent@0.1.3",
                "otty:language/language@0.1.0",
            ]
            .into_iter(),
        )
        .expect("one version per contract");

        let agent = exported
            .version_of(Contract::Agent)
            .and_then(AgentVersion::of);
        let provider = exported
            .version_of(Contract::Provider)
            .and_then(ProviderVersion::of);

        assert_eq!(
            exported.version_of(Contract::Agent),
            Some(contract_version(0, 1))
        );
        assert_eq!(agent, Some(AgentVersion::V0_1));
        assert_eq!(provider, None);
        assert_eq!(exported.to_string(), "agents.agent 0.1, language 0.1");
    }

    #[test]
    fn a_version_with_no_bindings_maps_to_none() {
        assert_eq!(AgentVersion::of(contract_version(0, 2)), None);
        assert_eq!(ProviderVersion::of(contract_version(0, 3)), None);
        assert_eq!(LanguageVersion::of(contract_version(0, 2)), None);
    }
}
