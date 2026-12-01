# 09 Export and import of settings, quick launches and pinned modes

Status: done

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

## Decision (owner, 2026-11-30), continued

- **Import of settings** replaces each setting the file has, after the
  user confirms.
- **Import of quick launches** adds the file's tree as a folder
  "Imported" in the Quick Launch tree, beside the user's own launches;
  nothing of the user's is replaced. A second import adds
  "Imported (2)".
- **Import of pinned modes** replaces the pinned list.
- **Where in the UI:** "Export…" and "Import…" in the Settings dialog.
- **Choosing the file:** the system's own open and save dialogs through
  the `rfd` crate (owner said yes to the new dependency). Check its
  features before adding it: on Linux it should use the desktop portal
  (`xdg-portal`) with the async runtime OTTY already has, not GTK and
  not a second runtime. The dialog is awaited off the UI thread.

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
  name;
- a file with a newer `version` is refused.

## Comments
- 2026-12-01: done. Beyond the issue: the confirm comes before the file
  dialog (the ui-kit `ConfirmDialog` in place of the Settings dialog);
  the shell is checked with `LoginEnvironment::find_program` (a path
  must be an executable file, a bare name is looked up on the login
  shell's PATH); the folder name "Imported" stays English, like " copy";
  `rfd` 0.18 with only `xdg-portal` adds three crates (rfd, pollster,
  objc2-uniform-type-identifiers). Known gap: with no working portal and
  no zenity, the dialog gives no file and nothing is said.
- 2026-12-01: owner: tell the user when the file dialog cannot be shown
  (follow-up, same issue); "Imported" stays English.
- 2026-12-01: review 5 fix: the store's import writes settings and pinned
  modes in one transaction; the file's launches go to Quick Launch, which
  adds the "Imported" folder to its tree in memory (unsaved edits kept) and
  saves it as any edit. A file with two launches of one name in a folder
  is refused when read.
