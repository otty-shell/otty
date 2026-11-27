# 08 Binary and io crates without copies of plugin data

Status: needs-triage

Moved from issue 19 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: medium

## Problem

1. The same data bags twice: `PartsToLoad`, `RunningPlugin`,
   `PluginLoadFailure` (`plugins/core/src/types.rs:76-110`) and
   `InstalledParts`, `RunningParts`, `FailedPlugin`
   (`agents/io/src/plugin_parts.rs:29-80`); the binary copies them field by
   field (`otty/src/app.rs:355` `installed_parts`,
   `dispatch/plugins.rs:150` `running_plugins`).
2. "Find a part in the manifest by `PartRef`" six times:
   `plugins/core/src/types.rs:110, 131`, `model/permissions.rs:313`,
   `plugins/io/src/installed.rs:127`, `agents/io/src/plugin_parts.rs:273`,
   `releases/src/diff.rs:116` (plus `Manifest::permissions_of`).
3. An installed manifest is read twice per load
   (`plugins/io/src/installed.rs:109`, `agents/io/src/plugin_parts.rs:226`),
   `MANIFEST_FILE` is redefined (`plugin_parts.rs:19`), the icon is read
   twice (`installed.rs:126`, `plugin_parts.rs:182`).
4. `otty/src/guards.rs` copies `AgentsOverlay` into 10 `Overlay` variants
   and switches on them in four places (`kind` :118, `escape_event` :151,
   `agents_overlay` :529, `is_dialog_answer` :573) and lists the Agents
   intents that open menus (`menu_opened_by` :307). 755 lines of code and
   about 2,400 of tests.
5. `screens/agents.rs:74` `overlays` and `screens/plugins.rs:64` are
   identical, both with the same empty `right_panel`; `App::new`
   (`app.rs:177-180`) repeats `dispatch::loaded_plugins`.
6. "Run work on its own thread with a fallback" twice
   (`agents/io/src/background.rs:14-60`, `plugins/io/src/work.rs:262`);
   `reload` and `reinstall` (`work.rs:144, 172`) have the same body.
7. Releases: list → pick → map errors three times (`installer.rs:117-139`
   `find_release`, `installer/updates.rs:118-140` `reinstall`,
   `:157-168` `find_update`); the compiled-cache name is computed twice
   (`releases/src/package.rs:219` `sha256_hex`, `host/src/cache.rs:112, 126`)
   and must agree for `forget_compiled` to work.

## What to build

1. One set of bags in `otty-plugin-host` (or the types crate of issue 14);
   delete both converters.
2. `Manifest::{part_name, part_description, part_icon, part_lines}(&PartRef)`.
3. One `read_installed_manifest(folder)` in releases, or pass the manifest
   in `PartsToLoad`.
4. `Overlay::Agents(AgentsOverlay)` plus `AgentsOverlay::{kind,
   escape_intent, answers}` and `AgentsIntent::opens_menu()` in the
   feature; split the guard tests by mode.
5. One `mode_overlays` in `screens/mod.rs`; reuse `loaded_plugins`.
6. One background-work helper; one body for reload/reinstall.
7. One private `newest_package`; the host exposes `wasm_hash(bytes)`.

## Comments
