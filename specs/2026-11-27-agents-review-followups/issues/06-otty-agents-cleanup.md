# 06 otty-agents without leftovers from before plugins

Status: done

Moved from issue 17 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: medium

## Problem

`crates/agents` is generic now, but it keeps the shape from before plugins:

1. `program.rs` and `hidden_terminal.rs` (whole files, exported at
   `lib.rs:191-193, 214-216`) define `StartProgram`, `RunningProgram`,
   `ProgramOutput`, `ProgramError`, `StartTerminal`, `RunningTerminal`,
   `ScreenOutput` again; the host has them (`plugins/host/src/programs.rs`,
   `terminal.rs`). Nothing in otty-agents uses them. Only the plugin
   process implements them (`app/plugin-host/src/agent_program.rs:102,160`,
   `hidden_terminal.rs:147,226`) and then wraps them in the host traits
   (`app/plugin-host/src/plugin_programs.rs:29-130`). That wrapping needs
   two converters of its own: `agent_command` (`plugin_programs.rs:315`,
   `ProgramCommand` → `AgentCommand`) and `host_error` (`:330`, the errors
   back). Their mocks (`program.rs:82,105`, `hidden_terminal.rs:34,57`) are
   unused.
2. `SessionSource`, `SpendCounter`, `StatsSource` have one real
   implementation each (`plugin_sources.rs:116`, `plugin_spend.rs:248,266`);
   `session_sources()` is a "best first" list with one entry
   (`plugin_agent.rs:220-222`); `session_source_ids()` is always the plugin
   sources (`:224-226`); `AccountUsage::Limits(Answer<Limits>)`
   (`account_usage.rs:37`) walks a single source (`agent.rs:333-345`,
   `session.rs:93`, `spend.rs:411`, `stats.rs:275`, `walk.rs:128`). Keep
   the `Agent` trait (tests use `MockAgent`).
3. `AgentEnv.config_dirs` (`env.rs:14`) is filled by the app
   (`app/features/agents/io/src/plugin_readers.rs:163`) and read only by
   the test stand-in (`fixtures/stand_in.rs:264`) and tests;
   `PluginAgent::default_config_dir` ignores the env (`plugin_agent.rs:149`).
   It repeats `otty_plugin_manifest::Environment`.
4. `profiles()` / `profile_status()` look like queries but change the
   plugin's program path: `find_program` calls `start_program_from`
   (`profile_list.rs:153-172`).
5. `saved_profiles/` is the `agents.json` format with UI flags
   (`found_report_shown`, `keyring_allowed_plugins`: `mod.rs:127-128, 184`,
   `file_content.rs:34-36`); every other feature keeps its file format in
   its io crate. The keyring consent itself stays (ADR 0002); only where
   the format lives is the problem.
6. `program_version.rs` is used only by agents io `version.rs:11,93`.
7. 57 flat files: prices (`litellm`, `price_table`, `price_source`,
   `api_prices`, `https`) and plugin adapters (`plugin_*`, `registry`) have
   no folder.
8. The file-memory refresh loop is written three times
   (`session_files.rs:114-142`, `spend_files.rs:216-268, 285-315`), with a
   different keep rule each. Each calls `std::fs::metadata` again
   (`file_stamp.rs`), although the host's `file-info` already gives the
   size and change time of every listed file
   (`plugins/sdk/wit/host/0.1.0/host.wit:92-96`, kept in
   `plugin_places.rs:35-43`).
9. Two ureq clients for the same kind of request: `agents/src/https.rs`
   and `plugins/host/src/https.rs` (releases has a third,
   `plugins/releases/src/http.rs`). `HttpsRequest.headers` of the agents
   one is always empty (`price_source.rs:160`).
10. Three stand-in agents: `testing.rs:224` `Coder`, `MockAgent`, and
    `fixtures/stand_in.rs:156-180`, which uses real Claude Code / Codex
    command conventions.
11. Dead pub API used only by tests: `Registry::readers_of`,
    `is_same_provider` (`registry.rs:64,127`); `Spend::last_7_days`,
    `last_30_days`, `this_month_by_model`, `last_30_days_by_model`
    (`spend.rs:40,45,78,92`); `Bill::last_7_days` (`bill.rs:51`);
    `ProviderRef::is_id`, `of_base_url` (`provider.rs:88,119`, and the
    private `host_of` at `:338` that only `of_base_url` uses);
    `Dollars::from_cents` (`dollars.rs:72`); `LimitChange` and
    `SessionStats::with_limit_changes` (`stats.rs:125-180`, only the tests
    of `model/stats_dialog.rs` fill it, so the stats dialog renders an
    always empty list); unused `automock` on `SpendCounter` (`spend.rs:411`)
    and the four traits of point 1.

## What to build

1. Delete `program.rs` and `hidden_terminal.rs`. `otty-app-plugin-host`
   implements the host traits directly on `DirectPrograms`,
   `DirectProgram`, `DirectTerminals` and `PtyTerminal`; delete
   `plugin_programs.rs` `agent_command` and `host_error` with them.
2. Give `Agent` plain `sessions()` / `spend()` / `stats()`; delete the three
   traits, `session_source_ids` and the session walk.
3. Drop `config_dirs` and `with_config_dir` / `config_dir_of`.
4. Return the found program place from `profiles()` / `profile_status()`
   and let io set it.
5. Move `SavedProfiles` to the Agents feature (core type, JSON in io) and
   `program_version` to agents io.
6. Folders `prices/` and `plugin/`. `plugin/` holds every piece of
   `otty-agents` that touches `otty-plugin-host` or `otty-plugin-process`:
   the `plugin_*` adapters and `registry`, and also the plugin reads and
   contract conversions that sit in other files today (`account_usage.rs`,
   `bill.rs`, `own_login.rs`, `part_need.rs`, `api_prices.rs`,
   `read_failure.rs`, `testing.rs`). After this, no file outside `plugin/`
   imports the host or the process crate, so issue 14 can lift the folder
   into a crate of its own.
7. One `FileMemory::refresh` with a keep rule, taking the stamps from the
   listed items instead of `std::fs::metadata`.
8. One https client with its size limit; no `headers` field while nothing
   sends one.
9. One stand-in agent.
10. Delete the dead API of point 11.

No behaviour change, existing tests stay green.

Two commits (owner, 2026-11-29): first steps 1–5 (the shape of the API),
then steps 6–10 (folders, one refresh, one client, one stand-in, dead
API).

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07.
- Dropped "the agents https client has no size limit": done in facc5c57
  (`MAX_BODY_BYTES`, 32 MiB, `agents/src/https.rs:20`).
- Dropped "`PartCommand` → `AgentCommand` converted twice": there is one
  conversion (`part_need.rs:264`, used by both callers through
  `command_to_start`); `plugin_agent.rs:262-271` converts the manifest's
  install command, which is other input. The new conversion in
  `plugin_programs.rs` is now part of point 1.
- Dropped "`TokenPrices` has `pub` fields" (`price_table.rs:219-228`): the
  owner decided to keep it as a plain parameter bag, the exception of
  AGENTS.md.
- The program and terminal implementations moved from agents io to
  `crates/app/plugin-host` in e7b1ba61; point 1 now names them there.
- 2026-11-29, owner: step 6 also gathers every use of the host and the
  process crate into `plugin/`, so that issue 14 can cut Agents core off
  the engine (followup 04 left that path: Agents core → `otty-agents` →
  host and process).
- 2026-11-29: steps 1–5 done (the shape of the API, first commit); steps
  6–10 are next.
- 2026-11-29: steps 6–10 done (second commit): folders `plugin/` and
  `prices/`, and no file outside `plugin/` imports the host or the process
  crate; one `FileMemory::refresh` with a keep rule, its stamps from the
  host's listing; the price fetch sends a plain `GET` with no `headers`
  field (the host's client sends what a part asks, so it stays apart); the
  Codex stand-in of the fixtures is the one stand-in agent; the dead API
  is gone, with `Agent::has_stats` and the walk of a single source in
  `AccountUsage::Limits`. `Registry` stays outside `plugin/` (the core
  crates use it); only `registry_of` is in it.
