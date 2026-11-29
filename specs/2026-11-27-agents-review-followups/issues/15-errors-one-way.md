# 15 Errors one way

Status: done

Decided with the owner on 2026-11-29. Line numbers are at `90144a1c`.
Severity: low

## Problem

AGENTS.md now says (2026-11-29): every error has a type of its own in the
crate where it happens, deriving `thiserror::Error`; no `String` or
`Box<dyn Error>` as an error in production code; no shared crate of
everyone's errors; a system reason that cannot be kept as it is is kept
as data inside a variant; `anyhow` only in tests and examples, as a
dev-dependency. `thiserror` is already used by 24 crates, but:

1. Error types without `thiserror`: `ChannelSendError`,
   `ChannelRecvError`, `ChannelTryRecvError`
   (`crates/libterm/src/terminal/channel.rs`) have no `Display` and no
   `Error` at all.
2. `anyhow` is a normal dependency of `otty-pty`
   (`crates/pty/Cargo.toml`) but only its README example uses it.
3. `Box<dyn Error>` in production code:
   `crates/surface/src/search.rs` `regex_search_internal`. (The examples
   and tests of `otty-pty` may keep it.)
4. Errors as `String`, about 15 places:
   - the plugin process protocol: `crates/plugins/process/src/`
     `batch_thread.rs`, `server.rs` (including `caught`), `outbox.rs`,
     `client.rs` (`remove_compiled` and the load answer),
     `client/shared.rs`;
   - `crates/plugins/releases/src/compiler.rs` (`PluginCompiler`, and its
     implementation in `crates/app/features/plugins/io/src/installed.rs`);
   - `crates/plugins/manifest/src/agent_program.rs` (`parse`);
   - `crates/app/plugin-host/src/lib.rs` `run`;
   - `crates/app/features/settings/io/src/file.rs`,
     `quick-launch/io/src/launches_file.rs`,
     `explorer/io/src/disk_operation.rs`, `modes/core/src/event.rs` and
     `reducer.rs`;
   - `crates/app/features/agents/io/src/own_login.rs` if any is left
     after 07.

   Find them again with `grep -rn "Result<[^>]*, String>" crates`.

## What to build

1. Derive `thiserror::Error` on the three channel errors, with plain
   English texts.
2. Move `anyhow` of `otty-pty` to its dev-dependencies (or drop it, if
   no test or example needs it).
3. Give `regex_search_internal` an error type of its own.
4. Replace every `String` error with a type in the crate where it
   happens. Where the error crosses the plugin process, the type also
   derives `serde`, as `CallError` (`crates/plugins/host/src/calls.rs`)
   does; a caught panic keeps its message as data in a variant. Where a
   user sees the error, the words stay the same: reuse the i18n keys the
   text came from, and keep a system reason as data.
5. No behaviour change. Tests assert error variants instead of texts
   where they compared texts.

## Comments
- 2026-11-29: the plugin process messages changed (`Refusal`), so
  `BUILD_ID` goes to `protocol-5`.
