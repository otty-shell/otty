# 09 Links and folders can not lead outside the permissions

Status: done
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

## Decision (owner, 2026-11-27)

- One rule for links everywhere, as for reads today (`reachable_file`):
  a path that leads through a link is allowed only when the real path is
  allowed too. Accepted cost: a key file or a profile file that is a link
  into a dotfiles folder is refused unless the part declares the real place
  too.
- A default profile folder outside the agent part's `read` masks is not
  taken (variant A): the agent has no default profile, the user picks a
  folder, and OTTY shows a need that says which folder the plugin named
  and why it was refused (like refused commands, issue 01). Refusing the
  whole part (variant B) was rejected.
- The program defaulting to the part id when the manifest names no
  `program` is a manifest rule, documented and checked against `starts`;
  it stays. Only the guessed folder `~/.<id>` goes away.

## What to build

1. `files.remove` resolves the real parent folder and checks `may_write`
   on the real path, with the same home-folder and variable-folder
   handling as `RealFolders`. A link itself is still removed, never what
   it points to.
2. Key files (`keys` with `fields`, `operations/keys.rs`
   `read_json_with_keys`, and key reads in `keys/place.rs`) go through
   the same real-path check as other reads.
3. The default profile folder the agent part names is taken only when it
   lies inside the part's `read` masks. Otherwise, or when the part does
   not answer, there is no default folder (no `~/.<id>` guess), and a
   need explains a refused folder.
4. `full_path` / `full_folder` collapse `..`; the io crate compares
   canonical paths before it deletes an own-login folder.
5. Tests first, for each: removal through a folder link refused; a key
   file that is a link out of its place refused, a link inside allowed;
   `~/.ssh` as default folder refused with the need; no answer gives no
   default folder; `x/../x` and a link into an own-login folder caught.

## Level (ADR 0001)

- Items 1–3 are holes for **Limited** parts too, so they are bugs. A part
  needs no program to delete through a link in its write area, to read a
  linked file through a key file, or to name `~/.ssh` as its default profile
  folder and get the provider's `logins` globs there.
- Item 4 is not a plugin hole. It protects the user's own Remove of an own
  login from deleting a profile's folder.

## Comments

Coordinator, 2026-11-27: done.

- `reachable_entry` (remove) and `reachable_place` (key files and key
  databases, at open and at every use of a handle) use the same rule as
  reads, in `host/src/operations/real_path.rs`. The SDK test host has a
  copy of it (`test_host/real_path.rs`) until issue 16 shares the code.
- The default profile folder is taken only when a `read` glob `P/**` of
  the agent part holds it (`Permissions::reads_whole_folder`). A refused
  folder gives a need without a button. No answer gives no default
  profile.
- Remove of an own login compares real paths in io, and keeps the folder
  when any profile folder really leads into it.
- Left open:
  - deleting the own-login folders of a removed plugin (plugins io) has no
    real-path check;
  - macOS letter case is only as good as `canonicalize`;
  - the SDK test host checks plain reads on the written path only.
