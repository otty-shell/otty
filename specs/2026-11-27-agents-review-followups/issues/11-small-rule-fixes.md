# 11 Small rule fixes

Status: done

Moved from issue 22 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: low

## Problem

AGENTS.md rules broken in small places:

- Module order: `agents/core/src/state.rs:968` (`Selection` after
  functions), `profile_dialog/view.rs:144` (`Field`), `failure_text.rs:55`
  (private before public), `model/needs.rs:254`, `view/money.rs:139`,
  `view/overview.rs:77` (private `page` before `header` :108 and
  `header_with` :120), `view/add_account_dialog.rs:146` (`Way`), kit
  `progress_bar.rs:99-114` (free functions between impls), kit
  `glyph.rs:89` (`dots` pub after private).
- Test helpers outside `testing`: `report_shown()` in `need.rs:90`,
  `hiding.rs:80`, `menu_actions.rs:154`, `keyring.rs:186` (and
  `found_report.rs:78` `shown_saved()`); `profile_actions.rs:137` `save()`
  repeats `testing.rs:1219` `save`; `both` three times
  (`model/profile_page.rs:403`, `model/stats_dialog.rs:915`,
  `model/usage_block.rs:612`); `at`, `sent`, `chatgpt` repeated across the
  view tests; the "run a Task and collect outputs" helper six times
  (agents io `testing.rs:156`, plugins io `work.rs:311`, containers io
  `effects.rs:504`, explorer io `folders.rs:163`, explorer io
  `disk_operation.rs:106`, otty `testing/task_outputs.rs:75`) →
  `otty-app-testing`.
- "Use mockall": `agents/core/src/testing.rs:61` hand-writes `NoFiles`.
- Crate README "no module lists": `crates/plugins/host/README.md` names
  `contract.rs`, the `agents::agent::v0_1` modules, `PartHealth`,
  `CalledPart` and `LoadedPlugin::language_changed`.
- Dead pub API in the kit: `fonts::ui_baseline_below_middle`,
  `mono_baseline_below_middle` (`fonts.rs:123, 138`),
  `MenuItem::disabled_reason` (`menu.rs:104`, used only by
  `examples/gallery.rs`), `NoteSelectOption::disabled_reason`
  (`note_select.rs:74`), `TableCell::icon_text` (`data_table.rs:353`).
- Small copies: `"agents.agent"` / `"agents.provider"` keys in
  `manifest/src/part.rs:81-82` and `contract.rs:49-50`; User-Agent three
  times with two spellings (`host/src/https.rs:17` "otty/",
  `agents/src/https.rs:14` "otty/", `releases/src/http.rs:15` "OTTY/");
  `io_error` twice (`host/src/operations/serve.rs:134`, `remove.rs:24`);
  `typed_folder` (`plugins/core/src/reducer.rs:588`) re-implements
  `otty_app_domain::folder_path::expand_home` and turns `~//x` into `/x`;
  `is_program_file` in `crates/agents/src/profile_list.rs:129` is the same
  check as `crates/app/login-shell/src/program_file.rs:19`
  `is_executable_file` (otty-agents can not depend on an app crate, so
  either move it to a shared place or say in both that it is a forced
  copy).
- `host/src/contract.rs` does two jobs (reading exported contracts from
  `.wasm` for releases, and mapping versions to bindings) →
  `exported_api.rs`.
- `host/tests/example` is called a copy of the plugin template
  (`crates/plugins/host/README.md`, the paragraph on test plugins, and
  `tests/example/README.md:3`) but differs from `../otty-plugin-template`:
  call it a test plugin based on it.
- `ListedPlugin` (`plugins/core/src/types.rs:7-60`) is called a plain bag
  but has logic, and its `pub manifest` field shares its name with
  `manifest()`; `key_place_field.rs:25` has a `pub(crate)` tuple field.
- `deny.toml:22-24`: `CDLA-Permissive-2.0` allowed for every crate, only
  `webpki-roots` needs it → a `[[licenses.exceptions]]` entry. Its comment
  says webpki-roots comes "through ureq in otty-agents", but ureq is also
  used by `otty-plugin-host` and `otty-plugin-releases`: name all three.
- `compare_text` in `app/domain/src/text_order.rs` and
  `containers/src/text_order.rs` is a forced copy; say so in both comments.

## What to build

Fix each item; no behaviour change.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07.
- Dropped `plugins/core/src/types.rs:21` and `plugins/io/src/installed.rs`
  `read_manifest` from the error item: done in a10f7131
  (`Result<Manifest, InstalledFilesError>`).
- Dropped `agents/io/src/browser.rs` and containers `LinkOpened` from the
  error item: done in 2a1c3700 (`PageOpenError` of `otty-app-browser`).
- Dropped "read-only SQLite open twice": gone, `host/src/keys/place.rs`
  was removed with key handles in 8db98c53; one open is left
  (`host/src/operations/sqlite_query.rs:68`).
- `is_program_file` of `shell/src/program_file.rs` moved to
  `login-shell/src/program_file.rs` as `is_executable_file` in e7b1ba61;
  the copy stays.
- Added the sixth copy of the task helper (explorer io
  `disk_operation.rs`) and the stale `deny.toml` comment about ureq.
- 2026-11-29: the "explicit error types" item moved to issue 15, which
  covers every error of the project; the agents core intents were done in
  07 part c (90144a1c).
- 2026-11-30: done, re-checked against 5fc4fa62. Dropped, since they no
  longer hold: the module order of `state.rs` (`Selection` now follows
  `AgentsState` and its impl, with no function before it),
  `failure_text.rs` (public functions now come first), `view/overview.rs`
  (`header` and `header_with` moved to `view/page_header.rs`) and
  `add_account_dialog/view.rs` (`Way` is gone); the copy of `save()` in
  `profile_actions.rs` (gone); the hand-written `NoFiles` (gone:
  `testing::no_files` builds the failure with `otty_agents::fixtures`, so
  no mock is needed). Kept apart as forced copies, each saying so:
  `is_program_file` / `is_executable_file`, `compare_text`, and the
  User-Agent of `otty-agents` (otty-agents may not depend on
  otty-plugin-host); `otty-plugin-releases` now takes the one of
  `otty-plugin-host`, so every request says `otty/`. The `sent` helpers of
  the view tests stay apart: each builds a different screen. The dead kit
  API is deleted, not kept in the gallery: no screen of the app uses it
  any more. The task helper is `otty_app_testing::task::task_outputs`.
