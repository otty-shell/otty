# 04 Updates compare permissions, not their words

Status: ready-for-agent
Severity: high (checked by the coordinator)

## Problem

At install OTTY builds plain-word lines from the manifest
(`crates/plugins/manifest/src/permissions/words.rs:168-275`) and stores them
as English text in `plugins.json` as what the user granted
(`releases/src/plugins_file.rs:192`). An update installs on its own unless
a new line's text is missing from the stored ones
(`crates/plugins/releases/src/diff.rs:34-76`).

1. Several fields that decide what a part gets make no line at all:

   | Field | What it decides |
   |---|---|
   | `fields` of a JSON key file, a SQLite key column, a keyring entry, login keys | which fields are handles and which come back as text |
   | `folder_env` of a login | the variable OTTY sets for programs |
   | `program_places` of an agent or provider part | which file runs under the program's name |
   | `install.command` | what runs on Install |
   | provider `hosts` | which keys the provider claims |

   Scenarios that update silently: `fields` changes from
   `["/tokens/access_token", "/tokens/refresh_token"]` to
   `["/tokens/id_token"]` and both tokens come back as text;
   `program_places` points `claude` at a folder the part may write;
   `install.command` changes its URL.
2. The stored text breaks when the words change: issue 10 rewrites the
   words, after which every stored line differs and every update of every
   plugin asks; Plugins mode also matches granted permissions back by
   comparing English strings (`plugins/core/src/model/permissions.rs:222`).

## Decision (owner, 2026-11-26)

Variant A: store and compare the structure, with the standard library
only (no diff crates: they compare text or JSON trees and give paths that
would have to be mapped back; a set difference is all that is needed).

## What to build

1. `PermissionLine` (`otty-plugin-manifest`) carries every field of its
   permission: key `fields`, `folder_env`, `program_places`,
   `install.command`, provider `hosts` (add the variants that are missing).
   It derives `Ord` and `Serialize` / `Deserialize`.
2. `plugins.json` stores, per part, the granted `BTreeSet<PermissionLine>`
   instead of text (no compatibility with the old file: Agents mode is
   unreleased).
3. The diff is `new.difference(&old)` and `old.difference(&new)`:
   - anything new or changed (a changed mask counts as new; OTTY does not
     reason about which mask is wider) → the update waits, those items are
     marked **new**;
   - only removed items → it installs on its own, they are marked
     **no longer**.
4. The words are built from the lines when shown, in the user's language;
   `plugins.json` holds no text. Plugins mode's "granted" matching
   (`granted_place`) compares lines, not strings.
5. A test that fails when a field of `PartPermissions`, of an agent/provider
   part or of its install that decides access has no place in
   `PermissionLine` (for example by building a manifest that sets every
   field and checking each one changes the set).
6. Tests first, also for: each scenario of the table; a new site; a changed
   mask; only narrowing installs silently; the order of the manifest does
   not matter; a change of the words does not change the diff.

Leave room for issue 10: its Limited / Full access level will be computed
from the same set (no work for it here beyond keeping the set complete).

## Comments
