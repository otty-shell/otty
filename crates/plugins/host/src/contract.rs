//! The one place that maps each contract version a component exports to
//! the bindings this OTTY keeps for it. Which contracts a component
//! exports, and in which versions, is read by [`ExportedApi`] of
//! `otty-plugin-manifest`.
//!
//! The bindings read the WIT files of `otty-plugin-sdk`, a module per
//! version, such as `agents::agent::v1` for `otty:agents-agent@1.0.0`. This
//! OTTY has bindings for v1 of each contract only, the version
//! `Contract::supported_version` of `otty-plugin-manifest` names (ADR 0002,
//! point 4). A v2 would get its WIT folder `wit/<package>/v2/` in the SDK,
//! a module `v2` here and an arm in the map below.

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
    /// `otty:agents-agent@1.0.0`, v1, [`crate::agents::agent::v1`].
    V1,
}

impl AgentVersion {
    /// The bindings of `version`, as the component exports it: the one
    /// place to add another version of the agent contract.
    pub(crate) fn of(version: ContractVersion) -> Option<Self> {
        match version == ContractVersion::stable(1) {
            true => Some(AgentVersion::V1),
            false => None,
        }
    }
}

/// A version of the provider contract this OTTY has bindings for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProviderVersion {
    /// `otty:agents-provider@1.0.0`, v1, [`crate::agents::provider::v1`].
    V1,
}

impl ProviderVersion {
    /// The bindings of `version`, as the component exports it: the one
    /// place to add another version of the provider contract.
    pub(crate) fn of(version: ContractVersion) -> Option<Self> {
        match version == ContractVersion::stable(1) {
            true => Some(ProviderVersion::V1),
            false => None,
        }
    }
}

/// A version of the language receiver this OTTY has bindings for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LanguageVersion {
    /// `otty:language@1.0.0`, v1, [`crate::language::v1`].
    V1,
}

impl LanguageVersion {
    /// The bindings of `version`, as the component exports it: the one
    /// place to add another version of the language receiver.
    pub(crate) fn of(version: ContractVersion) -> Option<Self> {
        match version == ContractVersion::stable(1) {
            true => Some(LanguageVersion::V1),
            false => None,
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
    use super::*;

    /// The one supported version of each contract has its bindings.
    #[test]
    fn the_supported_version_of_each_contract_has_bindings() {
        let agent = Contract::Agent.supported_version();
        let provider = Contract::Provider.supported_version();
        let language = Contract::Language.supported_version();

        assert_eq!(AgentVersion::of(agent), Some(AgentVersion::V1));
        assert_eq!(ProviderVersion::of(provider), Some(ProviderVersion::V1));
        assert_eq!(LanguageVersion::of(language), Some(LanguageVersion::V1));
    }

    /// Issue 15 of spec 2026-11-23-accounts-apart-from-profiles: the
    /// versions of a plugin's contracts come from its exports, and they
    /// pick the bindings.
    #[test]
    fn a_plugins_contract_versions_come_from_its_exports() {
        let exported = ExportedApi::of_exports(
            [
                "otty:agents-agent/agent@1.0.0",
                "otty:language/language@1.0.0",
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
            Some(ContractVersion::stable(1))
        );
        assert_eq!(agent, Some(AgentVersion::V1));
        assert_eq!(provider, None);
        assert_eq!(exported.to_string(), "agents.agent v1, language v1");
    }

    /// ADR 0002, point 4: no version but v1 has bindings, neither a v2
    /// nor a beta of v1.
    #[test]
    fn a_version_with_no_bindings_maps_to_none() {
        let v2 = ContractVersion::stable(2);
        let v1beta1 = ContractVersion::beta(1, 1);

        assert_eq!(AgentVersion::of(v2), None);
        assert_eq!(ProviderVersion::of(v2), None);
        assert_eq!(LanguageVersion::of(v2), None);
        assert_eq!(AgentVersion::of(v1beta1), None);
    }
}
