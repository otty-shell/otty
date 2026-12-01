//! The catalog of the registry as Plugins mode shows it (ADR 0002, point
//! 2; issue 10 of spec 2026-11-27-plugins-on-trust): the plugins the Add
//! plugin dialog offers, whether the catalog is fresh, what the catalog
//! says of an installed version, and the text OTTY keeps of the last
//! catalog it read. The installer reads `registry.json`; these are plain
//! copies of what the mode needs.

use crate::source::Trust;

/// The plugins of the catalog the Add plugin dialog offers, and whether
/// the catalog could be read.
///
/// ```
/// use otty_plugin_types::{
///     CatalogEntry, CatalogFreshness, CatalogListing, Trust,
/// };
///
/// let listing = CatalogListing::new(
///     vec![CatalogEntry::new(
///         "anthropic",
///         "Anthropic",
///         "Claude Code and Anthropic accounts in OTTY.",
///         Trust::Official,
///     )],
///     CatalogFreshness::NotRefreshed,
/// );
///
/// assert_eq!(listing.entries()[0].id(), "anthropic");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogListing {
    entries: Vec<CatalogEntry>,
    freshness: CatalogFreshness,
}

impl CatalogListing {
    /// The plugins of the catalog, official ones first, then by name.
    pub fn entries(&self) -> &[CatalogEntry] {
        &self.entries
    }

    /// Whether the catalog was read, kept from before, or is missing.
    pub fn freshness(&self) -> CatalogFreshness {
        self.freshness
    }

    /// The catalog of `entries`, as fresh as `freshness` says.
    pub fn new(
        entries: Vec<CatalogEntry>,
        freshness: CatalogFreshness,
    ) -> Self {
        Self { entries, freshness }
    }

    /// No catalog: none was read and none is kept.
    pub fn missing() -> Self {
        Self::new(Vec::new(), CatalogFreshness::Missing)
    }
}

/// How fresh the catalog OTTY shows is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogFreshness {
    /// Read from the registry in the last hour.
    Fresh,
    /// The latest read failed, such as with no network: the catalog read
    /// before is shown.
    NotRefreshed,
    /// No catalog was ever read and none is kept: only a local folder
    /// installs.
    Missing,
}

/// One plugin of the catalog: its id, its name and description from its
/// manifest, whether it is official, and its icon when OTTY has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    id: String,
    name: String,
    description: String,
    trust: Trust,
    icon: Option<Vec<u8>>,
}

impl CatalogEntry {
    /// The plugin id, the one Install asks for.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Its name, such as "Anthropic".
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What it brings, one line from its manifest.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// "Official" for a repository of the OTTY team, else "Community".
    pub fn trust(&self) -> Trust {
        self.trust
    }

    /// The SVG of the icon the registry names for it, downloaded from its
    /// release and checked; `None` when OTTY does not have it, and its
    /// tile shows the first letter of its name.
    pub fn icon(&self) -> Option<&[u8]> {
        self.icon.as_deref()
    }

    /// The plugin `id` named `name`, which `description` describes, of
    /// `trust`, with no icon.
    pub fn new(id: &str, name: &str, description: &str, trust: Trust) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            trust,
            icon: None,
        }
    }

    /// The same plugin with the SVG `icon` as its icon.
    ///
    /// ```
    /// use otty_plugin_types::{CatalogEntry, Trust};
    ///
    /// let entry =
    ///     CatalogEntry::new("kimi", "Kimi", "Kimi in OTTY.", Trust::Community)
    ///         .with_icon(b"<svg/>".to_vec());
    ///
    /// assert_eq!(entry.icon(), Some(b"<svg/>".as_slice()));
    /// ```
    pub fn with_icon(mut self, icon: Vec<u8>) -> Self {
        self.icon = Some(icon);

        self
    }
}

/// What the catalog says of the installed version of a plugin: nothing
/// when it is neither yanked nor blocked, or when the plugin is not in
/// the catalog any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionMark {
    /// The version has a bug: OTTY offers to update it, or to remove it
    /// when nothing newer runs here.
    Yanked {
        /// Why, as the registry says it.
        reason: String,
        /// Whether a newer version this OTTY can run is in the catalog.
        can_update: bool,
    },
    /// The version is harmful: OTTY does not load it and offers to
    /// remove it.
    Blocked {
        /// Why, as the registry says it.
        reason: String,
    },
}

/// The text of the last catalog OTTY read, and when, kept with OTTY's
/// state so the next start knows which versions are blocked even with no
/// network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptCatalog {
    text: String,
    read_at: u64,
}

impl KeptCatalog {
    /// The text of `registry.json` as it was read.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// When it was read, in seconds since 1970.
    pub fn read_at(&self) -> u64 {
        self.read_at
    }

    /// The catalog `text`, read at `read_at` seconds since 1970.
    pub fn new(text: &str, read_at: u64) -> Self {
        Self {
            text: text.to_string(),
            read_at,
        }
    }
}
