//! One installed plugin as the installer records it (spec
//! 2026-11-19-agent-plugins, "Install and update flow", step 6): from
//! where, with which file hashes, and which parts are on. The state store
//! of the app keeps it as rows; this is its record.

use std::collections::BTreeMap;

use otty_plugin_manifest::{Manifest, PartKind, PartRef, PluginVersion};

use crate::source::{Source, Trust};

/// The SHA-256 (lowercase hex) of each file of one release, by file name.
pub type FileHashes = BTreeMap<String, String>;

/// One installed plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPlugin {
    id: String,
    name: String,
    source: Source,
    version: PluginVersion,
    tag: String,
    wasm: String,
    hashes: BTreeMap<String, FileHashes>,
    parts: Vec<InstalledPart>,
}

impl InstalledPlugin {
    /// The plugin id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The plugin's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the plugin came from and updates from.
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// The installed version.
    pub fn version(&self) -> &PluginVersion {
        &self.version
    }

    /// The release tag of the registry of the installed version, such as
    /// `example-v0.1.0`, or the version itself for a local plugin.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The file name of the plugin's `.wasm`.
    pub fn wasm(&self) -> &str {
        &self.wasm
    }

    /// The SHA-256 of each file, per release tag OTTY installed.
    pub fn hashes(&self) -> &BTreeMap<String, FileHashes> {
        &self.hashes
    }

    /// The parts, as the installed manifest lists them.
    pub fn parts(&self) -> &[InstalledPart] {
        &self.parts
    }

    /// The part `part`, if the plugin has it.
    pub fn part(&self, part: &PartRef) -> Option<&InstalledPart> {
        self.parts.iter().find(|installed| installed.part() == part)
    }

    /// "Official", "Community" or "Local".
    pub fn trust(&self) -> Trust {
        self.source.trust()
    }

    /// The SHA-256 of the installed `.wasm`.
    pub fn wasm_sha256(&self) -> Option<&str> {
        self.recorded_hash(&self.tag, &self.wasm)
    }

    /// The SHA-256 recorded for the file `file` of the release tag `tag`;
    /// `None` when OTTY recorded none for it.
    pub fn recorded_hash(&self, tag: &str, file: &str) -> Option<&str> {
        self.hashes
            .get(tag)
            .and_then(|hashes| hashes.get(file))
            .map(String::as_str)
    }

    /// The plugin of `manifest` installed from `source` at the release tag
    /// `tag`, or at its version for a local plugin, every part on. No
    /// file hash is recorded yet.
    pub fn new(manifest: &Manifest, source: Source, tag: &str) -> Self {
        let plugin = manifest.plugin();

        Self {
            id: plugin.id().to_string(),
            name: plugin.name().to_string(),
            source,
            version: plugin.version().clone(),
            tag: tag.to_string(),
            wasm: plugin.wasm().to_string(),
            hashes: BTreeMap::new(),
            parts: parts_of(manifest),
        }
    }

    /// The plugin as a store kept it, every value as it was saved: the
    /// state store of the app builds it again from its rows.
    ///
    /// ```
    /// use std::collections::BTreeMap;
    ///
    /// use otty_plugin_manifest::{PartKind, PluginVersion};
    /// use otty_plugin_types::{InstalledPart, InstalledPlugin, Source};
    ///
    /// let version = PluginVersion::parse("0.1.0").expect("a version");
    /// let part =
    ///     InstalledPart::new(PartKind::Agent, "example-agent", true, Vec::new());
    ///
    /// let plugin = InstalledPlugin::from_saved(
    ///     "example",
    ///     "Example",
    ///     Source::Registry {
    ///         repository: "https://github.com/someone/example".into(),
    ///     },
    ///     version,
    ///     "example-v0.1.0",
    ///     "example.wasm",
    ///     BTreeMap::new(),
    ///     vec![part],
    /// );
    ///
    /// assert_eq!(plugin.parts().len(), 1);
    /// ```
    pub fn from_saved(
        id: &str,
        name: &str,
        source: Source,
        version: PluginVersion,
        tag: &str,
        wasm: &str,
        hashes: BTreeMap<String, FileHashes>,
        parts: Vec<InstalledPart>,
    ) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            source,
            version,
            tag: tag.to_string(),
            wasm: wasm.to_string(),
            hashes,
            parts,
        }
    }

    /// Records `hashes`, the SHA-256 of each file of the release tag
    /// `tag`, in place of those recorded for it before.
    pub fn record_hashes(&mut self, tag: &str, hashes: FileHashes) {
        self.hashes.insert(tag.to_string(), hashes);
    }

    /// Turns the part `part` on or off; nothing happens when the plugin
    /// has no such part.
    pub fn set_part_on(&mut self, part: &PartRef, on: bool) {
        if let Some(installed) = self
            .parts
            .iter_mut()
            .find(|installed| installed.part() == part)
        {
            installed.on = on;
        }
    }

    /// Switches the record to the version of `manifest` at the release
    /// tag `tag`, whose files have `hashes`, as an update or a reload
    /// does. Parts keep their on or off state; a new part is on. The
    /// hashes of the other tags stay.
    pub fn switch_to(
        &mut self,
        manifest: &Manifest,
        tag: &str,
        hashes: FileHashes,
    ) {
        let plugin = manifest.plugin();
        let mut parts = parts_of(manifest);
        for part in &mut parts {
            if let Some(old_part) = self.part(part.part()) {
                part.on = old_part.is_on();
            }
        }

        self.name = plugin.name().to_string();
        self.version = plugin.version().clone();
        self.tag = tag.to_string();
        self.wasm = plugin.wasm().to_string();
        self.record_hashes(tag, hashes);
        self.parts = parts;
    }
}

/// One part of an installed plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPart {
    part: PartRef,
    on: bool,
    hosts: Vec<String>,
}

impl InstalledPart {
    /// The part's kind and id.
    pub fn part(&self) -> &PartRef {
        &self.part
    }

    /// Whether the part is on: only parts that are on fill the registry.
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The hosts a provider part serves.
    pub fn hosts(&self) -> &[String] {
        &self.hosts
    }

    /// The part `id` of `kind`, on or off, serving `hosts`, as a store
    /// kept it.
    ///
    /// ```
    /// use otty_plugin_manifest::{PartKind, PartRef};
    /// use otty_plugin_types::InstalledPart;
    ///
    /// let part = InstalledPart::new(
    ///     PartKind::Provider,
    ///     "example-cloud",
    ///     false,
    ///     vec![String::from("example.com")],
    /// );
    ///
    /// assert_eq!(part.part(), &PartRef::provider("example-cloud"));
    /// assert!(!part.is_on());
    /// ```
    pub fn new(kind: PartKind, id: &str, on: bool, hosts: Vec<String>) -> Self {
        let part = match kind {
            PartKind::Agent => PartRef::agent(id),
            PartKind::Provider => PartRef::provider(id),
        };

        Self { part, on, hosts }
    }
}

/// The parts of `manifest` as installed records: all on.
fn parts_of(manifest: &Manifest) -> Vec<InstalledPart> {
    manifest
        .parts()
        .into_iter()
        .map(|part| {
            let hosts = match part.kind() {
                PartKind::Provider => manifest
                    .providers()
                    .iter()
                    .find(|provider| provider.id() == part.id())
                    .map(|provider| provider.hosts().to_vec())
                    .unwrap_or_default(),
                PartKind::Agent => Vec::new(),
            };

            InstalledPart {
                part,
                on: true,
                hosts,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hashes(pairs: &[(&str, &str)]) -> FileHashes {
        pairs
            .iter()
            .map(|(file, hash)| (file.to_string(), hash.to_string()))
            .collect()
    }

    fn plugin() -> InstalledPlugin {
        let version = PluginVersion::parse("0.2.0").expect("a version");
        let recorded = BTreeMap::from([
            (
                "v0.1.0".to_string(),
                hashes(&[("example.wasm", "old-wasm")]),
            ),
            (
                "v0.2.0".to_string(),
                hashes(&[("example.wasm", "new-wasm"), ("icon.svg", "icon")]),
            ),
        ]);

        InstalledPlugin::from_saved(
            "example",
            "Example",
            Source::Registry {
                repository: "https://github.com/someone/example".into(),
            },
            version,
            "v0.2.0",
            "example.wasm",
            recorded,
            Vec::new(),
        )
    }

    #[test]
    fn the_hash_of_a_file_is_the_one_recorded_for_its_tag() {
        let plugin = plugin();

        assert_eq!(
            plugin.recorded_hash("v0.1.0", "example.wasm"),
            Some("old-wasm")
        );
        assert_eq!(plugin.recorded_hash("v0.2.0", "icon.svg"), Some("icon"));
        assert_eq!(plugin.recorded_hash("v0.1.0", "icon.svg"), None);
        assert_eq!(plugin.recorded_hash("v0.3.0", "example.wasm"), None);
    }

    #[test]
    fn the_wasm_hash_is_the_one_of_the_installed_tag() {
        assert_eq!(plugin().wasm_sha256(), Some("new-wasm"));
    }
}
