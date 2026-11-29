# 17 The errors that cross the plugin process live in otty-plugin-types

Status: ready-for-agent

Decided with the owner on 2026-11-29, after 16 (8a6a5e6d). Line numbers
are at `8a6a5e6d`.
Severity: low

## Problem

After 16, two errors still hold text, both for the same reason: the
error values that cross the plugin process live in crates with the
engine, and the crates that need them must not depend on those.

1. `CompilerError::Process(String)` in `otty-plugin-releases`: the reasons
   of the plugin process itself (no engine, it stopped, it took too long).
   `Refusal` lives in `otty-plugin-process`, which releases may not depend
   on (`deny.toml`).
2. `InstallError::Compile(String)` in `otty-plugin-types`: it can not hold
   the host's `LoadError`, since that crate does not depend on the host.

After 16, `Refusal`, `Unanswered` (or what of it is plain), `LoadError`,
`EngineError`, `ContractError` and what they hold are plain values with
`serde` and `thiserror`, no engine in them.

## What to build

1. Move these plain error values into `otty-plugin-types` (the crate of
   plain plugin values from 04): `Refusal`, `LoadError`, `EngineError`,
   `ContractError`, and the plain part of `Unanswered` / `RequestError` if
   that is what the installer needs. They keep their variants; the host
   and the process crate make them, as they make the other plain values
   of that crate. No re-exports from the old places: callers import from
   `otty-plugin-types`.
2. `CompilerError` carries the process reason as a value (the moved type),
   not `String`.
3. `InstallError::Compile` holds the typed error instead of `String`.
4. The words users see stay the same; tests compare variants.
5. `otty-plugin-types` still has no wasmtime (check `cargo tree`). Only
   what has no engine moves; a type that would drag the engine stays and
   is said so.
6. `BUILD_ID` stays unless the messages change; if they do, bump it.

## Comments
