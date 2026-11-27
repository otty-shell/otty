# 07 Removing a plugin forgets its accounts and keys

Status: done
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

## Level (ADR 0001)

A hole for **Limited** parts too: a provider part needs only a key handle
and a declared host to send the key away. So it is a bug.

## Decision (owner, 2026-11-27)

Variant A, as VS Code does with `SecretStorage`: removing a plugin forgets
everything OTTY keeps for it. Binding to the plugin's source (variant B)
was rejected: more code for the rare case of a reinstall.

The keyring consent is given per plugin, and asked only of a plugin whose
parts declare a keyring entry.

## What to build

1. On removal of a plugin, drop from `agents.json` its saved accounts, the
   keys the user gave them (`given_keys`), and its keyring consent, next to
   its own logins (`forget_plugin`). The keys stay in the system keyring
   and in the agents' files: they are the user's. A reinstalled plugin asks
   again.
2. Keyring consent per plugin: `agents.json` keeps the ids of the plugins
   the user allowed, instead of one `keyring_allowed` flag (no
   compatibility with the old file: Agents mode is unreleased). The
   keyring dialog names the parts of the plugins not yet allowed, and Allow
   allows those plugins. The plugin engine lets only allowed plugins read
   the keyring (per plugin instead of `set_keyring_allowed(bool)`); the SDK
   test host follows.
3. A plugin installed later that declares a keyring entry is asked; one
   that was allowed before is not asked again.
4. Tests first: removal drops accounts, given keys and consent; a plugin
   with the same id installed after removal gets no key handle; consent of
   one plugin does not let another read; a new plugin with a keyring entry
   brings back the dialog.

## Comments

Coordinator, 2026-11-27: done.

- `SavedProfiles::without_plugin` drops the plugin's accounts (with
  `given_keys`), its own logins and its keyring consent. It is called from
  `removed_plugin::forget` in the Agents core, which also takes the
  keyring back from the engine at once.
- `agents.json` keeps `keyring_allowed_plugins`. The engine gets only the
  plugins that are allowed and have an active part that declares a
  keyring entry (`PluginEngine::set_keyring_plugins`).
- Left as before: a plugin removed before `agents.json` was read can not
  be forgotten in the file; the keyring is still taken back.
