//! The catalog part of the Add plugin dialog (issue 10 of spec
//! 2026-11-27-plugins-on-trust): one tile for each plugin of the catalog
//! of the registry, with its name, its description from its manifest,
//! "Official" or "Community", its icon, and whether it is installed; and a
//! line when
//! the catalog is being read, could not be refreshed, or is missing.

use iced::widget::svg;
use otty_app_i18n::{self as i18n, Key};
use otty_plugin_types::{CatalogFreshness, Trust};

use crate::state::PluginsState;
use crate::words::trust_text;

/// The catalog part of the Add plugin dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CatalogViewModel {
    /// "Reading the catalog…", "The catalog could not be refreshed…" or
    /// "The catalog is not available…", over the tiles.
    pub(crate) note: Option<&'static str>,
    /// Whether the note is a warning: the catalog is missing.
    pub(crate) is_note_warn: bool,
    /// A tile for each plugin of the catalog.
    pub(crate) tiles: Vec<CatalogTileViewModel>,
}

/// One tile of the catalog: Install, or "Installed" when the plugin is
/// installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CatalogTileViewModel {
    /// The plugin id Install asks for.
    pub(crate) id: String,
    /// Its name, such as "Anthropic"; its letter icon shows its first
    /// letter.
    pub(crate) name: String,
    /// What it brings, one line from its manifest.
    pub(crate) description: String,
    /// "Official" or "Community".
    pub(crate) trust: &'static str,
    /// Whether `trust` shows as a warning: a community plugin is made by
    /// someone else than the OTTY team.
    pub(crate) is_trust_warn: bool,
    /// Whether a plugin with its id is installed: no Install then.
    pub(crate) is_installed: bool,
    /// The icon the catalog brought for it, made once when the catalog
    /// came, or `None` for a letter icon.
    pub(crate) icon: Option<svg::Handle>,
}

/// The catalog part of the dialog of `state`.
pub(crate) fn catalog_part(state: &PluginsState) -> CatalogViewModel {
    let Some(catalog) = state.catalog() else {
        return CatalogViewModel {
            note: Some(i18n::t(Key::PluginsCatalogReading)),
            is_note_warn: false,
            tiles: Vec::new(),
        };
    };

    let (note, is_note_warn) = match catalog.freshness() {
        CatalogFreshness::Fresh => (None, false),
        CatalogFreshness::NotRefreshed => {
            (Some(i18n::t(Key::PluginsCatalogStale)), false)
        },
        _ => (Some(i18n::t(Key::PluginsCatalogMissing)), true),
    };
    let tiles = catalog
        .entries()
        .iter()
        .map(|entry| CatalogTileViewModel {
            id: entry.id().to_string(),
            name: entry.name().to_string(),
            description: entry.description().to_string(),
            trust: trust_text(entry.trust()),
            is_trust_warn: entry.trust() == Trust::Community,
            is_installed: state.plugin(entry.id()).is_some(),
            icon: state.catalog_icon(entry.id()).cloned(),
        })
        .collect();

    CatalogViewModel {
        note,
        is_note_warn,
        tiles,
    }
}

#[cfg(test)]
mod tests {
    use otty_plugin_types::{CatalogEntry, CatalogListing};

    use super::*;
    use crate::testing::{official_example, with_id};

    fn listing(freshness: CatalogFreshness) -> CatalogListing {
        CatalogListing::new(
            vec![
                CatalogEntry::new(
                    "anthropic",
                    "Anthropic",
                    "Claude Code and Anthropic accounts in OTTY.",
                    Trust::Official,
                ),
                CatalogEntry::new(
                    "kimi",
                    "Kimi",
                    "Kimi sessions in OTTY.",
                    Trust::Community,
                ),
            ],
            freshness,
        )
    }

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: the dialog shows the
    /// catalog: each plugin with its name, its description, and Official
    /// for the OTTY team's or else Community.
    #[test]
    fn the_dialog_shows_each_plugin_of_the_catalog() {
        let mut state = PluginsState::new(vec![official_example()]);
        state.set_catalog(listing(CatalogFreshness::Fresh));

        let part = catalog_part(&state);

        assert_eq!(part.note, None);
        assert_eq!(
            part.tiles,
            [
                CatalogTileViewModel {
                    id: String::from("anthropic"),
                    name: String::from("Anthropic"),
                    description: String::from(
                        "Claude Code and Anthropic accounts in OTTY."
                    ),
                    trust: i18n::t(Key::PluginsOfficial),
                    is_trust_warn: false,
                    is_installed: false,
                    icon: None,
                },
                CatalogTileViewModel {
                    id: String::from("kimi"),
                    name: String::from("Kimi"),
                    description: String::from("Kimi sessions in OTTY."),
                    trust: i18n::t(Key::PluginsCommunity),
                    is_trust_warn: true,
                    is_installed: false,
                    icon: None,
                },
            ]
        );
    }

    /// A tile shows the icon the catalog brought for its plugin, made once
    /// when the catalog comes; a plugin with none shows its letter.
    #[test]
    fn a_tile_shows_the_icon_of_its_plugin() {
        let mut state = PluginsState::new(Vec::new());
        let plain = listing(CatalogFreshness::Fresh);
        let mut entries = plain.entries().to_vec();
        entries[0] = entries[0].clone().with_icon(b"<svg/>".to_vec());
        state.set_catalog(CatalogListing::new(entries, plain.freshness()));

        let icons: Vec<Option<svg::Handle>> = catalog_part(&state)
            .tiles
            .into_iter()
            .map(|tile| tile.icon)
            .collect();

        assert_eq!(
            icons,
            [Some(svg::Handle::from_memory(b"<svg/>".as_slice())), None]
        );
    }

    /// A plugin of the catalog that is installed, from the registry or
    /// from a folder, is marked installed: the plugin id tells.
    #[test]
    fn an_installed_plugin_of_the_catalog_is_marked_installed() {
        let mut state = PluginsState::new(vec![with_id(
            "kimi",
            "https://github.com/someone/kimi-plugin",
        )]);
        state.set_catalog(listing(CatalogFreshness::Fresh));

        let installed: Vec<bool> = catalog_part(&state)
            .tiles
            .iter()
            .map(|tile| tile.is_installed)
            .collect();

        assert_eq!(installed, [false, true]);
    }

    /// Before the io crate answers, the dialog says the catalog is being
    /// read; with no network it shows the kept catalog and says it could
    /// not be refreshed; with no catalog at all, that it is not available.
    #[test]
    fn the_dialog_says_how_fresh_the_catalog_is() {
        let mut state = PluginsState::new(Vec::new());
        let reading = catalog_part(&state);
        state.set_catalog(listing(CatalogFreshness::NotRefreshed));
        let stale = catalog_part(&state);
        state.set_catalog(CatalogListing::missing());
        let missing = catalog_part(&state);

        assert_eq!(reading.note, Some(i18n::t(Key::PluginsCatalogReading)));
        assert!(reading.tiles.is_empty());
        assert_eq!(stale.note, Some(i18n::t(Key::PluginsCatalogStale)));
        assert_eq!(stale.tiles.len(), 2);
        assert_eq!(missing.note, Some(i18n::t(Key::PluginsCatalogMissing)));
        assert!(missing.is_note_warn);
        assert!(missing.tiles.is_empty());
    }
}
