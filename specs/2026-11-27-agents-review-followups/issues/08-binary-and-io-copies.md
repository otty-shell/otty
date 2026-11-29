# 08 Binary and io crates without copies of plugin data

Status: done

Moved from issue 19 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: medium

## Problem

1. The same data bags twice: `PartsToLoad`, `RunningPlugin`,
   `PluginLoadFailure`, `LoadFailure` (`plugins/core/src/types.rs:80-121`)
   and `InstalledParts`, `RunningParts`, `FailedPlugin`, `FailedLoad`
   (`agents/io/src/plugin_parts.rs:31-93`); the binary copies them field
   by field (`otty/src/app.rs:390` `installed_parts`,
   `otty/src/dispatch/plugins.rs:177` `running_plugins`).
2. "Find a part in the manifest by `PartRef`" about five times:
   `plugins/core/src/types.rs:125-162` (`part_name`, `part_description`),
   `plugins/io/src/installed.rs:127-140` (`first_icon`),
   `agents/io/src/plugin_parts.rs:259-272` (`icon_of`),
   `releases/src/installer.rs:343-348` (provider hosts), plus
   `Manifest::has_part` (`manifest/src/manifest.rs:107`).
3. The installed files of a plugin are read twice per load:
   `InstalledFiles::read` in Plugins io (`plugins/io/src/installed.rs:109`,
   for the list) and again in Agents io
   (`agents/io/src/plugin_parts.rs:136`, for the load); the icon too
   (`installed.rs:143`, `plugin_parts.rs:206`).
4. `otty/src/guards.rs` copies `AgentsOverlay` into 10 `Overlay` variants
   (`:80-103`) and switches on them in four places (`kind` :118,
   `escape_event` :151, `agents_overlay` :529, `is_dialog_answer` :573) and
   lists the Agents intents that open menus (`menu_opened_by` :307). 755
   lines of code and about 2,400 of tests.
5. `screens/agents.rs:74-95` `overlays` and `screens/plugins.rs:66-87` are
   identical, both with the same empty `right_panel` (`agents.rs:42`,
   `plugins.rs:49`).
6. "Run work on its own thread with a fallback" twice
   (`agents/io/src/background.rs:6-50`, `plugins/io/src/work.rs:253`; the
   plugins one also streams progress steps); `reload` and `reinstall`
   (`work.rs:135, 163`) have the same body.
7. Releases: list → pick → map errors three times (`installer.rs:116-143`
   `find_release`, `installer/updates.rs:95-128` `reinstall`, `:133-156`
   `find_update`); the compiled-cache name is computed twice
   (`releases/src/package.rs:218` `sha256_hex`, `host/src/cache.rs:117-126`)
   and must agree for `forget_compiled` to work.

## What to build

1. One set of bags in `otty-app-domain` (what one feature hands to
   another; it may use `otty-plugin-types`, which has no engine and no
   I/O); delete both converters. Since 04 the core crates may not depend
   on the process crate or `otty-app-plugin-host`.
2. `Manifest::{part_name, part_description, part_icon}(&PartRef)` (or one
   `part(&PartRef)`), used by all the places of point 2.
3. Read the installed files once per load and pass the manifest and icons
   on, for example in `PartsToLoad`.
4. `Overlay::Agents(AgentsOverlay)` plus `AgentsOverlay::{kind,
   escape_intent, answers}` and `AgentsIntent::opens_menu()` in the
   feature; split the guard tests by mode.
5. One `mode_overlays` and one empty `right_panel` in `screens/mod.rs`.
6. One background-work helper that may stream steps; one body for
   reload/reinstall.
7. One private `newest_package`; the host exposes `wasm_hash(bytes)`.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07.
- Dropped `model/permissions.rs`, `releases/src/diff.rs` and
  `Manifest::permissions_of` from point 2: gone with the permission model
  in 8db98c53.
- Dropped "`MANIFEST_FILE` is redefined" and the own manifest reader of
  agents io: done in a10f7131, both sides use `InstalledFiles::read`. The
  double read per load stays (point 3).
- Dropped "`App::new` repeats `dispatch::loaded_plugins`": gone, the
  plugins load in the background since e7b1ba61 (`app.rs:172`
  `load_parts`).
- 2026-11-29, owner: the shared bags go into `otty-app-domain`; three
  commits, no behaviour change:
  a) points 1–3: one set of bags, one part lookup in `Manifest`, the
     installed files read once per load;
  b) points 4–5: `Overlay::Agents(AgentsOverlay)` with the dialog rules
     in the feature, guard tests split by mode; one `mode_overlays` and
     one empty `right_panel`;
  c) points 6–7: one background-work helper that may stream steps, one
     body for reload/reinstall, one `newest_package`, the host's
     `wasm_hash(bytes)`.
  Line numbers moved after 04, 05 (Plugins core keeps a plain
  `PluginsSnapshot`, so part of point 1 may be gone), 06, 14, 15–17;
  re-check each point first and say what no longer holds.
- 2026-11-29: part a (points 1–3) done. No longer held: `RunningPlugin`
  of Plugins core is a plain snapshot since 05, not a copy of the running
  bag; the copy of the running bag was `WatchedPlugin` of Plugins io, now
  one `RunningParts` in `otty-plugin-process`, since its handles can not
  live in `otty-app-domain`. The provider hosts lookup of `installer.rs`
  is gone. The `.wasm` is still read twice per load (the list checks its
  hash, the load reads the bytes); the manifest and the icons once.
- 2026-11-29: part b (points 4–5) done. `Overlay::Agents(AgentsOverlay)`;
  the rules are `AgentsOverlay::{kind, escape_intent, answers}` and
  `AgentsIntent::opens_menu` in the feature, tested there; the binary keeps
  its routing tests. One `screens::mode_overlays` and one
  `screens::empty_right_panel` for Agents and Plugins; Containers keeps its
  own overlays, which lay a menu over the whole window. No rule differed.
- 2026-11-29: part c (points 6–7) done; issue done. The background work
  is one `otty-app-background` crate (`on_own_thread`,
  `on_own_thread_with_steps`, `wait_for_thread`): no app helper both io
  crates share may start threads, and they may not depend on each other.
  One `redo` body for reload and reinstall. Releases: one
  `newest_release` (list, pick) for the three copies, and
  `newest_package` on it maps no package to its error. The host's
  `wasm_hash(bytes)` names the compiled copy, and releases records every
  file hash with it, so `forget_compiled` can not drift from the cache.
