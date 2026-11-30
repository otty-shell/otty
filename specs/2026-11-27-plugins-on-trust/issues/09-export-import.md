# 09 Export and import of settings, quick launches and pinned modes

Status: needs-triage

Blocked by: 08

## Why

After issue 08 everything OTTY remembers is in `state.db`. A file the
user can read, keep in dotfiles and carry to another machine is gone.
Export and import bring it back for what the user sets up by hand.

## Decision (owner, 2026-11-30)

- **In the file:** settings, quick launches, pinned modes.
- **Not in the file:** plugins (installed again from their source),
  profiles, accounts, given keys and own logins. They are of this
  machine: config folders, key places, login folders.
- **Format:** one JSON file with a `version` field, so a later OTTY can
  read an older file.
- **The settings of one machine** are not marked in the database. The
  import decides instead: a shell from the file that does not exist on
  this machine is not taken, the current one stays, and the user is
  told.

## Proposal (waits for the owner)

- **Import of settings** replaces each setting the file has, after the
  user confirms.
- **Import of quick launches** adds the file's tree as a folder
  "Imported" in the Quick Launch tree, beside the user's own launches;
  nothing of the user's is replaced. A second import adds
  "Imported (2)".
- **Import of pinned modes** replaces the pinned list.
- **Where in the UI:** "Export…" and "Import…" in the Settings dialog.

## Open questions

- **Choosing the file.** OTTY has no file picker. Either a new
  dependency (for example `rfd`, the native open and save dialogs of the
  system; needs the owner's yes, AGENTS.md) or a path typed into a field
  in the Settings dialog.
- **Quick launches:** add as "Imported" (proposal) or replace the
  user's tree?

## What to build

- Export and import in `otty-app-state` next to the store: read the
  three groups into the file's format and back, in one transaction on
  import.
- The file format is its own serde type with `version: 1`; a file with a
  newer version is refused with a message.
- The Settings dialog gets the two actions and their messages.

## Tests (first, AGENTS.md)

- export then import into an empty database gives the same settings,
  tree and pinned modes;
- an import that fails halfway changes nothing;
- a shell that does not exist is not imported and is reported;
- quick launches go under "Imported", and a second import gets a new
  name (if the proposal is taken);
- a file with a newer `version` is refused.

## Comments
