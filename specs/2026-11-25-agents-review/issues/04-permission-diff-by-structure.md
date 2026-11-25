# 04 Updates compare permissions, not their words

Status: ready-for-agent
Severity: high (checked by the coordinator)

## Problem

An update installs on its own unless a permission line's text changed
(`crates/plugins/releases/src/diff.rs:34-76`, lines from
`crates/plugins/manifest/src/permissions/words.rs:140-178`). Several
fields that decide what a plugin gets make no text:
`LoginKeys.fields`, `KeyRule::JsonFile.fields`, `KeyRule::SqliteColumn.fields`
(dropped with `..`), `KeyringRule.fields`, `LoginRule.folder_env` /
`agent` / `offers_log_in`, the agent's `program` / `program_places`, the
provider's `hosts`.

Scenario: v0.2 changes `fields = ["/tokens/access_token",
"/tokens/refresh_token"]` to `["/tokens/id_token"]`. The line "Reads your
login in `auth.json` (OTTY gives it only as a handle)" stays the same, the
update installs silently, and the plugin now reads both tokens as text
(`take_key_fields`, `host/src/keys/key_fields.rs`, hides only the listed
fields).

Related: `plugins.json` stores granted permissions as display text, and
`plugins/core/src/model/permissions.rs:222` (`granted_place`) matches
them back by comparing English strings.

## What to build

1. Store the granted permissions as structured data in `plugins.json`
   (no compatibility needed, Agents mode is unreleased).
2. Diff structured `PartPermissions` (every field, plus `program`,
   `program_places`, `hosts`); any wider or new item asks the user.
3. The words are built from the structure only for showing.
4. Tests: a changed key field list, a new host, a changed program place
   each stop the silent update.

## Comments
