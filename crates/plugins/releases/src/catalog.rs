//! The catalog of the registry (ADR 0002, point 2; issue 10 of spec
//! 2026-11-27-plugins-on-trust): `registry.json` on GitHub Pages, read at
//! once when the user opens Add plugin or checks for updates, on its own
//! at most once an hour, and kept in the plugin records, so the next start
//! knows which versions are blocked even with no network. With no network
//! the kept one stays and the listing says it could not be refreshed. It
//! is read with the types of `otty-plugin-registry`, which writes it.
//! Each read also brings the icons of its tiles (`catalog_icons.rs`).

use std::path::PathBuf;
use std::time::Duration;

use otty_plugin_registry::{Registry, RegistryError, RegistryPlugin};
use otty_plugin_types::{
    CatalogEntry, CatalogFreshness, CatalogListing, InstalledPlugin,
    KeptCatalog, OFFICIAL_ORGANIZATION, PluginRecords, Source, Trust,
    VersionMark,
};

use crate::catalog_icons::CatalogIcons;
use crate::choose::pick_version;
use crate::http::{HttpClient, HttpError};

/// How often the catalog is read at most.
pub(crate) const READ_EVERY: Duration = Duration::from_secs(60 * 60);
/// The largest catalog OTTY reads.
const MAX_CATALOG_BYTES: u64 = 8 * 1024 * 1024;

/// The catalog the installer works with: the last one read, the icons of
/// its tiles, when it was last tried, and whether that try failed.
pub(crate) struct Catalog {
    registry: Option<Registry>,
    icons: CatalogIcons,
    last_try: Option<u64>,
    is_stale: bool,
}

impl Catalog {
    /// The last catalog read, if any.
    pub(crate) fn registry(&self) -> Option<&Registry> {
        self.registry.as_ref()
    }

    /// The plugin `id` of the catalog.
    pub(crate) fn plugin(&self, id: &str) -> Option<&RegistryPlugin> {
        self.registry.as_ref()?.plugins().get(id)
    }

    /// The catalog `records` keep from the last read, as at start, with
    /// the icons of its tiles kept in `icons_folder`. One that can not be
    /// read is left out, with a warning in the log.
    pub(crate) fn kept(
        records: &dyn PluginRecords,
        icons_folder: PathBuf,
    ) -> Self {
        let kept = match records.kept_catalog() {
            Ok(kept) => kept,
            Err(error) => {
                log::warn!("the kept plugin catalog can not be read: {error}");
                None
            },
        };
        let registry = kept.as_ref().and_then(|kept| {
            Registry::parse(kept.text())
                .inspect_err(|error| {
                    log::warn!("the kept plugin catalog is broken: {error}");
                })
                .ok()
        });
        let mut icons = CatalogIcons::new(icons_folder);
        if let Some(registry) = &registry {
            icons.read_kept(registry);
        }

        Self {
            last_try: registry.as_ref().and(kept.map(|kept| kept.read_at())),
            registry,
            icons,
            is_stale: false,
        }
    }

    /// Reads the catalog again when an hour has passed since the last
    /// try, at `now` seconds since 1970, and keeps it in `records`: the
    /// reads OTTY makes on its own, when Plugins mode opens and with the
    /// daily check.
    pub(crate) fn refresh(
        &mut self,
        http: &dyn HttpClient,
        records: &dyn PluginRecords,
        now: u64,
    ) {
        let is_due = self.last_try.is_none_or(|last| {
            now.saturating_sub(last) >= READ_EVERY.as_secs()
        });
        if !is_due {
            return;
        }

        self.read_now(http, records, now);
    }

    /// Reads the catalog at once, at `now` seconds since 1970, and keeps
    /// it in `records`: the reads the user asks for, Add plugin and Check
    /// for updates. The icons of its tiles come with it. A catalog that
    /// can not be read, such as with no network or a broken one, leaves
    /// the one read before in place, with its icons, and marks it stale.
    pub(crate) fn read_now(
        &mut self,
        http: &dyn HttpClient,
        records: &dyn PluginRecords,
        now: u64,
    ) {
        self.last_try = Some(now);

        let (registry, text) = match read_catalog(http) {
            Ok(read) => read,
            Err(error) => {
                log::warn!(
                    "the plugin catalog could not be refreshed: {error}"
                );
                self.is_stale = true;
                return;
            },
        };

        if let Err(error) = records.keep_catalog(&KeptCatalog::new(&text, now))
        {
            log::warn!("the plugin catalog was not kept: {error}");
        }
        self.icons.fetch(http, &registry);
        self.registry = Some(registry);
        self.is_stale = false;
    }

    /// The plugins of the catalog for the Add plugin dialog, official ones
    /// first, then by name, with how fresh the catalog is.
    pub(crate) fn listing(&self) -> CatalogListing {
        let Some(registry) = &self.registry else {
            return CatalogListing::missing();
        };

        let mut entries: Vec<CatalogEntry> = registry
            .plugins()
            .iter()
            .map(|(id, plugin)| {
                let trust = if plugin.is_official() {
                    Trust::Official
                } else {
                    Trust::Community
                };
                let entry = CatalogEntry::new(
                    id,
                    plugin.name(),
                    plugin.description(),
                    trust,
                );
                match self.icons.of(id) {
                    Some(icon) => entry.with_icon(icon.to_vec()),
                    None => entry,
                }
            })
            .collect();
        entries.sort_by_key(|entry| {
            (
                entry.trust() != Trust::Official,
                entry.name().to_lowercase(),
            )
        });
        let freshness = if self.is_stale {
            CatalogFreshness::NotRefreshed
        } else {
            CatalogFreshness::Fresh
        };

        CatalogListing::new(entries, freshness)
    }

    /// What the catalog says of the installed version of `plugin`: yanked,
    /// with whether a newer version can replace it, or blocked. A local
    /// plugin, a plugin no longer in the catalog and a version the catalog
    /// does not list have no mark.
    pub(crate) fn mark_of(
        &self,
        plugin: &InstalledPlugin,
    ) -> Option<VersionMark> {
        if !matches!(plugin.source(), Source::Registry { .. }) {
            return None;
        }
        let listed = self.plugin(plugin.id())?;
        let installed = listed
            .versions()
            .iter()
            .find(|version| version.version() == plugin.version().semver())?;

        if let Some(reason) = installed.blocked() {
            return Some(VersionMark::Blocked {
                reason: reason.to_string(),
            });
        }
        let reason = installed.yanked()?;
        let newer = pick_version(listed, Some(plugin.version()));

        Some(VersionMark::Yanked {
            reason: reason.to_string(),
            can_update: newer.version.is_some(),
        })
    }
}

/// Why the catalog could not be read; only the log tells it, and the kept
/// catalog stays.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CatalogError {
    /// It could not be downloaded.
    #[error("it could not be downloaded: {0}")]
    Download(#[from] HttpError),
    /// It is not UTF-8 text.
    #[error("it is not text")]
    NotText,
    /// It is not a catalog, such as one with a field missing.
    #[error("{0}")]
    Format(#[from] RegistryError),
}

/// Where the registry publishes its catalog: the GitHub Pages of its
/// repository, `plugins`, under the official organization.
pub(crate) fn catalog_url() -> String {
    format!("https://{OFFICIAL_ORGANIZATION}.github.io/plugins/registry.json")
}

/// The catalog at [`catalog_url`], and its text.
fn read_catalog(
    http: &dyn HttpClient,
) -> Result<(Registry, String), CatalogError> {
    let bytes = http
        .get(&catalog_url())
        .and_then(|body| body.read(MAX_CATALOG_BYTES, &|_, _| {}))?;

    let text = String::from_utf8(bytes).map_err(|_| CatalogError::NotText)?;
    let registry = Registry::parse(&text)?;

    Ok((registry, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        FakeRegistry, FakeVersion, TempDir, example_files, hours,
        icons_folder_in,
    };

    const REPO: &str = "someone/otty-plugin-example";

    /// The catalog the records of `folder` keep, as at start, with the
    /// icons kept in `folder`.
    fn opened(folder: &TempDir) -> Catalog {
        Catalog::kept(&folder.kept().mock(), icons_folder_in(folder.path()))
    }

    /// The catalog the records of `folder` keep, read at `now` from
    /// `registry`.
    fn refreshed(
        registry: &FakeRegistry,
        folder: &TempDir,
        now: u64,
    ) -> Catalog {
        let mut catalog = opened(folder);
        catalog.refresh(&registry.client(), &folder.kept().mock(), now);

        catalog
    }

    fn names(catalog: &Catalog) -> Vec<String> {
        catalog
            .listing()
            .entries()
            .iter()
            .map(|entry| entry.name().to_string())
            .collect()
    }

    #[test]
    fn a_good_catalog_is_listed_and_kept() {
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        registry.publish(
            "anthropic",
            "otty-shell/anthropic-plugin",
            vec![FakeVersion::example("0.1.0").named("Anthropic")],
        );
        let folder = TempDir::new();

        let catalog = refreshed(&registry, &folder, hours(0));

        let listing = catalog.listing();
        assert_eq!(names(&catalog), ["Anthropic", "Example"]);
        assert_eq!(listing.entries()[0].trust(), Trust::Official);
        assert_eq!(listing.entries()[1].trust(), Trust::Community);
        assert_eq!(listing.freshness(), CatalogFreshness::Fresh);
        assert_eq!(
            folder
                .kept()
                .catalog()
                .map(|catalog| catalog.text().to_string()),
            Some(registry.catalog_text())
        );
    }

    /// A broken catalog, or one with a field missing, leaves the one read
    /// before in place, and the listing says it could not be refreshed.
    #[test]
    fn a_broken_catalog_keeps_the_one_read_before() {
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let folder = TempDir::new();
        let good = refreshed(&registry, &folder, hours(0));
        let missing_field =
            registry.catalog_text().replace("\"official\": false,", "");

        for broken in [String::from("{ not json"), missing_field] {
            registry.serve_catalog(&broken);

            let mut catalog = opened(&folder);
            catalog.refresh(
                &registry.client(),
                &folder.kept().mock(),
                hours(2),
            );

            assert_eq!(names(&catalog), names(&good), "{broken}");
            assert_eq!(
                catalog.listing().freshness(),
                CatalogFreshness::NotRefreshed
            );
        }
    }

    #[test]
    fn with_no_network_and_nothing_kept_the_catalog_is_missing() {
        let registry = FakeRegistry::new();
        registry.go_offline();

        let folder = TempDir::new();

        let catalog = refreshed(&registry, &folder, hours(0));

        assert_eq!(catalog.listing(), CatalogListing::missing());
        assert!(catalog.registry().is_none());
    }

    /// The catalog is read at most once an hour, also across a start:
    /// the kept one counts from when it was read.
    #[test]
    fn the_catalog_is_read_at_most_once_an_hour() {
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let folder = TempDir::new();
        let mut catalog = refreshed(&registry, &folder, hours(0));
        registry.publish("other", REPO, vec![FakeVersion::example("0.1.0")]);

        catalog.refresh(
            &registry.client(),
            &folder.kept().mock(),
            hours(0) + 1800,
        );
        let within_the_hour = catalog.plugin("other").is_some();
        let mut restarted = opened(&folder);
        restarted.refresh(
            &registry.client(),
            &folder.kept().mock(),
            hours(0) + 1800,
        );
        let after_a_start = restarted.plugin("other").is_some();
        catalog.refresh(&registry.client(), &folder.kept().mock(), hours(1));

        assert!(!within_the_hour);
        assert!(!after_a_start);
        assert!(catalog.plugin("other").is_some());
    }

    /// Add plugin and Check for updates read the catalog at once, however
    /// recently it was read: a version published a minute ago shows.
    #[test]
    fn a_read_now_does_not_wait_for_the_hour() {
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let folder = TempDir::new();
        let mut catalog = refreshed(&registry, &folder, hours(0));
        registry.publish("other", REPO, vec![FakeVersion::example("0.1.0")]);

        catalog.read_now(
            &registry.client(),
            &folder.kept().mock(),
            hours(0) + 60,
        );

        assert!(catalog.plugin("other").is_some());
    }

    /// Each tile carries the icon of its plugin, downloaded with the
    /// catalog; one of a catalog that names no icon has none, and the
    /// plugin is still listed.
    #[test]
    fn the_tiles_carry_the_icons_the_catalog_names() {
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        registry.publish(
            "plain",
            REPO,
            vec![FakeVersion::example("0.1.0").named("Plain").without_icon()],
        );
        let folder = TempDir::new();

        let catalog = refreshed(&registry, &folder, hours(0));

        let listing = catalog.listing();
        let icon = example_files("0.1.0")["example-agent.svg"].clone();
        assert_eq!(names(&catalog), ["Example", "Plain"]);
        assert_eq!(listing.entries()[0].icon(), Some(icon.as_slice()));
        assert_eq!(listing.entries()[1].icon(), None);
    }

    /// With no network the next start shows the kept catalog with the
    /// icons kept with it.
    #[test]
    fn with_no_network_the_kept_icons_show() {
        let registry = FakeRegistry::new();
        registry.publish("example", REPO, vec![FakeVersion::example("0.1.0")]);
        let folder = TempDir::new();
        refreshed(&registry, &folder, hours(0));
        registry.go_offline();

        let mut restarted = opened(&folder);
        restarted.read_now(&registry.client(), &folder.kept().mock(), hours(2));

        let listing = restarted.listing();
        let icon = example_files("0.1.0")["example-agent.svg"].clone();
        assert_eq!(listing.freshness(), CatalogFreshness::NotRefreshed);
        assert_eq!(listing.entries()[0].icon(), Some(icon.as_slice()));
    }
}
