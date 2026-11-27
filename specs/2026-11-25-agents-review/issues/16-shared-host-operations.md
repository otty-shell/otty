# 16 One copy of the host operations for OTTY and the SDK test host

Status: wontfix
Severity: high (for plugin authors: tests pass, OTTY answers differently)

## Problem

The SDK test host re-implements the host operations, and the copies differ
already:

- SQLite guard: `host/src/operations/sqlite_query.rs:131-200` vs
  `sdk/src/test_host/sqlite.rs:~120-200`; the host stops a query after
  10 s, the test host never.
- SQLite key columns: `host/src/operations/sqlite_keys.rs` vs
  `sdk/src/test_host/sqlite_keys.rs` (same functions).
- `files.list`: the host walks level by level and leaves out links leading
  outside the globs (`listing.rs:147`, `real_path.rs`); the test host walks
  everything (`sdk/src/test_host/files.rs:32`).
- `read-lines`: the host leaves out lines over 16 MiB (`lines.rs:29`), the
  test host does not (`files.rs:104`).
- Key fingerprint and JWT claims: `host/src/keys/key_text.rs:49-75` vs
  `sdk/src/test_host/keys.rs:19-40`.

Permission checks are shared correctly through `otty-plugin-manifest`.

## What to build

A native-only crate (for example `otty-plugin-operations`, no wasmtime)
with list, read-lines with zstd, the SQLite query and key columns, and key
fields over `Permissions` / `Environment`, with its own result and error
types; the host and the test host map them to their generated types.
Issues 02, 03, 08 then change one place.

## Open question

A new crate: agree on it and its name. Its dependencies (globset, memchr,
ruzstd, rusqlite, sha2, base64) are already in both crates.

## Comments

Coordinator, 2026-11-27: wontfix. ADR 0002 removes the permission checks
and key handles, which were most of what the two copies shared. What is
left of the SDK test host is a host with no checks.
