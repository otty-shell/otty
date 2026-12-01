//! Which version of the catalog to install (issue 10 of spec
//! 2026-11-27-plugins-on-trust): the newest one that is not a pre-release,
//! not yanked, not blocked, and whose contracts this OTTY all knows. The
//! catalog lists the contracts of every version, so nothing is downloaded
//! to choose.

use otty_plugin_manifest::{Contract, ContractVersion, PluginVersion};
use otty_plugin_registry::{RegistryPlugin, RegistryVersion};
use otty_plugin_types::SkippedVersion;

/// The version picked, if any, and the newest version skipped because it
/// needs a newer OTTY.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picked<'a> {
    pub(crate) version: Option<&'a RegistryVersion>,
    pub(crate) too_new: Option<SkippedVersion>,
}

/// The newest version of `plugin` this OTTY can install, newer than
/// `newer_than` when it is given. A pre-release, a yanked or a blocked
/// version is never picked; one that exports a contract, or a version of
/// one, this OTTY does not know is skipped and the newest of those is
/// named as too new.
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
            too_new.get_or_insert(SkippedVersion::new(
                &number.to_string(),
                contract,
                contract_version,
            ));
            continue;
        }

        return Picked {
            version: Some(version),
            too_new,
        };
    }

    Picked {
        version: None,
        too_new,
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// The contracts the example plugin exports: all known.
    fn known() -> BTreeMap<String, ContractVersion> {
        BTreeMap::from([
            ("agents.agent".to_string(), ContractVersion::new(0, 1)),
            ("agents.provider".to_string(), ContractVersion::new(0, 1)),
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
            .insert("agents.agent".to_string(), ContractVersion::new(0, 2));
        let mut new_contract = known();
        new_contract
            .insert("terminal.block".to_string(), ContractVersion::new(0, 1));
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
            skipped.needs_newer_otty().to_string(),
            "Needs a newer OTTY (agents.agent contract 0.2)"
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
                too_new: None
            }
        );
    }
}
