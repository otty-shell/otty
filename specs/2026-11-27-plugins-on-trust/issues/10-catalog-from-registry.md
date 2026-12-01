# 10 OTTY installs and updates plugins from the registry

Status: done

Blocked by: none. The format of `registry.json` is in issue 03; the work
here is tested with fixtures and needs no published registry.

## Why

ADR 0002, point 2 (changed on 2026-12-01). OTTY installs only what the
registry lists, as Zed does: the catalog and a local folder for plugin
authors. Install from a link that is not in the registry is removed
(owner, 2026-12-01).

## The catalog

- OTTY reads `https://otty-shell.github.io/plugins/registry.json` (issue
  03 has the format) when Plugins mode opens and with the daily update
  check, at most once an hour.
- It keeps the last catalog it read on disk. With no network it shows that
  one, and says the catalog could not be refreshed. With no network and
  no catalog kept, the Add plugin dialog says the catalog is not
  available, and a local folder still installs.
- The Add plugin dialog shows the catalog instead of the built-in list
  (`recommended.rs`) and instead of the field for a link. A plugin from
  `otty-shell` is marked "Official"; others are "Community".

## Install

- By id. OTTY picks the newest version that is not yanked or blocked and
  whose `contracts` are all ones this OTTY knows
  (`otty_plugin_manifest` `KNOWN_VERSIONS`). Pre-releases are not offered.
- It downloads every file of the version from
  `{download}/{id}-v{version}/{name}` and refuses the install unless each
  file's SHA-256 is the one in the catalog. The `.wasm` contract check
  stays as a second check.
- `plugins.json` keeps the hashes; the check at every load stays.

## Updates

- The same pick, for versions newer than the installed one. Nothing is
  downloaded to find out: the catalog has versions and contracts.
- A newer version that needs a newer OTTY is reported as now ("needs a
  newer OTTY").
- **Yanked:** an installed yanked version shows the reason and offers to
  update, or to remove when there is nothing newer.
- **Blocked:** an installed blocked version is not loaded from the moment
  OTTY reads that catalog. Plugins mode shows the reason and offers to
  remove it. It is not loaded at the next start either, even with no
  network: the kept catalog says it is blocked.
- A plugin whose id is no longer in the catalog keeps working and gets no
  updates.

## What goes away

- `releases/src/github.rs` and the release list of `choose.rs`: no
  GitHub API, no release tags, no rate limit of the API.
- The link field, its words in the ten locales and `Source::Release { url }`
  as a way in. `Source` becomes the registry (by id) or a local folder.
- `recommended.rs` and its descriptions in ten locales: the catalog
  describes a plugin with the words of its manifest. (Translated
  descriptions in the catalog are a later idea, not this issue.)

## Tests

- Reading the catalog: a good one, a broken one (the kept one stays), a
  missing field.
- The pick: newest runnable, skipping yanked, blocked and unknown
  contracts.
- A hash mismatch refuses the install.
- Yanked and blocked on an installed plugin, including blocked with no
  network from the kept catalog.
- An installed plugin whose id left the catalog.

## Comments

- 2026-12-01, done. Decided while building it:
  - the kept catalog is the raw `registry.json` in `state.db`
    (`app_value` `plugins.catalog` and `plugins.catalog_read_at`), next to
    the installed records, so a blocked version stays blocked offline;
  - the stored source kind of a registry plugin is `'registry'` (owner,
    2026-12-01: `0001_first.sql` edited, the old `state.db` is deleted
    once);
  - Add plugin opening and Check for updates read the catalog at once;
    Plugins mode opening and the daily check at most once an hour (owner,
    2026-12-01, after a catalog read just before a publish hid the new
    plugins for an hour);
  - a reinstall never downgrades;
  - Install on a tile downloads every file before the install dialog;
  - the catalog shows every plugin, one with no runnable version says why
    on Install;
  - the Community note says the plugin is made by its author and reviewed
    by the OTTY team for the registry;
  - a blocked plugin counts as broken: it is not loaded, its page says
    why and offers Remove.
