# 03 SQLite key databases are key files

Status: wontfix
Severity: high

## Problem

`may_read` refuses only JSON key files: `is_key_file`
(`crates/plugins/manifest/src/permissions/check.rs:351`) never includes the
databases of `KeyRule::SqliteColumn` (`check.rs:60-65, 161`). The OpenCode
plugin declares `read = ["~/.local/share/opencode/**"]`, which covers
`opencode.db` and `opencode.db-wal`; `files.read` / `files.read-lines`
return them as bytes, with the `credential` column in plain text. The
SQLite authorizer of `sqlite.query` does not help then.

## What to build

Treat each SQLite key database and its `-wal`, `-shm`, `-journal` files as
key files: plain reads, line reads and listing contents refused; only
`sqlite.query` reads them. Tests for the database and its `-wal` file.

## Comments

Owner, 2026-11-26: closed. Only a part that also reads the folder of the
database can use the hole, and the realistic attackers among plugins are
Full access parts that can get the key through the program they drive
anyway (ADR `docs/adr/0001-plugin-security-model.md`). Agents keep secrets
in many formats (SQLite, LevelDB, plain files), and OTTY protects only
what a manifest declares; a broad `read` permission means the part sees
those files whole, which the dialog shows.

