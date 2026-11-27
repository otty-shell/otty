# 08 OTTY's state in one SQLite database

Status: needs-triage

## Why

OTTY writes its state to several JSON files and caches, such as
`agents.json`, `plugins.json` and the price cache. Each is written by
copying to a temp file and renaming it. One SQLite database gives:

- transactions;
- one place to write;
- queries;
- no races between files.

Zed (`~/.local/share/zed/db`) and VS Code (`state.vscdb`) keep state
this way, and keep the settings the user edits as a file. `rusqlite` is
already a dependency.

## Proposal

- **Into the database:** `agents.json`, `plugins.json`, the caches (price
  table, agent probe) and any session or spend cache.
- **Stays a file:** settings the user edits by hand, such as the theme,
  fonts and keys.
- **No migration:** Agents mode is unreleased.

## Open questions (owner)

1. Which files go in, and does the plugin compile cache stay files? Its
   files are big binaries.
2. Where the database lives: `~/.local/share/otty/state.db`, or by
   platform?
3. Should settings sync between machines be designed now? If so, it
   decides how the settings file is laid out.

## Comments
