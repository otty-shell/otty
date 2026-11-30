//! One installed plugin as `plugins.json` records it (spec
//! 2026-11-19-agent-plugins, "Install and update flow", step 6): from
//! where, with which file hashes, and which parts are on. The installer
//! reads and writes the file; this is its record.

use std::collections::BTreeMap;

use otty_plugin_manifest::{Manifest, PartKind, PartRef, PluginVersion};
use serde::{Deserialize, Serialize};

use crate::source::{Source, Trust};

/// The SHA-256 (lowercase hex) of each file of one release, by file name.
pub type FileHashes = BTreeMap<String, String>;

/// One installed plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPlugin {
    id: String,
    name: String,
    source: Source,
    #[serde(with = "version_text")]
    version: PluginVersion,
    tag: String,
    wasm: String,
    #[serde(default)]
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

    /// The release tag of the installed version, or the version itself
    /// for a local plugin.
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
        self.parts
            .iter()
            .find(|installed| installed.part() == *part)
    }

    /// "Official", "Community" or "Local".
    pub fn trust(&self) -> Trust {
        self.source.trust()
    }

    /// The SHA-256 of the installed `.wasm`.
    pub fn wasm_sha256(&self) -> Option<&str> {
        self.hashes
            .get(&self.tag)
            .and_then(|hashes| hashes.get(&self.wasm))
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
    ///     Source::Release {
    ///         url: "https://github.com/someone/example".into(),
    ///     },
    ///     version,
    ///     "v0.1.0",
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
            .find(|installed| installed.part() == *part)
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
            if let Some(old_part) = self.part(&part.part()) {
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledPart {
    #[serde(with = "kind_key")]
    kind: PartKind,
    id: String,
    on: bool,
    #[serde(default)]
    hosts: Vec<String>,
}

impl InstalledPart {
    /// The part's kind and id.
    pub fn part(&self) -> PartRef {
        match self.kind {
            PartKind::Agent => PartRef::agent(&self.id),
            PartKind::Provider => PartRef::provider(&self.id),
        }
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
    /// assert_eq!(part.part(), PartRef::provider("example-cloud"));
    /// assert!(!part.is_on());
    /// ```
    pub fn new(kind: PartKind, id: &str, on: bool, hosts: Vec<String>) -> Self {
        Self {
            kind,
            id: id.to_string(),
            on,
            hosts,
        }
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
                kind: part.kind(),
                id: part.id().to_string(),
                on: true,
                hosts,
            }
        })
        .collect()
}

/// A [`PluginVersion`] as its text in JSON.
mod version_text {
    use otty_plugin_manifest::PluginVersion;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        version: &PluginVersion,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&version.to_string())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<PluginVersion, D::Error> {
        let text = String::deserialize(deserializer)?;

        PluginVersion::parse(&text).ok_or_else(|| {
            serde::de::Error::custom(format!("`{text}` is not a version"))
        })
    }
}

/// A [`PartKind`] as its manifest key in JSON, `agents.agent` or
/// `agents.provider`.
mod kind_key {
    use otty_plugin_manifest::PartKind;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        kind: &PartKind,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(kind.key())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<PartKind, D::Error> {
        let text = String::deserialize(deserializer)?;

        PartKind::from_key(&text).ok_or_else(|| {
            serde::de::Error::custom(format!("`{text}` is not a part kind"))
        })
    }
}
