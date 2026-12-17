//! Which version of the catalog to install (issue 10 of spec
//! 2026-11-27-plugins-on-trust): the newest one that is not a pre-release,
//! not yanked, not blocked, and whose contracts this OTTY all supports. The
//! catalog lists the contracts of every version, so nothing is downloaded
//! to choose. A version skipped for its contracts needs a newer OTTY, or
//! was built for an earlier contract version, by the order of contract
//! versions (ADR 0002, point 4). Of several contracts of one version that
//! do not fit, an earlier one wins over a later one, whichever contract
//! sorts first: a newer OTTY alone would not run that version.

use otty_plugin_manifest::{Contract, ContractVersion, PluginVersion};
use otty_plugin_registry::{RegistryPlugin, RegistryVersion};
use otty_plugin_types::{InstallError, SkipReason, SkippedVersion};

/// The version picked, if any; the newest version skipped because it
/// needs a newer OTTY; and the newest skipped because it was built for an
/// earlier contract version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picked<'a> {
    pub(crate) version: Option<&'a RegistryVersion>,
    pub(crate) too_new: Option<SkippedVersion>,
    pub(crate) unsupported: Option<SkippedVersion>,
}

impl Picked<'_> {
    /// Why no version was picked: a newer OTTY is needed when one would
    /// run a version, else the version was built for an earlier contract,
    /// else no version is offered at all.
    pub(crate) fn no_version_error(&self) -> InstallError {
        self.too_new
            .as_ref()
            .or(self.unsupported.as_ref())
            .map_or(InstallError::NoVersion, SkippedVersion::error)
    }
}

/// The newest version of `plugin` this OTTY can install, newer than
/// `newer_than` when it is given. A pre-release, a yanked or a blocked
/// version is never picked; one that exports a contract, or a version of
/// one, this OTTY does not support is skipped, and the newest of those is
/// named by why: too new, or unsupported.
pub(crate) fn pick_version<'a>(
    plugin: &'a RegistryPlugin,
    newer_than: Option<&PluginVersion>,
) -> Picked<'a> {
    // The catalog keeps the versions newest first; a catalog written by
    // hand may not.
    let mut versions: Vec<&RegistryVersion> =
        plugin.versions().iter().collect();
    versions.sort_by(|left, right| right.version().cmp(left.version()));

    let mut too_new = None;
    let mut unsupported = None;
    for version in versions {
        let number = version.version();
        if newer_than.is_some_and(|installed| number <= installed.semver()) {
            break;
        }
        let is_offered = number.pre.is_empty()
            && version.yanked().is_none()
            && version.blocked().is_none();
        if !is_offered {
            continue;
        }

        if let Some(skipped) = contract_mismatch(version) {
            match skipped.reason() {
                SkipReason::NeedsNewerOtty => too_new.get_or_insert(skipped),
                SkipReason::Unsupported { .. } => {
                    unsupported.get_or_insert(skipped)
                },
            };
            continue;
        }

        return Picked {
            version: Some(version),
            too_new,
            unsupported,
        };
    }

    Picked {
        version: None,
        too_new,
        unsupported,
    }
}

/// `version` skipped for the contract that keeps this OTTY from running
/// it, of all the contracts it exports that do not fit. An earlier
/// version of a contract than the one this OTTY supports wins over a
/// later one or a contract with no name here, whichever contract sorts
/// first: a newer OTTY alone would not run the release, so it must not be
/// told to need one. A version the catalog writes in a form this OTTY
/// does not read is such an earlier one when it is the old form
/// `0.<minor>` of a known contract, such as `agents.agent 0.1` of a
/// catalog written before v1, the rule the registry's index leaves a
/// release out by; any other form, such as `v1.2`, and any version of a
/// contract with no name here needs a newer OTTY. `None` when every
/// contract fits.
fn contract_mismatch(version: &RegistryVersion) -> Option<SkippedVersion> {
    let number = version.version().to_string();

    let read = version
        .contracts()
        .iter()
        .filter(|(key, contract_version)| {
            !known_contract(key)
                .is_some_and(|contract| contract_version.is_known(contract))
        })
        .map(|(key, contract_version)| {
            let reason = skip_reason(key, *contract_version);
            SkippedVersion::new(&number, key, *contract_version, reason)
        });
    let unreadable =
        version.unreadable_contracts().iter().map(|(key, written)| {
            let reason = unreadable_reason(key, written);
            SkippedVersion::unreadable(&number, key, written, reason)
        });
    let mismatches: Vec<SkippedVersion> = read.chain(unreadable).collect();

    let earlier = mismatches.iter().find(|skipped| {
        matches!(skipped.reason(), SkipReason::Unsupported { .. })
    });
    earlier.or(mismatches.first()).cloned()
}

/// Why a version that exports the contract `key` at `written`, a text
/// that is no version name, is skipped: the old form `0.<minor>` of
/// a known contract came before the supported version; any other text
/// needs a newer OTTY.
fn unreadable_reason(key: &str, written: &str) -> SkipReason {
    match known_contract(key) {
        Some(contract) if ContractVersion::is_old_form(written) => {
            SkipReason::Unsupported {
                supported: contract.supported_version(),
            }
        },
        _ => SkipReason::NeedsNewerOtty,
    }
}

/// The contract this OTTY knows by the key `key`.
fn known_contract(key: &str) -> Option<Contract> {
    Contract::ALL
        .into_iter()
        .find(|contract| contract.key() == key)
}

/// Why a version that exports the contract `key` at `version` is skipped:
/// a contract this OTTY has no name for, or a version after the one it
/// supports, needs a newer OTTY; a version before it is unsupported.
fn skip_reason(key: &str, version: ContractVersion) -> SkipReason {
    let Some(contract) = known_contract(key) else {
        return SkipReason::NeedsNewerOtty;
    };

    let supported = contract.supported_version();
    match version > supported {
        true => SkipReason::NeedsNewerOtty,
        false => SkipReason::Unsupported { supported },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use otty_plugin_registry::Registry;
    use otty_plugin_types::InstallError;

    use super::*;

    /// The contracts the example plugin exports: all known.
    fn known() -> BTreeMap<String, ContractVersion> {
        BTreeMap::from([
            ("agents.agent".to_string(), ContractVersion::stable(1)),
            ("agents.provider".to_string(), ContractVersion::stable(1)),
        ])
    }

    fn version(number: &str) -> RegistryVersion {
        let number = PluginVersion::parse(number).expect("a version");

        RegistryVersion::new(
            number.semver(),
            "c0ffee",
            known(),
            BTreeMap::new(),
        )
    }

    /// The stable version `number` whose `.wasm` exports the agent contract
    /// at `agent`, as the catalog lists it.
    fn version_with_agent(
        number: &str,
        agent: ContractVersion,
    ) -> RegistryVersion {
        let number = PluginVersion::parse(number).expect("a version");
        let mut contracts = known();
        contracts.insert("agents.agent".to_string(), agent);

        RegistryVersion::new(
            number.semver(),
            "c0ffee",
            contracts,
            BTreeMap::new(),
        )
    }

    fn plugin(versions: Vec<RegistryVersion>) -> RegistryPlugin {
        RegistryPlugin::new(
            "Example",
            "An example.",
            "https://github.com/someone/example",
            false,
            versions,
        )
    }

    fn picked(
        plugin: &RegistryPlugin,
        newer_than: Option<&str>,
    ) -> Option<String> {
        let newer_than = newer_than
            .map(|text| PluginVersion::parse(text).expect("a version"));

        pick_version(plugin, newer_than.as_ref())
            .version
            .map(|version| version.version().to_string())
    }

    #[test]
    fn the_newest_runnable_version_is_picked() {
        let plugin =
            plugin(vec![version("0.1.0"), version("0.3.0"), version("0.2.0")]);

        assert_eq!(picked(&plugin, None), Some("0.3.0".to_string()));
    }

    #[test]
    fn yanked_and_blocked_versions_are_skipped() {
        let plugin = plugin(vec![
            version("0.1.0"),
            version("0.2.0").with_marks(None, Some("steals keys")),
            version("0.3.0").with_marks(Some("counts wrong"), None),
        ]);

        assert_eq!(picked(&plugin, None), Some("0.1.0".to_string()));
    }

    #[test]
    fn pre_releases_are_not_offered() {
        let plugin = plugin(vec![version("0.1.0"), version("0.2.0-beta.1")]);

        assert_eq!(picked(&plugin, None), Some("0.1.0".to_string()));
    }

    /// A newer contract version, or a contract this OTTY has no name for,
    /// needs a newer OTTY: the version is skipped and the newest of those
    /// is named, with its contract.
    #[test]
    fn a_version_with_an_unknown_contract_is_skipped_and_named() {
        let mut newer_agent = known();
        newer_agent
            .insert("agents.agent".to_string(), ContractVersion::stable(2));
        let mut new_contract = known();
        new_contract
            .insert("terminal.block".to_string(), ContractVersion::stable(1));
        let number = |text| PluginVersion::parse(text).expect("a version");
        let plugin = plugin(vec![
            version("0.1.0"),
            RegistryVersion::new(
                number("0.2.0").semver(),
                "c0ffee",
                new_contract,
                BTreeMap::new(),
            ),
            RegistryVersion::new(
                number("0.3.0").semver(),
                "c0ffee",
                newer_agent,
                BTreeMap::new(),
            ),
        ]);

        let picked = pick_version(&plugin, None);

        assert_eq!(
            picked.version.map(|version| version.version().to_string()),
            Some("0.1.0".to_string())
        );
        let skipped = picked.too_new.expect("skipped");
        assert_eq!(skipped.version(), "0.3.0");
        assert_eq!(
            skipped.error().to_string(),
            "Needs a newer OTTY (agents.agent contract v2)"
        );
    }

    /// The review of PR #147: a stable release built for a contract
    /// version before the one this OTTY supports is unsupported, never
    /// "Needs a newer OTTY", and it names both versions.
    #[test]
    fn a_release_of_an_earlier_contract_is_unsupported_and_not_too_new() {
        let plugin = plugin(vec![version_with_agent(
            "0.2.0",
            ContractVersion::beta(1, 1),
        )]);

        let picked = pick_version(&plugin, None);

        assert_eq!(picked.version, None);
        assert_eq!(picked.too_new, None);
        assert_eq!(
            picked.no_version_error().to_string(),
            "Built for the agents.agent contract v1beta1, but this OTTY \
             supports agents.agent v1 only"
        );
    }

    /// The order of contract versions on a v1 OTTY: an alpha or a beta
    /// of v1 is earlier and unsupported, v1 is picked, and an alpha of v2
    /// or v2 is later and needs a newer OTTY.
    #[test]
    fn contract_versions_are_told_apart_by_their_order() {
        let cases = [
            (ContractVersion::alpha(1, 1), "unsupported"),
            (ContractVersion::beta(1, 1), "unsupported"),
            (ContractVersion::stable(1), "picked"),
            (ContractVersion::alpha(2, 1), "too new"),
            (ContractVersion::stable(2), "too new"),
        ];

        for (agent, expected) in cases {
            let plugin = plugin(vec![version_with_agent("0.2.0", agent)]);

            let picked = pick_version(&plugin, None);

            let found =
                match (&picked.version, &picked.too_new, &picked.unsupported) {
                    (Some(_), None, None) => "picked",
                    (None, Some(_), None) => "too new",
                    (None, None, Some(_)) => "unsupported",
                    _ => "mixed",
                };
            assert_eq!(found, expected, "{agent}");
        }
    }

    /// A newer release built for an old beta contract is skipped, and a
    /// lower release built for v1 is still picked, with no notice that a
    /// newer OTTY is needed.
    #[test]
    fn a_newer_release_of_an_old_beta_contract_leaves_the_v1_release_picked() {
        let plugin = plugin(vec![
            version("0.2.0"),
            version_with_agent("0.3.0", ContractVersion::beta(1, 1)),
        ]);

        let picked = pick_version(&plugin, None);

        assert_eq!(
            picked.version.map(|version| version.version().to_string()),
            Some("0.2.0".to_string())
        );
        assert_eq!(picked.too_new, None);
        assert_eq!(
            picked
                .unsupported
                .map(|skipped| skipped.version().to_string()),
            Some("0.3.0".to_string())
        );
    }

    /// The stable version `number` whose `.wasm` exports the agent
    /// contract at `agent` and the provider contract at `provider`.
    fn version_with(
        number: &str,
        agent: ContractVersion,
        provider: ContractVersion,
    ) -> RegistryVersion {
        let number = PluginVersion::parse(number).expect("a version");
        let contracts = BTreeMap::from([
            ("agents.agent".to_string(), agent),
            ("agents.provider".to_string(), provider),
        ]);

        RegistryVersion::new(
            number.semver(),
            "c0ffee",
            contracts,
            BTreeMap::new(),
        )
    }

    /// A beta of v1 for one contract and v2 for the other, in both
    /// orders, as two releases that differ only by which contract is which.
    fn beta_and_v2_both_ways() -> [(ContractVersion, ContractVersion); 2] {
        let beta = ContractVersion::beta(1, 1);
        let v2 = ContractVersion::stable(2);

        [(beta, v2), (v2, beta)]
    }

    /// The review of PR #147: of one release's contracts, an earlier one
    /// wins over a later one, whichever contract sorts first: the release
    /// is unsupported, and no notice asks for a newer OTTY.
    #[test]
    fn an_earlier_contract_wins_over_a_later_one_in_one_release() {
        for (agent, provider) in beta_and_v2_both_ways() {
            let plugin = plugin(vec![version_with("0.2.0", agent, provider)]);

            let picked = pick_version(&plugin, None);

            assert_eq!(picked.version, None, "{agent} {provider}");
            assert_eq!(picked.too_new, None, "{agent} {provider}");
            assert!(
                matches!(
                    picked.no_version_error(),
                    InstallError::UnsupportedContractVersion { ref version, .. }
                        if version == "v1beta1"
                ),
                "{agent} {provider}: {:?}",
                picked.no_version_error()
            );
        }
    }

    /// A release with an earlier and a later contract is skipped in
    /// either order, and an older release built for v1 is still picked.
    #[test]
    fn past_a_release_of_both_mismatches_the_v1_release_is_picked() {
        for (agent, provider) in beta_and_v2_both_ways() {
            let plugin = plugin(vec![
                version("0.2.0"),
                version_with("0.3.0", agent, provider),
            ]);

            let picked = pick_version(&plugin, None);

            assert_eq!(
                picked.version.map(|version| version.version().to_string()),
                Some("0.2.0".to_string()),
                "{agent} {provider}"
            );
            assert_eq!(picked.too_new, None, "{agent} {provider}");
            assert_eq!(
                picked
                    .unsupported
                    .map(|skipped| skipped.version().to_string()),
                Some("0.3.0".to_string()),
                "{agent} {provider}"
            );
        }
    }

    /// The plugin `example` of a catalog whose versions are `versions`,
    /// written as JSON.
    fn plugin_of_catalog(versions: &str) -> RegistryPlugin {
        let text = format!(
            r#"{{
              "download": "https://example.com/download",
              "plugins": {{
                "example": {{
                  "name": "Example",
                  "description": "An example.",
                  "repository": "https://github.com/someone/example",
                  "official": false,
                  "versions": [{versions}]
                }}
              }}
            }}"#
        );
        let registry = Registry::parse(&text).expect("a catalog");

        registry.plugins()["example"].clone()
    }

    /// The version `number` of a catalog whose agent contract is written
    /// `agent`.
    fn written_version(number: &str, agent: &str) -> String {
        format!(
            r#"{{
              "version": "{number}",
              "contracts": {{
                "agents.agent": "{agent}",
                "agents.provider": "v1"
              }},
              "commit": "c0ffee",
              "files": {{}}
            }}"#
        )
    }

    /// The review of PR #147: a release whose contract version is written
    /// in a form this OTTY does not read, such as `0.1` of a catalog
    /// written before v1, is skipped as unsupported, and the release of v1
    /// is picked.
    #[test]
    fn a_release_of_a_contract_version_of_another_form_is_unsupported() {
        let plugin = plugin_of_catalog(&format!(
            "{}, {}",
            written_version("0.3.0", "0.1"),
            written_version("0.2.0", "v1")
        ));

        let picked = pick_version(&plugin, None);

        assert_eq!(
            picked.version.map(|version| version.version().to_string()),
            Some("0.2.0".to_string())
        );
        assert_eq!(picked.too_new, None);
        assert_eq!(
            picked
                .unsupported
                .map(|skipped| skipped.version().to_string()),
            Some("0.3.0".to_string())
        );
    }

    /// With no other release, the reason names the text as the catalog
    /// wrote it and the version this OTTY supports.
    #[test]
    fn a_contract_version_of_another_form_is_named_as_written() {
        let plugin = plugin_of_catalog(&written_version("0.3.0", "0.1"));

        let picked = pick_version(&plugin, None);

        assert_eq!(picked.version, None);
        assert_eq!(
            picked.no_version_error(),
            InstallError::UnsupportedContractVersion {
                contract: "agents.agent".to_string(),
                version: "0.1".to_string(),
                supported: ContractVersion::stable(1),
            }
        );
    }

    /// The review of PR #147: a version of a known contract written in a
    /// form that is not the old one, such as `v1.2`, or any version of a
    /// contract with no name here, needs a newer OTTY, named as written.
    #[test]
    fn a_version_of_a_new_form_or_an_unknown_contract_needs_a_newer_otty() {
        let unknown = r#"{
              "version": "0.3.0",
              "contracts": {
                "agents.agent": "v1",
                "terminal.block": "0.1"
              },
              "commit": "c0ffee",
              "files": {}
            }"#
        .to_string();
        for (versions, contract, written) in [
            (written_version("0.3.0", "v1.2"), "agents.agent", "v1.2"),
            (written_version("0.3.0", "2.0"), "agents.agent", "2.0"),
            (written_version("0.3.0", "10.20"), "agents.agent", "10.20"),
            (unknown, "terminal.block", "0.1"),
        ] {
            let plugin = plugin_of_catalog(&versions);

            let picked = pick_version(&plugin, None);

            assert_eq!(picked.unsupported, None, "{written}");
            assert_eq!(
                picked.no_version_error(),
                InstallError::NeedsNewerOtty {
                    contract: contract.to_string(),
                    version: written.to_string(),
                },
                "{written}"
            );
        }
    }

    /// An earlier contract still wins over one of a new form in the same
    /// release.
    #[test]
    fn an_earlier_contract_wins_over_one_of_a_new_form() {
        let plugin = plugin_of_catalog(
            r#"{
              "version": "0.3.0",
              "contracts": {
                "agents.agent": "v2.0",
                "agents.provider": "v1beta1"
              },
              "commit": "c0ffee",
              "files": {}
            }"#,
        );

        let picked = pick_version(&plugin, None);

        assert_eq!(picked.too_new, None);
        assert!(matches!(
            picked.no_version_error(),
            InstallError::UnsupportedContractVersion { ref version, .. }
                if version == "v1beta1"
        ));
    }

    /// An update looks only at versions newer than the installed one.
    #[test]
    fn an_update_picks_only_a_newer_version() {
        let plugin = plugin(vec![
            version("0.1.0"),
            version("0.2.0"),
            version("0.3.0").with_marks(Some("counts wrong"), None),
        ]);

        assert_eq!(picked(&plugin, Some("0.1.0")), Some("0.2.0".to_string()));
        assert_eq!(picked(&plugin, Some("0.2.0")), None);
        assert_eq!(picked(&plugin, Some("0.3.0")), None);
    }

    #[test]
    fn a_plugin_with_no_runnable_version_has_none_picked() {
        let plugin =
            plugin(vec![version("0.1.0").with_marks(None, Some("harm"))]);

        let picked = pick_version(&plugin, None);

        assert_eq!(
            picked,
            Picked {
                version: None,
                too_new: None,
                unsupported: None,
            }
        );
        assert_eq!(picked.no_version_error(), InstallError::NoVersion);
    }
}
