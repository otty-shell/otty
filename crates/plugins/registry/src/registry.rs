//! The format of `registry.json`, the catalog OTTY reads (issue 03 of
//! spec 2026-11-27-plugins-on-trust): where the files are, and every
//! plugin with its versions, the contracts each `.wasm` exports and the
//! SHA-256 of each file. The registry's tool writes it and OTTY reads it
//! with these types.
//!
//! A contract is kept by its key, such as `agents.agent`, not as a
//! [`Contract`](otty_plugin_manifest::Contract): a newer registry may list
//! a contract this OTTY does not know, and OTTY must still read the
//! catalog and leave that version out. For the same reason a field this
//! OTTY does not know is left out, not refused, and a contract version
//! written in a form OTTY does not read, such as `0.1` of a catalog
//! written before v1, is kept as written: only that version is left out.

use std::collections::BTreeMap;

use otty_plugin_manifest::ContractVersion;
use semver::Version;
use serde::{Deserialize, Serialize};

/// The catalog of the registry, `registry.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    download: String,
    plugins: BTreeMap<String, RegistryPlugin>,
}

impl Registry {
    /// The address the release folders are under, such as
    /// `https://github.com/otty-shell/plugins/releases/download`.
    pub fn download(&self) -> &str {
        &self.download
    }

    /// Every plugin, by id.
    pub fn plugins(&self) -> &BTreeMap<String, RegistryPlugin> {
        &self.plugins
    }

    /// The catalog of `plugins`, by id, whose files are under `download`.
    pub fn new(
        download: &str,
        plugins: BTreeMap<String, RegistryPlugin>,
    ) -> Self {
        Self {
            download: download.trim_end_matches('/').to_string(),
            plugins,
        }
    }

    /// The address of the file `name` of the version `version` of the
    /// plugin `id`: `{download}/{id}-v{version}/{name}`.
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use otty_plugin_registry::Registry;
    /// use semver::Version;
    ///
    /// let registry = Registry::new(
    ///     "https://github.com/otty-shell/plugins/releases/download",
    ///     BTreeMap::new(),
    /// );
    ///
    /// assert_eq!(
    ///     registry.file_url("anthropic", &Version::new(0, 2, 1), "anthropic.wasm"),
    ///     "https://github.com/otty-shell/plugins/releases/download/anthropic-v0.2.1/anthropic.wasm"
    /// );
    /// ```
    pub fn file_url(&self, id: &str, version: &Version, name: &str) -> String {
        let download = &self.download;
        let tag = release_tag(id, version);

        format!("{download}/{tag}/{name}")
    }

    /// The catalog in the text of `registry.json`.
    pub fn parse(text: &str) -> Result<Self, RegistryError> {
        serde_json::from_str(text).map_err(RegistryError::Read)
    }

    /// The text of `registry.json`: pretty-printed, with the plugins, the
    /// contracts and the files ordered by name, the versions newest first
    /// as they are kept, and a newline at the end.
    pub fn to_json(&self) -> Result<String, RegistryError> {
        let mut text =
            serde_json::to_string_pretty(self).map_err(RegistryError::Write)?;
        text.push('\n');

        Ok(text)
    }
}

/// One plugin of the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistryPlugin {
    name: String,
    description: String,
    repository: String,
    official: bool,
    versions: Vec<RegistryVersion>,
}

impl RegistryPlugin {
    /// The name the catalog shows.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The description the catalog shows.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The GitHub repository, `https://github.com/<owner>/<repo>`.
    pub fn repository(&self) -> &str {
        &self.repository
    }

    /// Whether the repository is under the OTTY team's organization.
    pub fn is_official(&self) -> bool {
        self.official
    }

    /// The released versions, newest first.
    pub fn versions(&self) -> &[RegistryVersion] {
        &self.versions
    }

    /// The plugin with `versions`, which are ordered newest first here.
    pub fn new(
        name: &str,
        description: &str,
        repository: &str,
        official: bool,
        mut versions: Vec<RegistryVersion>,
    ) -> Self {
        versions.sort_by(|left, right| right.version.cmp(&left.version));

        Self {
            name: name.to_string(),
            description: description.to_string(),
            repository: repository.to_string(),
            official,
            versions,
        }
    }
}

/// One released version of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistryVersion {
    version: Version,
    #[serde(with = "contract_versions")]
    contracts: Contracts,
    commit: String,
    files: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    yanked: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blocked: Option<String>,
}

impl RegistryVersion {
    /// The plugin version.
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The contracts the `.wasm` exports, by key such as `agents.agent`,
    /// whose version this OTTY reads.
    pub fn contracts(&self) -> &BTreeMap<String, ContractVersion> {
        &self.contracts.read
    }

    /// The contracts the `.wasm` exports whose version is written in a
    /// form this OTTY does not read, by key, with the text as written,
    /// such as `0.1` of a catalog written before v1. OTTY does not install
    /// such a version.
    ///
    /// ```
    /// use otty_plugin_registry::Registry;
    ///
    /// let registry = Registry::parse(
    ///     r#"{
    ///       "download": "https://example.com",
    ///       "plugins": {
    ///         "example": {
    ///           "name": "Example",
    ///           "description": "An example.",
    ///           "repository": "https://github.com/someone/example",
    ///           "official": false,
    ///           "versions": [{
    ///             "version": "0.1.0",
    ///             "contracts": { "agents.agent": "0.1" },
    ///             "commit": "c0ffee",
    ///             "files": {}
    ///           }]
    ///         }
    ///       }
    ///     }"#,
    /// )
    /// .expect("the catalog is read");
    ///
    /// let version = &registry.plugins()["example"].versions()[0];
    /// assert!(version.contracts().is_empty());
    /// assert_eq!(version.unreadable_contracts()["agents.agent"], "0.1");
    /// ```
    pub fn unreadable_contracts(&self) -> &BTreeMap<String, String> {
        &self.contracts.unreadable
    }

    /// The commit of the plugin's repository the version is built from.
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// The SHA-256 of each file in lowercase hex, by file name.
    pub fn files(&self) -> &BTreeMap<String, String> {
        &self.files
    }

    /// The file name of the icon that stands for the plugin, one of
    /// [`RegistryVersion::files`]: the icon of the first part of its
    /// manifest. `None` for a catalog written before versions named their
    /// icon, and for an icon the version does not list as a file.
    pub fn icon(&self) -> Option<&str> {
        self.icon
            .as_deref()
            .filter(|icon| self.files.contains_key(*icon))
    }

    /// Why the version has a bug and OTTY does not install it.
    pub fn yanked(&self) -> Option<&str> {
        self.yanked.as_deref()
    }

    /// Why the version is harmful and OTTY stops loading it.
    pub fn blocked(&self) -> Option<&str> {
        self.blocked.as_deref()
    }

    /// The version `version` built from `commit`, with the contracts its
    /// `.wasm` exports and the SHA-256 of its files.
    pub fn new(
        version: &Version,
        commit: &str,
        contracts: BTreeMap<String, ContractVersion>,
        files: BTreeMap<String, String>,
    ) -> Self {
        Self {
            version: version.clone(),
            contracts: Contracts {
                read: contracts,
                unreadable: BTreeMap::new(),
            },
            commit: commit.to_string(),
            files,
            icon: None,
            yanked: None,
            blocked: None,
        }
    }

    /// The version with `icon` as the icon that stands for the plugin,
    /// when it is one of its files; with no icon otherwise.
    pub fn with_icon(mut self, icon: Option<&str>) -> Self {
        self.icon = icon
            .filter(|icon| self.files.contains_key(*icon))
            .map(str::to_string);

        self
    }

    /// The version marked yanked and blocked with the reasons given.
    pub fn with_marks(
        mut self,
        yanked: Option<&str>,
        blocked: Option<&str>,
    ) -> Self {
        self.yanked = yanked.map(str::to_string);
        self.blocked = blocked.map(str::to_string);

        self
    }
}

/// The contracts of a version: those whose version this OTTY reads, and
/// those it keeps as written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Contracts {
    read: BTreeMap<String, ContractVersion>,
    unreadable: BTreeMap<String, String>,
}

/// Why `registry.json` can not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    /// The text is not JSON of the catalog's shape.
    #[error("registry.json can not be read: {0}")]
    Read(#[source] serde_json::Error),
    /// The catalog can not be written as JSON.
    #[error("registry.json can not be written: {0}")]
    Write(#[source] serde_json::Error),
}

/// The tag of the release of the version `version` of the plugin `id`,
/// such as `anthropic-v0.2.1`: the name of its release folder.
pub fn release_tag(id: &str, version: &Version) -> String {
    format!("{id}-v{version}")
}

/// The contract versions of a version as JSON: `{ "agents.agent": "v1" }`,
/// one map of the versions OTTY reads and those it keeps as written.
mod contract_versions {
    use std::collections::BTreeMap;

    use otty_plugin_manifest::ContractVersion;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::Contracts;

    pub(super) fn serialize<S: Serializer>(
        contracts: &Contracts,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let read = contracts
            .read
            .iter()
            .map(|(key, version)| (key.as_str(), version.to_string()));
        let unreadable = contracts
            .unreadable
            .iter()
            .map(|(key, text)| (key.as_str(), text.clone()));
        let written: BTreeMap<&str, String> = read.chain(unreadable).collect();

        written.serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Contracts, D::Error> {
        let written = BTreeMap::<String, String>::deserialize(deserializer)?;

        let mut contracts = Contracts {
            read: BTreeMap::new(),
            unreadable: BTreeMap::new(),
        };
        for (key, text) in written {
            match ContractVersion::parse(&text) {
                Some(version) => {
                    contracts.read.insert(key, version);
                },
                None => {
                    contracts.unreadable.insert(key, text);
                },
            }
        }

        Ok(contracts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::COMMIT_A;

    const DOWNLOAD: &str =
        "https://github.com/otty-shell/plugins/releases/download";

    fn anthropic() -> Registry {
        let version = RegistryVersion::new(
            &Version::new(0, 2, 1),
            COMMIT_A,
            BTreeMap::from([
                ("agents.agent".to_string(), ContractVersion::stable(1)),
                ("language".to_string(), ContractVersion::stable(1)),
            ]),
            BTreeMap::from([
                ("anthropic.wasm".to_string(), "cd34".to_string()),
                ("anthropic.svg".to_string(), "ef56".to_string()),
            ]),
        )
        .with_icon(Some("anthropic.svg"));
        let yanked = RegistryVersion::new(
            &Version::new(0, 2, 0),
            COMMIT_A,
            BTreeMap::new(),
            BTreeMap::new(),
        )
        .with_marks(Some("a bug"), None);
        let plugin = RegistryPlugin::new(
            "Anthropic",
            "Claude Code and Anthropic accounts in OTTY.",
            "https://github.com/otty-shell/anthropic-plugin",
            true,
            vec![yanked, version],
        );

        Registry::new(
            &format!("{DOWNLOAD}/"),
            BTreeMap::from([("anthropic".to_string(), plugin)]),
        )
    }

    #[test]
    fn the_catalog_is_written_in_the_shape_of_the_issue() {
        let text = anthropic().to_json().expect("written");

        let expected = format!(
            r#"{{
  "download": "{DOWNLOAD}",
  "plugins": {{
    "anthropic": {{
      "name": "Anthropic",
      "description": "Claude Code and Anthropic accounts in OTTY.",
      "repository": "https://github.com/otty-shell/anthropic-plugin",
      "official": true,
      "versions": [
        {{
          "version": "0.2.1",
          "contracts": {{
            "agents.agent": "v1",
            "language": "v1"
          }},
          "commit": "{COMMIT_A}",
          "files": {{
            "anthropic.svg": "ef56",
            "anthropic.wasm": "cd34"
          }},
          "icon": "anthropic.svg"
        }},
        {{
          "version": "0.2.0",
          "contracts": {{}},
          "commit": "{COMMIT_A}",
          "files": {{}},
          "yanked": "a bug"
        }}
      ]
    }}
  }}
}}
"#
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn the_catalog_reads_back_as_written() {
        let registry = anthropic();
        let text = registry.to_json().expect("written");

        let read = Registry::parse(&text).expect("read");

        assert_eq!(read, registry);
    }

    /// The icon must be one of the version's files: one the version does
    /// not list is left out when written, and not given when read.
    #[test]
    fn an_icon_that_is_not_a_file_of_the_version_is_left_out() {
        let version = anthropic().plugins()["anthropic"].versions()[0].clone();
        let written = version.clone().with_icon(Some("other.svg"));
        let text = anthropic()
            .to_json()
            .expect("written")
            .replace("\"icon\": \"anthropic.svg\"", "\"icon\": \"other.svg\"");

        let read = Registry::parse(&text).expect("read");

        assert_eq!(version.icon(), Some("anthropic.svg"));
        assert_eq!(written.icon(), None);
        assert!(
            !serde_json::to_string(&written)
                .expect("json")
                .contains("icon")
        );
        assert_eq!(read.plugins()["anthropic"].versions()[0].icon(), None);
    }

    /// The catalog published before versions named their icon reads, with
    /// no icon.
    #[test]
    fn a_catalog_with_no_icon_is_read() {
        let text = anthropic()
            .to_json()
            .expect("written")
            .replace(",\n          \"icon\": \"anthropic.svg\"", "");

        let read = Registry::parse(&text).expect("read");

        assert!(!text.contains("\"icon\""));
        assert_eq!(read.plugins()["anthropic"].versions()[0].icon(), None);
    }

    #[test]
    fn a_file_is_under_the_release_folder_of_its_version() {
        let url =
            anthropic().file_url("anthropic", &Version::new(0, 2, 1), "a.svg");

        assert_eq!(url, format!("{DOWNLOAD}/anthropic-v0.2.1/a.svg"));
    }

    /// A newer registry may list a contract this OTTY does not know, or a
    /// field it does not know: the catalog is still read.
    #[test]
    fn an_unknown_contract_or_field_is_still_read() {
        let text = anthropic()
            .to_json()
            .expect("written")
            .replace("\"language\"", "\"terminal.block\"")
            .replace(
                "\"official\": true,",
                "\"official\": true,\n\"stars\": 5,",
            );

        let read = Registry::parse(&text).expect("read");

        let contracts = read.plugins()["anthropic"].versions()[0].contracts();
        assert!(contracts.contains_key("terminal.block"));
    }

    /// The review of PR #147: a contract version this OTTY does not read,
    /// such as `0.1` of a catalog written before v1, is kept as written,
    /// and the rest of the catalog is read.
    #[test]
    fn a_contract_version_of_another_form_is_kept_as_written() {
        let text = anthropic()
            .to_json()
            .expect("written")
            .replace("\"agents.agent\": \"v1\"", "\"agents.agent\": \"0.1\"");

        let read = Registry::parse(&text).expect("read");

        let version = &read.plugins()["anthropic"].versions()[0];
        assert_eq!(
            version.contracts(),
            &BTreeMap::from([(
                "language".to_string(),
                ContractVersion::stable(1)
            )])
        );
        assert_eq!(
            version.unreadable_contracts(),
            &BTreeMap::from([("agents.agent".to_string(), "0.1".to_string())])
        );
        assert_eq!(read.to_json().expect("written"), text);
    }

    #[test]
    fn a_catalog_of_another_shape_is_refused() {
        let missing = anthropic()
            .to_json()
            .expect("written")
            .replace("\"official\": true,", "");
        let bad_version = anthropic()
            .to_json()
            .expect("written")
            .replace("\"0.2.1\"", "\"latest\"");

        for text in [missing, bad_version, "[]".to_string()] {
            let read = Registry::parse(&text);

            assert!(matches!(read, Err(RegistryError::Read(_))), "{text}");
        }
    }
}
