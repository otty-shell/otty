# 03 SQLite key databases are key files

Status: ready-for-agent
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
