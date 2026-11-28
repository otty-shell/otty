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

Decided with the owner on 2026-11-28; do it after 05, which leaves the
Plugins core with plain values only.

1. **A crate of plain plugin types, `otty-plugin-types`**
   (`crates/plugins/types`, with a short README). It holds the plain
   types the core crates use from the host, the plugin process and the
   installer (such as `PluginPart`, `PartRef`, `PluginFailure`,
   `PluginFailureKind`, `ProcessStop`, `InstalledPlugin`, `Source`,
   `Trust`, `InstallPlan`, `InstallStep`, `InstallError`,
   `UpdateOutcome`, `UpdateReport`), next to `otty-plugin-manifest` and
   with no wasmtime, ureq, rusqlite, keyring or ruzstd. The host, the
   process crate and the installer depend on it and use the same types.
   Not Cargo features: a separate crate keeps the boundary even when the
   whole workspace builds with the engine.
2. **Plugins core** depends only on `otty-plugin-types` and
   `otty-plugin-manifest`, no longer on `otty-plugin-host`,
   `otty-plugin-process` or `otty-plugin-releases`. Its fixtures move
   with the types.
3. **Agents core** takes its three plugin types from `otty-plugin-types`
   and drops its direct `otty-plugin-host` dependency. It still reaches
   the engine through `otty-agents` (calls through `RunningPlugin`, and
   contract types made by wasmtime's `bindgen!`); cutting that is issue
   06. Say so in the agents core `Cargo.toml` comment.
4. **Bans stay** as a second line: add the missing ones from the list
   above (the I/O of `otty-agents`, `Installer::reinstall`, the
   `PluginProcess` and `RunningPlugin` methods, jiff) to
   `crates/app/features/clippy.toml`, and the agents and plugins bans to
   the binary where it should not call them. Drop only bans whose path no
   longer exists for the core crates.
5. **Host:** move `pacing.rs`, `CallState.prices` and `program_paths`
   into the host's `agents/` module, in one agents slot. Fix the README
   sentence and drop the re-exports of manifest items and of
   `wasmtime::Error`.
6. Plant a violation to see each new check fail (AGENTS.md).

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07. Rewritten: the plugin process added `otty-plugin-process` as
  a new path to the engine and new methods to ban.
- Dropped: banning `LoadedPlugin::read_key`. The method is gone: since
  plugins-on-trust 02 (8db98c53) a plugin reads keys as text.
- Renamed: `GivenKey::read` is now `KeyRef::read`, and
  `read_account_numbers` is now `read_account_usage` (9a684adf).
- 2026-11-28, owner: a separate crate of plain types (as Zed keeps
  `extension` apart from `extension_host`), not Cargo features, whose
  unification would turn the engine back on in a workspace build. Plain
  plugin types do not go into `otty-app-domain`: the plugin crates are
  libraries below the app and must not depend on an app crate. Order:
  05 first. The agents core path through `otty-agents` waits for 06. The
  installer's contract check (`ExportedApi`) stays on the io side, so it
  needs no change here.
- 2026-11-28, after 05 (58d2f691): the Plugins core holds no live handle.
  The plain types the core crates still take from the engine crates, to
  move into `otty-plugin-types`:
  - plugins core, from the host: `LastFailure`, `PluginFailure`,
    `PluginFailureKind`, `PluginPart` (tests only); from the process
    crate: `ProcessStop`; from the installer: `InstalledPlugin`,
    `InstalledFilesError`, `Source`, `Trust`, `InstallPlan`,
    `InstallStep`, `InstallError`, `UpdateOutcome`, `UpdateReport`,
    `OFFICIAL_ORGANIZATION`, and the release fixtures (tests);
  - agents core, from the host: `PluginPart`, `PluginFailure`,
    `PluginFailureKind`.
