//! The contracts a component exports, read from its export names and
//! checked against the parts of its manifest. The manifest names no
//! contract: the SDK a plugin is built with decides the versions, and they
//! are in the `.wasm`.

use std::collections::BTreeMap;
use std::fmt;

use otty_plugin_manifest::{Contract, ContractVersion, Manifest};
use semver::Version;
use wasmtime::wasmparser::{BinaryReaderError, Parser, Payload};

use crate::contract_error::ContractError;

/// The contracts a component exports, each in the version it exports,
/// read from its export names such as `otty:agents-agent/agent@0.1.0`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportedApi {
    versions: BTreeMap<Contract, ContractVersion>,
}

impl ExportedApi {
    /// The exported version of `contract`, if the component exports it.
    pub fn version_of(&self, contract: Contract) -> Option<ContractVersion> {
        self.versions.get(&contract).copied()
    }

    /// The contracts among the export names `names`; other exports are not
    /// contracts and are left out. Refused when one contract is exported
    /// twice or with a version that is not semver.
    ///
    /// ```
    /// use otty_plugin_host::ExportedApi;
    /// use otty_plugin_manifest::Contract;
    ///
    /// let exported = ExportedApi::of_exports(
    ///     ["otty:agents-agent/agent@0.1.3", "wasi:cli/run@0.2.0"].into_iter(),
    /// )
    /// .expect("one version per contract");
    ///
    /// assert_eq!(exported.to_string(), "agents.agent 0.1");
    /// assert_eq!(exported.version_of(Contract::Provider), None);
    /// ```
    pub fn of_exports<'a>(
        names: impl Iterator<Item = &'a str>,
    ) -> Result<Self, ContractError> {
        let mut versions = BTreeMap::new();

        for name in names {
            let Some((interface, version)) = name.split_once('@') else {
                continue;
            };
            let contract = Contract::ALL
                .into_iter()
                .find(|contract| contract.export_name() == interface);
            let Some(contract) = contract else {
                continue;
            };
            let Ok(parsed) = Version::parse(version) else {
                return Err(ContractError::BadExportVersion {
                    contract,
                    version: version.to_string(),
                });
            };

            let exported = ContractVersion::of_export(&parsed);
            if versions.insert(contract, exported).is_some() {
                return Err(ContractError::ExportedTwice(contract));
            }
        }

        Ok(Self { versions })
    }

    /// The contracts the component in the bytes `wasm` exports, read
    /// without compiling it: an install or an update check reads a
    /// release's `.wasm` before anything else is done with it.
    pub fn of_wasm(wasm: &[u8]) -> Result<Self, ContractError> {
        let unreadable = |error: BinaryReaderError| {
            ContractError::Unreadable(error.to_string())
        };
        let mut names = Vec::new();
        // 1 in the component itself, more in the modules and components
        // it holds, whose exports are not the plugin's.
        let mut depth = 0_usize;

        for payload in Parser::new(0).parse_all(wasm) {
            match payload.map_err(unreadable)? {
                Payload::Version { .. } => depth += 1,
                Payload::End(_) => depth = depth.saturating_sub(1),
                Payload::ComponentExportSection(exports) if depth == 1 => {
                    for export in exports {
                        names.push(export.map_err(unreadable)?.name.name);
                    }
                },
                _ => {},
            }
        }

        Self::of_exports(names.into_iter())
    }

    /// Checks the exports against the parts of `manifest`: this OTTY
    /// knows every exported version, every part has its contract
    /// exported, and every exported contract of a kind of part has a
    /// part. A newer version is told first: such a plugin is made for a
    /// newer OTTY, whatever else does not fit.
    pub fn check(&self, manifest: &Manifest) -> Result<(), ContractError> {
        for (contract, version) in &self.versions {
            if !version.is_known(*contract) {
                return Err(ContractError::NeedsNewerOtty {
                    contract: *contract,
                    version: *version,
                });
            }
        }

        let parts = manifest.parts();
        for part in &parts {
            if !self.versions.contains_key(&part.kind().contract()) {
                return Err(ContractError::PartWithoutContract(part.clone()));
            }
        }

        let part_kinds = self
            .versions
            .keys()
            .filter_map(|contract| contract.part_kind());
        for kind in part_kinds {
            if !parts.iter().any(|part| part.kind() == kind) {
                return Err(ContractError::ContractWithoutPart(kind));
            }
        }

        Ok(())
    }
}

impl fmt::Display for ExportedApi {
    /// Writes `agents.agent 0.1, agents.provider 0.1`, or `nothing`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let listed: Vec<String> = self
            .versions
            .iter()
            .map(|(contract, version)| format!("{contract} {version}"))
            .collect();

        if listed.is_empty() {
            return formatter.write_str("nothing");
        }

        formatter.write_str(&listed.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use otty_plugin_manifest::{Manifest, PartKind, PartRef};

    use super::*;
    use crate::testing::{
        TEST_PLUGIN_MANIFEST, TempDir, contract_version, example_wasm, fixture,
        fixture_with_agent_0_2,
    };

    fn exports(names: &[&str]) -> ExportedApi {
        ExportedApi::of_exports(names.iter().copied()).expect("exports")
    }

    fn agent_only() -> Manifest {
        Manifest::parse(TEST_PLUGIN_MANIFEST).expect("valid")
    }

    fn agent_and_provider() -> Manifest {
        let text = format!(
            "{TEST_PLUGIN_MANIFEST}\n[[agents.provider]]\nid = \
             \"test-provider\"\nname = \"Test provider\"\nicon = \
             \"test.svg\"\nhosts = [\"example.com\"]\n"
        );

        Manifest::parse(&text).expect("valid")
    }

    #[test]
    fn exports_give_their_contracts_and_skip_other_exports() {
        let exported = exports(&[
            "otty:agents-agent/agent@0.1.3",
            "otty:test/misbehave@0.1.0",
            "otty:language/language@0.1.0",
            "otty:agents-provider/provider@0.1.0",
            "otty:agent/agent@0.1.0",
        ]);

        assert_eq!(
            exported.to_string(),
            "agents.agent 0.1, agents.provider 0.1, language 0.1"
        );
    }

    #[test]
    fn a_contract_exported_twice_is_refused() {
        let exported = ExportedApi::of_exports(
            [
                "otty:agents-agent/agent@0.1.0",
                "otty:agents-agent/agent@0.2.0",
            ]
            .into_iter(),
        );

        assert_eq!(
            exported,
            Err(ContractError::ExportedTwice(Contract::Agent))
        );
    }

    #[test]
    fn a_contract_version_that_is_not_semver_is_refused() {
        let exported = ExportedApi::of_exports(
            ["otty:agents-agent/agent@latest"].into_iter(),
        );

        assert_eq!(
            exported,
            Err(ContractError::BadExportVersion {
                contract: Contract::Agent,
                version: "latest".to_string(),
            })
        );
    }

    #[test]
    fn exports_that_fit_the_parts_are_kept() {
        let checked =
            exports(&["otty:agents-agent/agent@0.1.2"]).check(&agent_only());

        assert_eq!(checked, Ok(()));
    }

    #[test]
    fn an_unknown_exported_contract_version_needs_a_newer_otty() {
        let checked =
            exports(&["otty:agents-agent/agent@0.2.0"]).check(&agent_only());

        let error = checked.expect_err("refused");
        assert_eq!(
            error,
            ContractError::NeedsNewerOtty {
                contract: Contract::Agent,
                version: contract_version(0, 2),
            }
        );
        assert_eq!(
            error.to_string(),
            "Needs a newer OTTY (agents.agent contract 0.2)"
        );
    }

    /// A newer contract version tells first, before any part that does
    /// not fit: the plugin is made for a newer OTTY.
    #[test]
    fn a_newer_contract_needs_a_newer_otty_before_the_parts_are_checked() {
        let checked = exports(&["otty:agents-provider/provider@0.3.1"])
            .check(&agent_only());

        assert_eq!(
            checked,
            Err(ContractError::NeedsNewerOtty {
                contract: Contract::Provider,
                version: contract_version(0, 3),
            })
        );
    }

    #[test]
    fn a_declared_part_whose_contract_is_not_exported_is_refused() {
        let checked = exports(&["otty:agents-agent/agent@0.1.0"])
            .check(&agent_and_provider());

        let error = checked.expect_err("refused");
        assert_eq!(
            error,
            ContractError::PartWithoutContract(PartRef::provider(
                "test-provider"
            ))
        );
        assert_eq!(
            error.to_string(),
            "The provider part `test-provider` needs the `agents.provider` \
             contract, but the .wasm does not export it"
        );
    }

    #[test]
    fn an_exported_contract_with_no_part_is_refused() {
        let checked = exports(&[
            "otty:agents-agent/agent@0.1.0",
            "otty:agents-provider/provider@0.1.0",
        ])
        .check(&agent_only());

        let error = checked.expect_err("refused");
        assert_eq!(
            error,
            ContractError::ContractWithoutPart(PartKind::Provider)
        );
        assert_eq!(
            error.to_string(),
            "The .wasm exports the `agents.provider` contract, but the \
             plugin has no provider part"
        );
    }

    /// Issue 20: the language receiver belongs to no part, so a plugin
    /// that exports it needs no part of its own for it.
    #[test]
    fn the_language_receiver_needs_no_part() {
        let checked = exports(&[
            "otty:agents-agent/agent@0.1.0",
            "otty:language/language@0.1.0",
        ])
        .check(&agent_only());

        assert_eq!(checked, Ok(()));
    }

    /// The exports are read from the bytes of the `.wasm`, without
    /// compiling it, as an install or an update check needs.
    #[test]
    fn the_contracts_of_a_wasm_are_read_from_its_bytes() {
        let example = std::fs::read(example_wasm()).expect("example");
        let minimal = std::fs::read(fixture("minimal")).expect("minimal");

        let example = ExportedApi::of_wasm(&example).expect("a component");
        let minimal = ExportedApi::of_wasm(&minimal).expect("a component");

        assert_eq!(
            example.to_string(),
            "agents.agent 0.1, agents.provider 0.1, language 0.1"
        );
        assert_eq!(minimal.to_string(), "agents.agent 0.1");
    }

    #[test]
    fn a_wasm_that_exports_a_newer_agent_contract_reads_as_one() {
        let folder = TempDir::new();
        let path = fixture_with_agent_0_2("minimal", folder.path());
        let bytes = std::fs::read(path).expect("the test plugin");

        let exported = ExportedApi::of_wasm(&bytes).expect("a component");

        assert_eq!(
            exported.version_of(Contract::Agent),
            Some(contract_version(0, 2))
        );
    }

    #[test]
    fn a_file_that_is_not_a_component_has_no_contracts() {
        let exported = ExportedApi::of_wasm(b"not wasm");

        assert!(
            matches!(exported, Err(ContractError::Unreadable(_))),
            "{exported:?}"
        );
    }
}
