# 04 Core crates build without wasmtime and the installer

Status: needs-triage

Moved from issue 14 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: medium

## Problem

`otty-app-agents` and `otty-app-plugins` (core crates) depend on
`otty-plugin-host` and, for plugins, `otty-plugin-releases`, and through
them (and through `otty-agents`) build wasmtime, cranelift, ureq, rusqlite
and keyring. They use only plain data types:

- agents core: `PluginPart`, `PluginFailure`, `PluginFailureKind`;
- plugins core: `PartHealth`, `LastFailure`, `PluginLog`,
  `PluginFailure(Kind)`, `PluginPart`, fixtures; from releases
  `InstalledPlugin`, `Source`, `Trust`, `InstallPlan`, `InstallStep`,
  `PendingUpdate`, `PartChange`, `InstallError`, `UpdateOutcome`,
  `UpdateReport`, `OFFICIAL_ORGANIZATION`, fixtures.

The boundary is held only by clippy bans
(`crates/app/features/clippy.toml:55-81`), and they have gaps. Not banned:
`otty_agents` `profiles` (`is_dir`, `profile_list.rs:63`),
`create_config_dir`, `read_sessions`, `GivenKey::read`,
`PriceSource::read`, `find_accounts`, `read_account_numbers`,
`own_login_accounts`, `log_in_command`; `otty_plugin_host`
`LoadedPlugin::{start_calls, list_files, read_key, language_changed}`,
`PluginEngine::remove_compiled`, the `AgentCalls` / `ProviderCalls`
methods; `jiff` `TimeZone::get`, `tz::db()`. The binary's
`crates/app/otty/clippy.toml` has none of the agents/plugins bans.

Also in the host: `README.md:13` says it "knows no agent and no provider",
but `pacing.rs` (a 4.5-minute pace tied to the app's 5-minute timer) uses
agents types, `CallState.prices` (`calls.rs:66`) and `program_paths`
(`plugin.rs:110`) are agents things in generic types, and the agents
types go into the linker of every plugin (`engine.rs:79`). `lib.rs:73-80`
re-exports 22 manifest types and `pub use wasmtime::Error` (`lib.rs:88`).

## What to build

1. As `otty-containers` does with `client`: an `engine` feature in
   `otty-plugin-host` (wasmtime, ureq, rusqlite, keyring, ruzstd and what
   uses them) and an `installer` feature in `otty-plugin-releases`; the same
   split in `otty-agents` if it is the path wasmtime comes through. Core
   crates use `default-features = false`.
2. Then drop the bans the compiler now enforces; add the remaining ones
   (jiff, otty-agents I/O) and the agents/plugins bans to the binary where
   it should not call them.
3. Move `pacing.rs` under `agents/` and keep prices and program paths in
   one agents slot; fix the README sentence; drop the re-exports.
4. Plant a violation to see each check fail (AGENTS.md).

## Comments
