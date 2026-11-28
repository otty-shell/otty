# 02 No permission model: plugins have full access

Status: done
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
- The import allowlist (`crates/plugins/host/src/imports.rs`): a plugin
  still reaches the system only through OTTY's host operations, never
  through `wasi:filesystem` or other WASI parts. So OTTY still sees what
  a plugin does: its log, the deadlines of its calls, its waits.

## Keys without handles: what it means

A plugin still asks the host for everything. Only the handles and the
refusals go away. For example, the OpenAI plugin needs the token in
`~/.codex/auth.json`:

- today `files.read` refuses that file; the plugin calls `keys.open`,
  gets a handle, and can only ask the host about it (`has-prefix`) or
  pass it to `http.send`, which puts the text in for it;
- after this issue the plugin calls `files.read`, parses the JSON itself
  and puts the token into the `http.send` header; a prefix check is a
  plain `starts_with`.

The `keys` interface and `read-json-with-keys` leave the WIT, and
`keyring.read` gives the entry's text.

## After 01

Issue 01 (`e7b1ba61`) put the plugins in the plugin process
(`crates/plugins/process`). This issue also covers what it added:

- **Requests only for permissions.** Remove `Request::CheckStart` (the
  `starts` rules; `StartCheckError::Refused`, `StartRefusal`, the call in
  `crates/agents/src/part_need.rs`) and `Request::ReadsWholeFolder` (the
  default folder inside the `read` masks; the call in
  `crates/agents/src/plugin_agent.rs`).
- **`ListFiles` stays without masks.** It finds the session places
  (`crates/agents/src/plugin_places.rs`) and gives every file that matches
  the glob.
- **Given keys stay text.** Today they cross the channel as text and
  become key handles in the process (`batch_thread.rs`, `key_sources`,
  `KeySource::Given`). They now go into the call as text. `GivenKey`
  still hides the key in its debug output.
- **Whether a part exists.** `RunningPlugin::start_calls` looks at
  `manifest.permissions_of(part)`. It must look at the manifest's parts,
  or every call fails with `UnknownPart`.
- **Keyring consent.** `Request::SetKeyringPlugins` now means "these
  plugins may read the keyring", not "may read the entries they
  declare". The 120 s wait of a keyring read stays.
- **Protocol version.** The messages change, so bump the protocol version
  in `BUILD_ID` by hand.
- **Tests of the process.** The test manifest in
  `crates/plugins/process/src/testing.rs` has
  `[agents.agent.permissions]`, and `tests/restart.rs` calls
  `check_start`. Rewrite them.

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

Report of the work, 2026-11-28 (`8db98c53`; plugin repos: anthropic
0.2.21, openai 0.2.20, opencode 0.1.14, template 0.1.14):

- **Keyring consent.** An agent part names its keyring services in
  `keyring = [...]`. It only tells OTTY which plugins to ask consent
  for; the host checks no service.
- **Folder variable.** `folder_env` sits on the agent part in place of
  `permissions.env`; provider `logins` keep `agent`, `folder_env` and
  `log_in`.
- **SDK.** `sha2` and `base64` moved from the test host's dependencies to
  the SDK's own (same versions), so `keys::fingerprint` and
  `keys::jwt_claims` run inside plugins.
- **Anthropic probe cleanup** limits itself: it only empties a project
  folder whose name ends with `-otty-agent-probe`.
- **`not-allowed` stays** for the keyring before consent, `http://`
  sites, SQL that is not read-only and turned-off programs.
- **No version bump** of the WIT package or the SDK crate (unreleased).
- **Plugin lock files** still pin the SDK at git `6fd2c16a`; run
  `cargo update -p otty-plugin-sdk` in each plugin repo after OTTY is
  pushed.
