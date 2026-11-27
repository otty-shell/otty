# 08 OTTY's state in one SQLite database

Status: ready-for-agent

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

## Decision (owner, 2026-11-27)

| Now | Goes |
|---|---|
| `~/.config/otty/settings.json` (language, shell, editor, theme) | stays a file: edited by hand, kept in dotfiles |
| `~/.config/otty/quick_launches.json` | stays a file: the user's own data, like Zed's `tasks.json` |
| `~/.config/otty/agents.json` | into the database |
| `~/.config/otty/plugins.json` | into the database |
| `~/.config/otty/modes.json` | into the database |
| `~/.cache/otty/prices` (LiteLLM) | into the database |
| `~/.cache/otty/plugins` (compiled `.cwasm`) | stays files: big binaries |
| `~/.cache/otty/agent-probe` | stays a folder: the agent writes there |
| `~/.local/share/otty/plugins`, `~/.local/share/otty/accounts` | stay folders: files for programs |

- **The rule:** what the user edits or keeps in dotfiles is a file; what
  OTTY writes is the database; binaries and folders for programs stay
  files.
- **Where:** the data folder, not the config folder:
  `~/.local/share/otty/state.db` on Linux, and
  `~/Library/Application Support/otty/state.db` on macOS.
- **Sync between machines** is not part of this, and may never be.

## What to build

- One SQLite database, used through one small store in the app, with
  explicit tables for profiles, accounts, given keys, keyring consent,
  installed plugins with hashes, the open mode and the price table.
- Writes are transactions; there are no temp-file renames for these
  files any more.
- No migration from the JSON files: Agents mode is unreleased.
- The code that reads and writes `agents.json`, `plugins.json` and
  `modes.json` and the price cache moves onto the store.
- Tests for the store: a round trip of each table, and a write that fails
  halfway changes nothing.

## Comments
