# 02 No permission model: plugins have full access

Status: ready-for-agent
Blocked by: 01

## Why

ADR 0002, point 1. The permission sandbox of ADR 0001 goes away. Plugins
have full access, as in VS Code, Cursor and Zed. The registry (03) and
the plugin process (01) are what protect the user.

## What to remove

- **Manifest (`crates/plugins/manifest`).** The whole permission section:
  - `read`, `write`, `sqlite`, `env`, `keys`, `keyring`, `hosts`,
    `http`, `run`, `terminal`, `starts`, `key_prefixes`, `logins` rules
    and `program_places` as a permission;
  - the modules `permissions/` (`declared`, `check`, `starts`, `lines`,
    `level`, `read_whole`, `otty_folders`), `glob_overlap.rs` and
    `plugin_page.rs` if nothing else needs it;
  - errors that only these produce.

  Keep what describes the plugin and its parts: id, version, names,
  icons, `program`, `program_places` as where to find the program,
  `install`, pages, `folder_env`, the contract version.
- **Host (`crates/plugins/host`).**
  - Every permission check in the operations, the real-path rule
    (`real_path.rs`) and the OTTY-folders rule.
  - Key handles: the `keys` interface (`open`, `fingerprint`,
    `has-prefix`, `jwt-claims`, `given-in-otty`), handle tables,
    `read-json-with-keys` and `{"$key": n}` replacement.
  - `http` sends to any host. Programs and terminals start any program.
  - The keyring operation reads an entry and gives its text.
- **Keys.** Keys the user gives in OTTY reach the part as text in the
  call (`given: list<given-key>` carries the text). `key_prefixes`
  goes away.
- **Releases (`crates/plugins/releases`).** Granted lines in
  `plugins.json` and the permission diff (`diff.rs`). An update installs
  without asking. Keep the hashes and the check at every load.
- **App.**
  - The permission groups and dialogs in Plugins mode (install, update,
    Can access, the part card's level).
  - Refused-command needs, refused-default-folder needs and their
    notifications in Agents mode, if nothing else uses them.
  - Their i18n texts in all 10 locales.
- **SDK.** The test host's mirror of the checks and of key handles
  (`crates/plugins/sdk/src/test_host`, `real_path.rs`). The test host
  stays as a host with no checks.
- **Docs.**
  - `docs/public/Agents/Plugins.mdx`: the permission groups and "What
    permissions protect".
  - `docs/public/Agents/Write a Plugin.mdx`: the permission tables and
    the levels.
  - `What OTTY Reads and Sends.mdx`, wherever it describes permissions.

## What to add

- **Install dialog.** It says, in all 10 locales: "This plugin gets full
  access to your computer. Install only plugins from authors you trust."
- **Docs.** They describe the trust model in plain words, as ADR 0002
  says.

## What stays (ADR 0002, point 6)

- Only `http` and `https` pages open (`WebPage`).
- Removing a plugin forgets its accounts, given keys and keyring
  consent.
- The keyring consent per plugin, as a guard against unlock prompts.
- The hashes and the check at every load.
- The host operations, as helpers with no checks.

## The four plugins

- Drop the permission sections from their manifests.
- Read keys directly (files, keyring, variables) instead of through
  handles. Use the given keys' text.
- Drop `has_prefix` checks through the host; compare the text.
- Bump their versions. The coordinator commits the plugin repos.

## Tests

- Remove the tests of removed code.
- Keep or add tests for:
  - a given key reaching the call as text;
  - an update that installs without asking;
  - the full-access warning in the install dialog model;
  - removal still forgetting accounts.

## Comments
