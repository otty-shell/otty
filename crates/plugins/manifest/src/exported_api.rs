//! The contracts a component exports, read from its export names and
//! checked against the parts of its manifest. The manifest names no
//! contract: the SDK a plugin is built with decides the versions, and they
//! are in the `.wasm`. The names are read with `wasmparser` alone, so the
//! host and the registry's tool read them by one rule, and the tool builds
//! without wasmtime.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use semver::Version;
use wasmparser::{BinaryReaderError, Parser, Payload};

use crate::contract::{Contract, ContractVersion};
use crate::contract_error::ContractError;
use crate::manifest::Manifest;

/// The contracts a component exports, each in the version it exports,
/// read from its export names such as `otty:agents-agent/agent@1.0.0`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportedApi {
    versions: BTreeMap<Contract, ContractVersion>,
}

impl ExportedApi {
    /// Every exported contract with its version, ordered by contract.
    pub fn versions(&self) -> &BTreeMap<Contract, ContractVersion> {
        &self.versions
    }

    /// The exported version of `contract`, if the component exports it.
    pub fn version_of(&self, contract: Contract) -> Option<ContractVersion> {
        self.versions.get(&contract).copied()
    }

    /// The contracts among the export names `names`; other exports are not
    /// contracts and are left out. Refused when one contract is exported
    /// twice, or with a WIT id that is no contract version: one after the
    /// supported version, such as `2.1.0` or `1.0.1`, needs a newer OTTY,
    /// named as written; any other, such as the `0.1.0` of the contracts
    /// before v1, is not supported. As in [`ExportedApi::check`], a
    /// contract before the supported version wins over one past it.
    ///
    /// ```
    /// use otty_plugin_manifest::{Contract, ExportedApi};
    ///
    /// let exported = ExportedApi::of_exports(
    ///     ["otty:agents-agent/agent@1.0.0", "wasi:cli/run@0.2.0"].into_iter(),
    /// )
    /// .expect("one version per contract");
    ///
    /// assert_eq!(exported.to_string(), "agents.agent v1");
    /// assert_eq!(exported.version_of(Contract::Provider), None);
    /// ```
    pub fn of_exports<'a>(
        names: impl Iterator<Item = &'a str>,
    ) -> Result<Self, ContractError> {
        let mut versions = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut too_new = None;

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
            if !seen.insert(contract) {
                return Err(ContractError::ExportedTwice(contract));
            }
            let exported = Version::parse(version)
                .ok()
                .and_then(|parsed| ContractVersion::of_export(&parsed));
            let Some(exported) = exported else {
                let error = unreadable_export(contract, version);
                match error {
                    ContractError::NeedsNewerOtty { .. } => {
                        too_new.get_or_insert(error);
                        continue;
                    },
                    _ => return Err(error),
                }
            };

            versions.insert(contract, exported);
        }

        if let Some(error) = too_new {
            return Err(earlier_version(&versions).unwrap_or(error));
        }
        Ok(Self { versions })
    }

    /// The contracts the component in the bytes `wasm` exports, read
    /// without compiling it: an install or an update check reads a
    /// release's `.wasm` before anything else is done with it, and the
    /// registry's tool reads a built one.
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

    /// Checks the exports against the parts of `manifest`: every
    /// exported version is the one this OTTY supports, every part has its
    /// contract exported, and every exported contract of a kind of part
    /// has a part. A version past the supported one is "Needs a newer
    /// OTTY"; one before it, such as an earlier beta, is not supported.
    /// The versions are told first, whatever else does not fit, and of
    /// several, a version before the supported one wins over one past it,
    /// whichever contract it is: a newer OTTY alone would not run the
    /// plugin.
    pub fn check(&self, manifest: &Manifest) -> Result<(), ContractError> {
        if let Some(error) = earlier_version(&self.versions) {
            return Err(error);
        }
        let later = self.versions.iter().find(|(contract, version)| {
            **version > contract.supported_version()
        });
        if let Some((contract, version)) = later {
            return Err(ContractError::NeedsNewerOtty {
                contract: *contract,
                version: version.to_string(),
            });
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
    /// Writes `agents.agent v1, agents.provider v1`, or `nothing`.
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

/// Why the WIT id `version` of an export of `contract`, which has no
/// contract version, is refused: after the supported version in the order
/// of semver, such as `2.1.0` or `1.0.1`, it needs a newer OTTY, named as
/// written; else, such as `0.1.0`, `1.0.0-rc.1`, an id with build
/// metadata such as `1.0.0+dev`, or an id that is not semver, it is not
/// supported. Build metadata is never compared: semver gives it no order.
fn unreadable_export(contract: Contract, version: &str) -> ContractError {
    let supported = contract.supported_version();
    let first = Version::new(supported.major(), 0, 0);
    let is_later = Version::parse(version)
        .is_ok_and(|parsed| parsed.build.is_empty() && parsed > first);

    match is_later {
        true => ContractError::NeedsNewerOtty {
            contract,
            version: version.to_string(),
        },
        _ => ContractError::UnsupportedVersion {
            contract,
            version: version.to_string(),
            supported,
        },
    }
}

/// The first contract of `versions` exported at a version before the one
/// this OTTY supports, as the error that refuses it.
fn earlier_version(
    versions: &BTreeMap<Contract, ContractVersion>,
) -> Option<ContractError> {
    versions
        .iter()
        .find(|(contract, version)| **version < contract.supported_version())
        .map(|(contract, version)| ContractError::UnsupportedVersion {
            contract: *contract,
            version: version.to_string(),
            supported: contract.supported_version(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::{PartKind, PartRef};
    use crate::testing::{
        OPENAI_MANIFEST, OPENCODE_MANIFEST, host_example_wasm, host_fixture,
        with_agent_v2,
    };

    fn exports(names: &[&str]) -> ExportedApi {
        ExportedApi::of_exports(names.iter().copied()).expect("exports")
    }

    fn agent_only() -> Manifest {
        Manifest::parse(OPENCODE_MANIFEST).expect("valid")
    }

    fn agent_and_provider() -> Manifest {
        Manifest::parse(OPENAI_MANIFEST).expect("valid")
    }

    #[test]
    fn exports_give_their_contracts_and_skip_other_exports() {
        let exported = exports(&[
            "otty:agents-agent/agent@1.0.0",
            "otty:test/misbehave@0.1.0",
            "otty:language/language@1.0.0",
            "otty:agents-provider/provider@1.0.0-beta.2",
            "otty:agent/agent@0.1.0",
        ]);

        assert_eq!(
            exported.to_string(),
            "agents.agent v1, agents.provider v1beta2, language v1"
        );
    }

    #[test]
    fn a_contract_exported_twice_is_refused() {
        let exported = ExportedApi::of_exports(
            [
                "otty:agents-agent/agent@1.0.0",
                "otty:agents-agent/agent@2.0.0",
            ]
            .into_iter(),
        );

        assert_eq!(
            exported,
            Err(ContractError::ExportedTwice(Contract::Agent))
        );
    }

    #[test]
    fn a_contract_version_that_is_not_semver_is_not_supported() {
        let exported = ExportedApi::of_exports(
            ["otty:agents-agent/agent@latest"].into_iter(),
        );

        assert_eq!(
            exported,
            Err(ContractError::UnsupportedVersion {
                contract: Contract::Agent,
                version: "latest".to_string(),
                supported: ContractVersion::stable(1),
            })
        );
    }

    /// ADR 0002, point 4: releases before the first announced one keep no
    /// backward compatibility, so a plugin built for the 0.1 contracts is
    /// refused, and the reason names the version this OTTY supports.
    #[test]
    fn a_plugin_built_for_a_0_x_contract_is_not_supported() {
        let exported = ExportedApi::of_exports(
            ["otty:agents-provider/provider@0.1.0"].into_iter(),
        );

        let error = exported.expect_err("refused");
        assert_eq!(
            error,
            ContractError::UnsupportedVersion {
                contract: Contract::Provider,
                version: "0.1.0".to_string(),
                supported: ContractVersion::stable(1),
            }
        );
        assert_eq!(
            error.to_string(),
            "The .wasm is built for the `agents.provider` contract `0.1.0`, \
             but this OTTY supports `agents.provider` v1 only"
        );
    }

    /// The review of PR #147: an export past v1 that has no contract
    /// version, such as `2.1.0` or `2.0.1`, needs a newer OTTY, and is
    /// named as the `.wasm` writes it.
    #[test]
    fn an_export_past_v1_of_another_form_needs_a_newer_otty() {
        for id in ["2.1.0", "2.0.1", "2.0.0-rc.1"] {
            let name = format!("otty:agents-agent/agent@{id}");

            let exported = ExportedApi::of_exports([name.as_str()].into_iter());

            assert_eq!(
                exported,
                Err(ContractError::NeedsNewerOtty {
                    contract: Contract::Agent,
                    version: id.to_string(),
                }),
                "{id}"
            );
        }
    }

    /// The review of PR #147: a contract exported at v1 and at a later id
    /// of another form is exported twice, in either order.
    #[test]
    fn a_contract_at_v1_and_at_a_later_id_is_exported_twice() {
        for names in [
            [
                "otty:agents-agent/agent@1.0.0",
                "otty:agents-agent/agent@2.1.0",
            ],
            [
                "otty:agents-agent/agent@2.1.0",
                "otty:agents-agent/agent@1.0.0",
            ],
        ] {
            let exported = ExportedApi::of_exports(names.into_iter());

            assert_eq!(
                exported,
                Err(ContractError::ExportedTwice(Contract::Agent)),
                "{names:?}"
            );
        }
    }

    /// The review of PR #147: an export of v1 with a minor or a patch,
    /// such as `1.1.0` or `1.0.1`, is newer than v1, not older.
    #[test]
    fn an_export_of_v1_with_a_minor_or_a_patch_needs_a_newer_otty() {
        for id in ["1.1.0", "1.0.1"] {
            let name = format!("otty:agents-agent/agent@{id}");

            let exported = ExportedApi::of_exports([name.as_str()].into_iter());

            let error = exported.expect_err(id);
            assert_eq!(
                error,
                ContractError::NeedsNewerOtty {
                    contract: Contract::Agent,
                    version: id.to_string(),
                },
                "{id}"
            );
            assert_eq!(
                error.to_string(),
                format!("Needs a newer OTTY (agents.agent contract {id})")
            );
        }
    }

    /// Before v1 stays unsupported: a pre-release of v1 that is no alpha
    /// or beta, and the 0.x versions.
    #[test]
    fn an_export_before_v1_of_another_form_is_not_supported() {
        for id in ["1.0.0-rc.1", "0.2.0", "1.0.0+dev", "2.0.0+dev"] {
            let name = format!("otty:agents-agent/agent@{id}");

            let exported = ExportedApi::of_exports([name.as_str()].into_iter());

            assert_eq!(
                exported,
                Err(ContractError::UnsupportedVersion {
                    contract: Contract::Agent,
                    version: id.to_string(),
                    supported: ContractVersion::stable(1),
                }),
                "{id}"
            );
        }
    }

    /// An earlier contract still wins over a later export of another
    /// form, whichever is exported first.
    #[test]
    fn an_earlier_contract_wins_over_a_later_export_of_another_form() {
        for names in [
            [
                "otty:agents-provider/provider@2.1.0",
                "otty:agents-agent/agent@1.0.0-beta.1",
            ],
            [
                "otty:agents-agent/agent@1.0.0-beta.1",
                "otty:agents-provider/provider@2.1.0",
            ],
        ] {
            let exported = ExportedApi::of_exports(names.into_iter());

            assert_eq!(
                exported,
                Err(ContractError::UnsupportedVersion {
                    contract: Contract::Agent,
                    version: "v1beta1".to_string(),
                    supported: ContractVersion::stable(1),
                }),
                "{names:?}"
            );
        }
    }

    #[test]
    fn exports_that_fit_the_parts_are_kept() {
        let checked =
            exports(&["otty:agents-agent/agent@1.0.0"]).check(&agent_only());

        assert_eq!(checked, Ok(()));
    }

    #[test]
    fn a_contract_version_past_v1_needs_a_newer_otty() {
        let checked =
            exports(&["otty:agents-agent/agent@2.0.0"]).check(&agent_only());

        let error = checked.expect_err("refused");
        assert_eq!(
            error,
            ContractError::NeedsNewerOtty {
                contract: Contract::Agent,
                version: "v2".to_string(),
            }
        );
        assert_eq!(
            error.to_string(),
            "Needs a newer OTTY (agents.agent contract v2)"
        );
    }

    /// A beta of v1 comes before v1: this OTTY no longer supports it.
    #[test]
    fn a_beta_before_v1_is_not_supported() {
        let checked = exports(&["otty:agents-agent/agent@1.0.0-beta.1"])
            .check(&agent_only());

        assert_eq!(
            checked,
            Err(ContractError::UnsupportedVersion {
                contract: Contract::Agent,
                version: "v1beta1".to_string(),
                supported: ContractVersion::stable(1),
            })
        );
    }

    /// The review of PR #147: of one plugin's contracts, an earlier one
    /// wins over a later one, whichever contract it is, since a newer
    /// OTTY alone would not run the plugin.
    #[test]
    fn an_earlier_contract_wins_over_a_later_one_in_either_order() {
        let agent_beta = exports(&[
            "otty:agents-agent/agent@1.0.0-beta.1",
            "otty:agents-provider/provider@2.0.0",
        ]);
        let provider_beta = exports(&[
            "otty:agents-agent/agent@2.0.0",
            "otty:agents-provider/provider@1.0.0-beta.1",
        ]);

        let agent_checked = agent_beta.check(&agent_only());
        let provider_checked = provider_beta.check(&agent_only());

        assert_eq!(
            agent_checked,
            Err(ContractError::UnsupportedVersion {
                contract: Contract::Agent,
                version: "v1beta1".to_string(),
                supported: ContractVersion::stable(1),
            })
        );
        assert_eq!(
            provider_checked,
            Err(ContractError::UnsupportedVersion {
                contract: Contract::Provider,
                version: "v1beta1".to_string(),
                supported: ContractVersion::stable(1),
            })
        );
    }

    /// A newer contract version tells first, before any part that does
    /// not fit: the plugin is made for a newer OTTY.
    #[test]
    fn a_newer_contract_needs_a_newer_otty_before_the_parts_are_checked() {
        let checked = exports(&["otty:agents-provider/provider@3.0.0"])
            .check(&agent_only());

        assert_eq!(
            checked,
            Err(ContractError::NeedsNewerOtty {
                contract: Contract::Provider,
                version: "v3".to_string(),
            })
        );
    }

    #[test]
    fn a_declared_part_whose_contract_is_not_exported_is_refused() {
        let checked = exports(&["otty:agents-agent/agent@1.0.0"])
            .check(&agent_and_provider());

        let error = checked.expect_err("refused");
        assert_eq!(
            error,
            ContractError::PartWithoutContract(PartRef::provider("openai"))
        );
        assert_eq!(
            error.to_string(),
            "The provider part `openai` needs the `agents.provider` \
             contract, but the .wasm does not export it"
        );
    }

    #[test]
    fn an_exported_contract_with_no_part_is_refused() {
        let checked = exports(&[
            "otty:agents-agent/agent@1.0.0",
            "otty:agents-provider/provider@1.0.0",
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
            "otty:agents-agent/agent@1.0.0",
            "otty:language/language@1.0.0",
        ])
        .check(&agent_only());

        assert_eq!(checked, Ok(()));
    }

    /// The exports are read from the bytes of the `.wasm`, without
    /// compiling it, as an install or an update check needs.
    #[test]
    fn the_contracts_of_a_wasm_are_read_from_its_bytes() {
        let example = host_example_wasm();
        let minimal = host_fixture("minimal");

        let example = ExportedApi::of_wasm(&example).expect("a component");
        let minimal = ExportedApi::of_wasm(&minimal).expect("a component");

        assert_eq!(
            example.to_string(),
            "agents.agent v1, agents.provider v1, language v1"
        );
        assert_eq!(minimal.to_string(), "agents.agent v1");
    }

    #[test]
    fn a_wasm_that_exports_a_newer_agent_contract_reads_as_one() {
        let bytes = with_agent_v2(host_fixture("minimal"));

        let exported = ExportedApi::of_wasm(&bytes).expect("a component");

        assert_eq!(
            exported.version_of(Contract::Agent),
            Some(ContractVersion::stable(2))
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
