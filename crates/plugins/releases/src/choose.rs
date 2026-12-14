//! Which version of the catalog to install (issue 10 of spec
//! 2026-11-27-plugins-on-trust): the newest one that is not a pre-release,
//! not yanked, not blocked, and whose contracts this OTTY all supports. The
//! catalog lists the contracts of every version, so nothing is downloaded
//! to choose. A version skipped for its contracts needs a newer OTTY, or
//! was built for an earlier contract version, by the order of contract
//! versions (ADR 0002, point 4).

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

        if let Some((contract, contract_version)) = unknown_contract(version) {
            let reason = skip_reason(contract, contract_version);
            let skipped = SkippedVersion::new(
                &number.to_string(),
                contract,
                contract_version,
                reason,
            );
            match reason {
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

/// The first contract `version` exports that this OTTY does not know, by
/// its key, or in that version.
fn unknown_contract(
    version: &RegistryVersion,
) -> Option<(&str, ContractVersion)> {
    version
        .contracts()
        .iter()
        .find(|(key, contract_version)| {
            let known = Contract::ALL
                .into_iter()
                .find(|contract| contract.key() == key.as_str());

            !known.is_some_and(|contract| contract_version.is_known(contract))
        })
        .map(|(key, contract_version)| (key.as_str(), *contract_version))
}

/// Why a version that exports the contract `key` at `version` is skipped:
/// a contract this OTTY has no name for, or a version after the one it
/// supports, needs a newer OTTY; a version before it is unsupported.
fn skip_reason(key: &str, version: ContractVersion) -> SkipReason {
    let known = Contract::ALL
        .into_iter()
        .find(|contract| contract.key() == key);
    let Some(contract) = known else {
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
