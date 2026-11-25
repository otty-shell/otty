# 23 Installed plugin files are checked at every load

Status: ready-for-agent
Severity: high (found 2026-11-25 while discussing issue 01)

## Problem

A plugin is two files in its folder under OTTY's data folder
(`<data>/plugins/<id>/`): the manifest `otty-plugin.toml` and the
`.wasm`. At install OTTY checks both and records their SHA-256 per release
tag in `plugins.json` (`releases/src/plugins_file.rs:106`), with the
permission lines the user granted.

At every start OTTY reads the manifest from disk and loads the plugin with
whatever it says (`crates/app/features/agents/io/src/plugin_parts.rs:110-140,
226`): it does not compare the files with the recorded hashes, nor the
manifest's permissions with the granted ones.

Scenario: a plugin whose manifest allows writing under a glob that covers
OTTY's data folder (`~/.local/share/**`, `~/**`), or any other program of
the user, rewrites `otty-plugin.toml` with wider permissions (a new
`starts` rule with `sh -c`, a new host, more key fields). On the next start
OTTY loads it with them, and the user was never asked.

Nothing refuses a permission glob that covers OTTY's own config and data
folders (`manifest/src/permissions/check.rs`).

## What to build

1. At load, compare the manifest and the `.wasm` with the hashes recorded
   in `plugins.json` (local plugins too: record them at install and at
   Reload). A mismatch: the plugin is not loaded, a need "The files of
   plugin {name} changed outside OTTY" with Reinstall and Remove, and a
   notification that opens it (as in issue 01).
2. Also compare the manifest's permissions with the granted ones (the
   structured form from issue 04); any difference is the same mismatch.
3. Refuse, at check time, any read/write/remove path inside OTTY's own
   config and data folders (plugins, `plugins.json`, `agents.json`, the
   compiled cache), whatever the globs say.
4. Tests for each.

## Where the hashes come from (owner decision 2026-11-25: keep TOFU)

OTTY computes the SHA-256 of the files it downloads at the first install
of a tag and trusts them from then on ("trust on first use", like
`ssh` `known_hosts`): a later download of the same tag must give the same
bytes (`releases/src/choose.rs:153`), and with this issue the files on
disk must match at every load. No author checksums and no signatures for
now; a new version from a taken-over repository is an ordinary update.

## Why not put the manifest inside the `.wasm`

The manifest stays a separate file: OTTY reads it before downloading the
`.wasm` (up to 20 MB) to show the permissions, and a `.wasm` on disk can be
changed just as easily as a `.toml`. What protects the plugin is the hash
check at load, wherever the manifest lives.

## Comments
