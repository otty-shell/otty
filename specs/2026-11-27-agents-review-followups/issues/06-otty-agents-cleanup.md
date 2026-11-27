# 06 otty-agents without leftovers from before plugins

Status: needs-triage

Moved from issue 17 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: medium

## Problem

`crates/agents` is generic now, but it keeps the shape from before plugins:

1. `program.rs` and `hidden_terminal.rs` (whole files, `lib.rs:184, 206`)
   define `StartProgram`, `RunningProgram`, `ProgramOutput`, `ProgramError`,
   `StartTerminal`, `RunningTerminal`, `ScreenOutput` again; the host has
   them (`programs.rs`, `terminal.rs`). Nothing in otty-agents uses them;
   only agents io implements them and wraps them in the host traits
   (`agents/io/src/plugin_programs.rs:14-130`). Their mocks are unused.
2. `SessionSource`, `SpendCounter`, `StatsSource` have one real
   implementation each; `session_sources()` is a "best first" list with one
   entry; `session_source_ids()` is always `[AgentPart]`;
   `AccountNumbers::Limits(Answer<Limits>)` walks a single source
   (`agent.rs:277`, `session.rs:94`, `spend.rs:412`, `stats.rs:276`,
   `walk.rs:128`). Keep the `Agent` trait (tests use `MockAgent`).
3. `AgentEnv.config_dirs` is filled by the app and read by nothing
   (`env.rs:13`, `plugin_agent.rs:95,151`, io `plugin_readers.rs:133`);
   it repeats `otty_plugin_manifest::Environment`.
4. `profiles()` / `profile_status()` look like queries but change the
   plugin's program path (`profile_list.rs:125-142`).
5. `saved_profiles/` is the `agents.json` format with UI flags
   (`found_report_shown`, `keyring_allowed`, `mod.rs:179,185`); every other
   feature keeps its file format in its io crate.
6. `program_version.rs` is used only by agents io `version.rs`.
7. 57 flat files: prices (`litellm`, `price_table`, `price_source`,
   `api_prices`, `https`) and plugin adapters (`plugin_*`, `registry`) have
   no folder.
8. The file-memory refresh loop is written three times
   (`session_files.rs:114`, `spend_files.rs:216, 285`), with a different
   keep rule each; `std::fs::metadata` is called again on paths the host
   just listed with size and change time (`file_stamp.rs`).
9. Two ureq clients (`agents/src/https.rs`, `host/src/https.rs`); the
   agents one has no size limit and `HttpsRequest.headers` is always empty.
10. Three stand-in agents (`testing.rs` `Coder`, `MockAgent`,
    `fixtures/stand_in.rs`, which uses real Claude Code / Codex command
    conventions); `PartCommand` → `AgentCommand` converted twice
    (`part_need.rs:257`, `plugin_agent.rs:265`).
11. Dead pub API used only by tests: `Registry::is_same_provider`,
    `readers_of` (`registry.rs:64,127`); `Spend::last_7_days`,
    `last_30_days`, `this_month_by_model`, `last_30_days_by_model`
    (`spend.rs:40-92`); `Bill::last_7_days` (`bill.rs:51`);
    `ProviderRef::is_id`, `of_base_url`, `host_of` (`provider.rs:88,119,353`);
    `Dollars::from_cents` (`dollars.rs:72`); `LimitChange` and
    `SessionStats::with_limit_changes` (`stats.rs:125-160`, the stats
    dialog renders an always empty list); unused `automock` on
    `SpendCounter`, `StartProgram`, `StartTerminal`, `RunningProgram`,
    `RunningTerminal`.
12. `TokenPrices` has `pub` fields (`price_table.rs:221`).

## What to build

Delete 1 and implement the host traits in io; give `Agent` plain
`sessions()` / `spend()` / `stats()` and delete the three traits and the
session walk; drop `config_dirs`; return the found program place from
queries and let io set it; move `SavedProfiles` to the Agents feature (core
type, JSON in io) and `program_version` to io; folders `prices/` and
`plugin/`; one `FileMemory::refresh` with a keep rule and stamps from the
listed items; one https client with a size limit; one stand-in; delete the
dead API. No behaviour change, existing tests stay green.

## Comments
