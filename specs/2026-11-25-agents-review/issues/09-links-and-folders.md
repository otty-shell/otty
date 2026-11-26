# 09 Links and folders can not lead outside the permissions

Status: ready-for-agent
Severity: medium

## Problem

1. `remove` checks the path as written
   (`crates/plugins/host/src/operations/remove.rs:19-31`): a folder link
   inside the write area (`~/.claude/projects/link/…`) deletes files
   outside it.
2. Key files open without `reachable_file`, so they follow links
   (`host/src/keys/place.rs:49`, `operations/keys.rs:84`).
3. The agent part picks its default profile folder with no check
   (`crates/agents/src/plugin_agent.rs:235-247`); the provider part of the
   same plugin then gets its `logins` read/write globs inside it
   (`manifest/src/permissions/check.rs:108`). A plugin naming `~/.ssh` with
   `read = ["*"]`, `write = ["*"]` reads and deletes SSH keys. Also
   `plugin_agent.rs:75,235` guesses program = part id and folder `~/.<id>`
   when a read fails.
4. The guard "a profile folder is not inside an own-login folder" compares
   paths that are not normalised (`agents/core/src/profile_dialog/folder.rs:46`,
   `folder_field/full_path.rs:19-33`): `…/x/../x/accounts/a`, a link, or
   another letter case on macOS passes, and a later Remove of that own login
   deletes the profile's folder.

## What to build

1. `remove` canonicalises the parent folder and checks `may_write` on the
   real path.
2. Key files go through the same real-path check as other reads.
3. Accept a default profile folder only inside the agent part's read globs;
   no guessed program or folder when the part did not answer.
4. Collapse `..` in `full_path`; the io crate checks the canonical path
   before deleting an own-login folder.
Tests for each.

## Level (ADR 0001)

- Items 1–3 are holes for **Limited** parts too, so they are bugs. A part
  needs no program to delete through a link in its write area, to read a
  linked file through a key file, or to name `~/.ssh` as its default profile
  folder and get the provider's `logins` globs there.
- Item 4 is not a plugin hole. It protects the user's own Remove of an own
  login from deleting a profile's folder.

## Comments
