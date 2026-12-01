//! The icons of the tiles of the Add plugin dialog (a follow-up of issue
//! 10 of spec 2026-11-27-plugins-on-trust, owner 2026-12-01). The catalog
//! names the icon of each version; a tile shows the one of the newest
//! version that is not blocked, the version the tile stands for, which
//! OTTY downloads from that version's release before any install. Each is
//! read within the icon size limit, refused unless its SHA-256 is the one
//! the catalog lists, and checked as an installed icon is checked.
//!
//! The icons are kept in a folder of OTTY's cache, each as
//! `<sha-256>.svg`: a kept icon is the same bytes the catalog names, so it
//! is never stale, and it is checked against its hash again when read. The
//! cache is the place for them because they are copies OTTY can download
//! again, as the compiled plugins kept there are; the state database keeps
//! what OTTY can not get again with no network, such as the catalog that
//! says which versions are blocked. A failed icon never fails the read of
//! the catalog: its tile keeps the letter, with a warning in the log.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use otty_plugin_registry::{Registry, RegistryPlugin, RegistryVersion};
use otty_plugin_types::{IconProblem, MAX_ICON_BYTES};

use crate::http::{HttpClient, HttpError};
use crate::icon::check_icon;
use crate::package::sha256_hex;

/// The icons OTTY has of the plugins of the catalog, by plugin id, and
/// the folder they are kept in.
pub(crate) struct CatalogIcons {
    folder: PathBuf,
    by_plugin: BTreeMap<String, Vec<u8>>,
}

impl CatalogIcons {
    /// The SVG of the icon of the plugin `id`, when OTTY has it.
    pub(crate) fn of(&self, id: &str) -> Option<&[u8]> {
        self.by_plugin.get(id).map(Vec::as_slice)
    }

    /// No icon yet, the icons kept in `folder`, such as
    /// `~/.cache/otty/catalog-icons/`.
    pub(crate) fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            by_plugin: BTreeMap::new(),
        }
    }

    /// Takes the icons of the plugins of `registry` that are kept already,
    /// with no download: at start, for the catalog read before.
    pub(crate) fn read_kept(&mut self, registry: &Registry) {
        self.by_plugin = registry
            .plugins()
            .iter()
            .filter_map(|(id, plugin)| {
                let icon = TileIcon::of(plugin)?;
                let bytes = self.kept(&icon)?;
                Some((id.clone(), bytes))
            })
            .collect();
    }

    /// Takes the icon of each plugin of `registry`: the one kept already,
    /// or else the one downloaded from its release with `http`, checked
    /// and kept. A plugin whose icon can not be had has none, with a
    /// warning in the log. Kept icons `registry` no longer names are
    /// removed.
    pub(crate) fn fetch(&mut self, http: &dyn HttpClient, registry: &Registry) {
        let mut by_plugin = BTreeMap::new();
        let mut named = BTreeSet::new();

        for (id, plugin) in registry.plugins() {
            let Some(icon) = TileIcon::of(plugin) else {
                continue;
            };
            named.insert(icon.file_name());

            let bytes = match self.kept(&icon) {
                Some(bytes) => bytes,
                None => match self.download(http, registry, id, &icon) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        log::warn!(
                            "the icon of the plugin {id} is not shown: {error}"
                        );
                        continue;
                    },
                },
            };
            by_plugin.insert(id.clone(), bytes);
        }

        self.by_plugin = by_plugin;
        self.remove_all_but(&named);
    }

    /// The kept bytes of `icon`, when they are there and have its hash.
    fn kept(&self, icon: &TileIcon<'_>) -> Option<Vec<u8>> {
        let bytes = fs::read(self.folder.join(icon.file_name())).ok()?;

        (sha256_hex(&bytes) == icon.sha256).then_some(bytes)
    }

    /// The icon `icon` of the plugin `id`, downloaded from its release of
    /// `registry`, checked, and kept.
    fn download(
        &self,
        http: &dyn HttpClient,
        registry: &Registry,
        id: &str,
        icon: &TileIcon<'_>,
    ) -> Result<Vec<u8>, CatalogIconError> {
        let url = registry.file_url(id, icon.version.version(), icon.name);

        let bytes = http
            .get(&url)
            .and_then(|body| body.read(MAX_ICON_BYTES, &|_, _| {}))?;

        if sha256_hex(&bytes) != icon.sha256 {
            return Err(CatalogIconError::HashMismatch);
        }
        check_icon(&bytes)?;

        self.keep(icon, &bytes);
        Ok(bytes)
    }

    /// Keeps `bytes` as the icon `icon`; one that can not be written is
    /// downloaded again at the next read, with a warning in the log.
    fn keep(&self, icon: &TileIcon<'_>, bytes: &[u8]) {
        let path = self.folder.join(icon.file_name());

        let written = fs::create_dir_all(&self.folder)
            .and_then(|()| fs::write(&path, bytes));
        if let Err(error) = written {
            log::warn!(
                "the plugin icon {} was not kept: {error}",
                path.display()
            );
        }
    }

    /// Removes each kept icon whose file name is not one of `named`.
    fn remove_all_but(&self, named: &BTreeSet<String>) {
        let Ok(items) = fs::read_dir(&self.folder) else {
            return;
        };

        for item in items.flatten() {
            let name = item.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !name.ends_with(".svg") || named.contains(name) {
                continue;
            }
            if let Err(error) = fs::remove_file(item.path()) {
                log::warn!("an old plugin icon {name} stays: {error}");
            }
        }
    }
}

/// The icon a tile shows: the file the newest version that is not blocked
/// names, with the SHA-256 the catalog lists for it.
struct TileIcon<'a> {
    version: &'a RegistryVersion,
    name: &'a str,
    sha256: String,
}

impl<'a> TileIcon<'a> {
    /// The name the icon is kept under: its SHA-256 and `.svg`.
    fn file_name(&self) -> String {
        format!("{}.svg", self.sha256)
    }

    /// The icon of the tile of `plugin`; none when its newest version that
    /// is not blocked names no icon, or lists a hash that is not a SHA-256.
    fn of(plugin: &'a RegistryPlugin) -> Option<Self> {
        let version = plugin
            .versions()
            .iter()
            .filter(|version| version.blocked().is_none())
            .max_by(|left, right| left.version().cmp(right.version()))?;
        let name = version.icon()?;
        let sha256 = version.files().get(name)?.to_ascii_lowercase();

        if !is_sha256_hex(&sha256) {
            return None;
        }

        Some(Self {
            version,
            name,
            sha256,
        })
    }
}

/// Why the icon of a tile can not be had; only the log tells it.
#[derive(Debug, thiserror::Error)]
enum CatalogIconError {
    /// It could not be downloaded, or is larger than an icon may be.
    #[error("it could not be downloaded: {0}")]
    Download(#[from] HttpError),
    /// Its SHA-256 is not the one the catalog lists.
    #[error("its SHA-256 is not the one the catalog lists")]
    HashMismatch,
    /// It fails the check of an icon, such as one with a script.
    #[error("it {0}")]
    Refused(#[from] IconProblem),
}

/// Whether `hash` is a SHA-256 in lowercase hex, so it is safe as the
/// name of a file.
fn is_sha256_hex(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use otty_plugin_manifest::PluginVersion;

    use super::*;
    use crate::testing::{FakeRegistry, FakeVersion, TempDir, example_files};

    const REPO: &str = "someone/otty-plugin-example";
    /// The icon of the first part of the example plugin.
    const ICON: &str = "example-agent.svg";
    /// Another icon that passes the check.
    const OTHER_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="currentColor"/></svg>"#;

    /// The icons of `registry` fetched into the folder of `folder`.
    fn fetched(registry: &FakeRegistry, folder: &Path) -> CatalogIcons {
        let mut icons = CatalogIcons::new(folder.to_path_buf());
        icons.fetch(&registry.client(), &registry.catalog());

        icons
    }

    /// The bytes of the icon `name` of the version 0.1.0 of the example.
    fn example_icon(name: &str) -> Vec<u8> {
        example_files("0.1.0")[name].clone()
    }

    /// The address of the icon of the version `version` of the example.
    fn icon_url(registry: &FakeRegistry, version: &str) -> String {
        let number = PluginVersion::parse(version).expect("a version");

        registry
            .catalog()
            .file_url("example", number.semver(), ICON)
    }

    /// Kept file names in `folder`.
    fn kept_names(folder: &Path) -> Vec<String> {
        let Ok(items) = fs::read_dir(folder) else {
            return Vec::new();
        };

        items
            .flatten()
            .map(|item| item.file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_downloaded_icon_is_shown_and_kept_by_its_hash() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);

        let icons = fetched(&registry, folder.path());

        let icon = example_icon(ICON);
        assert_eq!(icons.of("example"), Some(icon.as_slice()));
        assert_eq!(
            kept_names(folder.path()),
            [format!("{}.svg", sha256_hex(&icon))]
        );
    }

    /// An icon served in other bytes than the catalog's hash is not what
    /// the registry built: the tile keeps its letter.
    #[test]
    fn an_icon_whose_hash_does_not_match_is_refused() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0").serving(ICON, OTHER_ICON)],
        );

        let icons = fetched(&registry, folder.path());

        assert_eq!(icons.of("example"), None);
        assert!(kept_names(folder.path()).is_empty());
    }

    /// An icon fails the same check as at install, such as one with a
    /// script: the tile keeps its letter.
    #[test]
    fn an_icon_that_fails_the_check_is_refused() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        let script = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0").with_file(ICON, script)],
        );

        let icons = fetched(&registry, folder.path());

        assert_eq!(icons.of("example"), None);
        assert!(kept_names(folder.path()).is_empty());
    }

    #[test]
    fn a_kept_icon_is_not_downloaded_again() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let mut icons = fetched(&registry, folder.path());

        icons.fetch(&registry.client(), &registry.catalog());
        let mut opened_again = CatalogIcons::new(folder.path().to_path_buf());
        opened_again.fetch(&registry.client(), &registry.catalog());

        let url = icon_url(&registry, "0.1.0");
        let downloads = registry
            .requested()
            .iter()
            .filter(|requested| **requested == url)
            .count();
        assert_eq!(downloads, 1);
        assert!(opened_again.of("example").is_some());
    }

    /// With no network the icons kept before still show, both at start
    /// and when the catalog is read again.
    #[test]
    fn a_kept_icon_shows_with_no_network() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        fetched(&registry, folder.path());
        registry.go_offline();

        let mut at_start = CatalogIcons::new(folder.path().to_path_buf());
        at_start.read_kept(&registry.catalog());
        let read_again = fetched(&registry, folder.path());

        let icon = example_icon(ICON);
        assert_eq!(at_start.of("example"), Some(icon.as_slice()));
        assert_eq!(read_again.of("example"), Some(icon.as_slice()));
    }

    /// A kept icon whose bytes changed on disk is not shown from there:
    /// it is downloaded again.
    #[test]
    fn a_kept_icon_that_changed_is_downloaded_again() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        fetched(&registry, folder.path());
        let icon = example_icon(ICON);
        let kept = folder.path().join(format!("{}.svg", sha256_hex(&icon)));
        fs::write(&kept, OTHER_ICON).expect("write");

        let icons = fetched(&registry, folder.path());

        assert_eq!(icons.of("example"), Some(icon.as_slice()));
        assert_eq!(fs::read(&kept).expect("kept"), icon);
    }

    /// A tile stands for the newest version that is not blocked: a blocked
    /// version's icon is not shown.
    #[test]
    fn the_icon_of_a_blocked_version_is_not_shown() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![
                FakeVersion::example("0.2.0")
                    .with_file(ICON, OTHER_ICON)
                    .blocked("harmful"),
                FakeVersion::example("0.1.0"),
            ],
        );

        let icons = fetched(&registry, folder.path());

        assert_eq!(icons.of("example"), Some(example_icon(ICON).as_slice()));
    }

    /// A catalog written before versions named their icon lists the
    /// plugin with no icon and downloads none.
    #[test]
    fn a_catalog_with_no_icon_downloads_none() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.1.0").without_icon()],
        );

        let icons = fetched(&registry, folder.path());

        assert_eq!(icons.of("example"), None);
        assert!(registry.requested().is_empty());
    }

    /// An icon the catalog names no more is removed from the folder.
    #[test]
    fn an_icon_the_catalog_names_no_more_is_removed() {
        let folder = TempDir::new();
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        fetched(&registry, folder.path());
        registry.publish(
            "example",
            REPO,
            vec![FakeVersion::example("0.2.0").with_file(ICON, OTHER_ICON)],
        );

        fetched(&registry, folder.path());

        assert_eq!(
            kept_names(folder.path()),
            [format!("{}.svg", sha256_hex(OTHER_ICON))]
        );
    }
}
