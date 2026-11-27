# 11 Small rule fixes

Status: needs-triage

Moved from issue 22 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: low

## Problem

AGENTS.md rules broken in small places:

- "Use explicit error types": `Result<_, String>` in
  `releases/src/compiler.rs:17-25` (`PluginCompiler`),
  `manifest/src/agent_program.rs:83, 160`, `plugins/core/src/types.rs:21`,
  `plugins/io/src/installed.rs:109`, `agents/io/src/own_login.rs:221, 251`,
  `agents/io/src/browser.rs:21`, agents core intents (`event.rs:184, 210,
  225, 243`; see issue 18), containers `LinkOpened`.
- Module order: `agents/core/src/state.rs:893` (`Selection` after
  functions), `profile_dialog/view.rs` (`Field`), `failure_text.rs:54`,
  `model/needs.rs:247`, `view/money.rs:139`, `view/overview.rs:108, 120`,
  `view/add_account_dialog.rs:146` (`Way`), kit `progress_bar.rs:98-114`
  (free functions between impls), kit `glyph.rs:89` (`dots` pub after
  private).
- Test helpers outside `testing`: `report_shown()` in `need.rs:96`,
  `hiding.rs:80`, `menu_actions.rs:137`, `keyring.rs:133` (and
  `found_report.rs:78` `shown_saved()`); `profile_actions.rs:137` `save()`
  repeats `testing::save`; `both` three times (`profile_page.rs:404`,
  `stats_dialog.rs:915`, `usage_block.rs:612`); `at`, `sent`, `chatgpt`
  repeated; the "run a Task and collect outputs" helper five times (agents
  io `testing.rs:163`, plugins io `work.rs:320`, containers io
  `effects.rs:542`, explorer io `folders.rs:165`, otty
  `testing/task_outputs.rs`) → `otty-app-testing`.
- "Use mockall": `agents/core/src/testing.rs:58-73` hand-writes `NoFiles`.
- Crate README "no module lists": `crates/plugins/host/README.md` lists
  modules and files.
- Dead pub API in the kit: `fonts::ui_baseline_below_middle`,
  `mono_baseline_below_middle` (`fonts.rs:123, 138`),
  `MenuItem::disabled_reason` (`menu.rs:104`),
  `NoteSelectOption::disabled_reason` (`note_select.rs:74`),
  `TableCell::icon_text` (`data_table.rs:353`).
- Small copies: `"agents.agent"` / `"agents.provider"` keys in
  `manifest/src/part.rs:66-71` and `contract.rs:47-52`; User-Agent three
  times with two spellings (`host/src/https.rs:17` "otty/",
  `agents/src/https.rs:14` "otty/", `releases/src/http.rs:15` "OTTY/");
  `io_error` twice (`operations/serve.rs:207`, `remove.rs:34`); read-only
  SQLite open twice (`sqlite_query.rs:110`, `keys/place.rs:159`);
  `typed_folder` (`plugins/core/src/reducer.rs:569`) re-implements
  `otty_app_domain::folder_path::expand_home` and turns `~//x` into `/x`;
  `is_program_file` in `shell/src/program_file.rs:18` and
  `agents/src/profile_list.rs:147`.
- `contract.rs` does two jobs (reading exported contracts from `.wasm` for
  releases, and mapping versions to bindings) → `exported_api.rs`.
- `host/tests/example` is called a copy of the plugin template but differs
  from `../otty-plugin-template`: call it a test plugin based on it.
- `ListedPlugin` (`plugins/core/src/types.rs:15-60`) is called a plain bag
  but has logic, and its `pub manifest` field shares its name with
  `manifest()`; `key_place_field.rs:26` has a `pub(crate)` tuple field.
- `deny.toml:23-24`: `CDLA-Permissive-2.0` allowed for every crate, only
  `webpki-roots` needs it → a `[[licenses.exceptions]]` entry.
- `compare_text` in `app/domain/src/text_order.rs` and
  `containers/src/text_order.rs` is a forced copy; say so in both comments.

## What to build

Fix each item; no behaviour change.

## Comments
