# 07 Removing a plugin forgets its accounts and keys

Status: ready-for-agent
Severity: medium

## Problem

Removing a plugin (`crates/plugins/releases/src/installer.rs:185-205`,
`agents/core/src/own_login_actions.rs:91-110` `forget_plugin`) removes only
its own logins. Saved accounts and their `given_keys` stay in
`agents.json`, keyed by (plugin id, account id)
(`crates/agents/src/saved_profiles/saved_accounts.rs:33`).

Scenario: the user removes the official `anthropic` plugin and later
installs a community plugin with the id `anthropic`. It reports an account
with the same id and receives handles to the admin key the user gave the
official plugin; it can send it to its own declared host.

Also: the keyring permission is one saved boolean
(`agents/core/src/keyring.rs:62-76`); any part that later declares a
keyring service gets it without asking.

## What to build

1. On removal drop the plugin's saved accounts and given keys (or bind them
   to the plugin's source, so a plugin from another source does not match).
2. Keyring permission per plugin source, not one flag.
3. Tests for both.

## Comments
