# 04 Core crates build without wasmtime and the installer

Status: ready-for-agent

Moved from issue 14 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: medium

## Problem

`otty-app-agents` and `otty-app-plugins` (core crates) build wasmtime,
cranelift, ureq, rusqlite and keyring, yet they use only plain data types.
The paths are:

- agents core → `otty-plugin-host` (`agents/core/Cargo.toml:35`), and
  `otty-agents` → `otty-plugin-host` and `otty-plugin-process`
  (`crates/agents/Cargo.toml:23, 27`);
- plugins core → `otty-plugin-host`, `otty-plugin-process` and
  `otty-plugin-releases` (`plugins/core/Cargo.toml:31, 35, 36`);
- `otty-plugin-process` → `otty-plugin-host` (`process/Cargo.toml:22`);
  only its server side runs the engine (`process/src/server.rs:22`);
- `otty-plugin-releases` → `otty-plugin-host` (`releases/Cargo.toml:19`)
  for `ExportedApi`, which reads the contracts of a `.wasm`
  (`releases/src/package.rs:11, 251`);
- `otty-plugin-host` always builds wasmtime, keyring, rusqlite, ureq and
  ruzstd (`host/Cargo.toml:23-66`).

What the core crates use:

- agents core: `PluginPart`, `PluginFailure`, `PluginFailureKind`;
- plugins core: `PartHealth`, `LastFailure`, `PluginLog`,
  `PluginFailure(Kind)`, `PluginPart`, host fixtures; from releases
  `InstalledPlugin`, `InstalledFilesError`, `Source`, `Trust`,
  `InstallPlan`, `InstallStep`, `InstallError`, `UpdateOutcome`,
  `UpdateReport`, release fixtures; from the process crate
  `ProcessHealth`, `ProcessStop` and its fixtures.

Only clippy bans hold the boundary (`crates/app/features/clippy.toml:55-82`),
and they have gaps. Not banned:

- `otty_agents`: `profiles` (it calls `is_dir`, `profile_list.rs:51, 66`),
  `create_config_dir`, `read_sessions`, `KeyRef::read`
  (`given_key.rs:76`), `PriceSource::read`, `find_accounts`,
  `read_account_usage` (`account_usage.rs:111`), `own_login_accounts`,
  `log_in_command`;
- `otty_plugin_releases`: `Installer::reinstall`;
- `otty_plugin_process`: `PluginProcess::{load_wasm, compile, restart,
  set_language, set_keyring_plugins, remove_compiled}`
  (`process/src/client.rs:102-172`), which plugins core can call since it
  depends on that crate directly, and `RunningPlugin::{start_calls,
  list_files, language_changed, set_program_path}`;
- `otty_plugin_host`: `LoadedPlugin::{start_calls, list_files,
  language_changed}`, `PluginEngine::remove_compiled`, the `AgentCalls` /
  `ProviderCalls` methods;
- `jiff`: `TimeZone::get`, `tz::db()`.

The binary's `crates/app/otty/clippy.toml` has none of the agents or
plugins bans.

Also in the host: `README.md:17-18` says it "knows no agent and no
provider", but:

- `pacing.rs:13-14, 22` uses agents types and a 4.5-minute pace tied to
  the app's 5-minute timer;
- `CallState.prices` (`calls.rs:68`) and `program_paths` (`plugin.rs:40,
  105`) are agents things in generic types;
- the agents types go into the linker of every plugin (`engine.rs:84`).

`lib.rs:74-78` re-exports 16 manifest items, and `lib.rs:80` has
`pub use wasmtime::Error`.

## What to build

1. As `otty-containers` does with `client`: an `engine` feature in
   `otty-plugin-host` (wasmtime, ureq, rusqlite, keyring, ruzstd and what
   uses them) and a `server` feature in `otty-plugin-process`, so its
   client builds without the engine. `otty-plugin-releases` still needs
   `ExportedApi`, which reads the contracts of a `.wasm`, so the
   contract check must stay outside `engine`, or the check moves behind
   the `PluginCompiler` it already uses for compiling. Core crates and
   `otty-agents` use `default-features = false`.
2. Then drop the bans the compiler now enforces. Add the ones that
   remain from the list above (otty-agents I/O, `Installer::reinstall`,
   `PluginProcess` and `RunningPlugin`, jiff) to
   `crates/app/features/clippy.toml`, and add the agents and plugins
   bans to the binary where it should not call them.
3. Move `pacing.rs`, `CallState.prices` and `program_paths` into the
   host's `agents/` module, in one agents slot. Fix the README sentence
   and drop the re-exports.
4. Plant a violation to see each check fail (AGENTS.md).

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07. Rewritten: the plugin process added `otty-plugin-process` as
  a new path to the engine and new methods to ban.
- Dropped: banning `LoadedPlugin::read_key`. The method is gone: since
  plugins-on-trust 02 (8db98c53) a plugin reads keys as text.
- Renamed: `GivenKey::read` is now `KeyRef::read`, and
  `read_account_numbers` is now `read_account_usage` (9a684adf).
