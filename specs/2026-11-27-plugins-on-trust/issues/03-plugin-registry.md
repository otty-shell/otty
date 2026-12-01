# 03 The registry repository

Status: ready-for-agent

## Why

ADR 0002, point 2 (changed on 2026-12-01). A plugin has full access, so
what protects the user is that every version they can install was read
by the OTTY team and built by OTTY's CI from exactly that code. An author
must not be able to change a version once it is out: new code is only a
new version that goes through review again.

The registry has no signature of its own. OTTY's own releases come from
the same GitHub organization and are not signed either: whoever takes the
organization over can ship a bad OTTY, so a registry key would not add
protection (owner, 2026-12-01). If OTTY's releases are ever signed, the
registry gets signed the same way.

## What an author writes

The repository `otty-shell/plugins` has one file per plugin,
`plugins/<id>.toml`. The file name is the plugin id, so two plugins can
not share an id.

```toml
name = "Anthropic"
description = "Claude Code and Anthropic accounts in OTTY."
repository = "https://github.com/otty-shell/anthropic-plugin"

[[versions]]
version = "0.2.1"
commit = "9f1c…"   # the full 40-character commit in `repository`

[[versions]]
version = "0.2.0"
commit = "41aa…"
yanked = "Counts the limits wrong, update to 0.2.1"
```

- `yanked = "why"`: a version with a bug. OTTY does not install it and
  offers to update one that is installed.
- `blocked = "why"`: a harmful version. OTTY stops loading it at once,
  shows why and offers to remove it.
- The author writes no hashes, no contract versions and makes no GitHub
  release: OTTY's CI builds the files and reads the rest from them.

## A pull request

An author's pull request changes exactly one `plugins/<id>.toml`. The
check runs on `pull_request` (never `pull_request_target`), with a
read-only token and no secrets, because the build runs the plugin's own
code (`build.rs`, macros). It refuses the pull request unless:

- only one file under `plugins/` changed, and nothing else;
- existing versions are unchanged, except that `yanked` or `blocked` may
  be added;
- a new version is greater than every earlier one;
- the commit is on the default branch of `repository`;
- at that commit, `otty-plugin.toml` has the same `id` (the file name),
  `version` and `repository`, and an open source `license`;
- the plugin builds for `wasm32-wasip2` with `cargo build --locked
  --release`, with the toolchain of its `rust-toolchain.toml` if it has
  one.

It comments on the pull request with a link to the code diff from the
previous version's commit and the crates that changed in `Cargo.lock`, for
the person who reviews.

Files under `.github/` and anything outside `plugins/` are owned by the
owner (CODEOWNERS); the branch `main` takes changes only through pull
requests with the check passed.

## After the merge

A workflow on `main` has two jobs:

1. **Build**, with no permissions: build every version that has no
   release yet, the same way as the check, and collect what OTTY installs:
   `otty-plugin.toml`, the `.wasm` it names and every icon it names. Read
   the contract versions the `.wasm` exports (such as `agents.agent` 0.1)
   and keep them in `CONTRACTS`, a file of the release.
2. **Publish**, with `contents: write` and `pages: write`, which runs no
   plugin code:
   - create the release `<id>-v<version>` as a draft, attach the files and
     `SHA256SUMS` and `CONTRACTS`, then publish it. The repository has immutable releases
     on, so neither the files nor the tag can change after that;
   - build `registry.json` from all `plugins/*.toml` and the `SHA256SUMS`
     and `CONTRACTS` of each release, and deploy it to GitHub Pages:
     `https://otty-shell.github.io/plugins/registry.json`. It is deployed
     only after the releases, so it never names a file that is not there
     yet.

`registry.json` keeps no state between runs: everything comes from the
repository and the releases.

```json
{
  "download": "https://github.com/otty-shell/plugins/releases/download",
  "plugins": {
    "anthropic": {
      "name": "Anthropic",
      "description": "Claude Code and Anthropic accounts in OTTY.",
      "repository": "https://github.com/otty-shell/anthropic-plugin",
      "official": true,
      "versions": [
        {
          "version": "0.2.1",
          "contracts": { "agents.agent": "0.1", "agents.provider": "0.1", "language": "0.1" },
          "commit": "9f1c…",
          "files": { "otty-plugin.toml": "ab12…", "anthropic.wasm": "cd34…", "anthropic.svg": "ef56…" },
          "icon": "anthropic.svg"
        }
      ]
    }
  }
}
```

`official` is true for a repository under `otty-shell`. A file of a
version is at `{download}/{id}-v{version}/{name}`. `icon` (optional) is
the icon of the plugin's first part, agents first, the rule OTTY shows an
installed plugin by; it is written only when it is one of the version's
`files`. The Pages job downloads `otty-plugin.toml` of each release with
`SHA256SUMS` and `CONTRACTS`, and `index` reads the icon from it.

## The tool

The checks and the build of `registry.json` are the crate
`otty-plugin-registry` in OTTY (`crates/plugins/registry`, owner,
2026-12-01), so OTTY and the registry share one rule for the manifest,
the contracts and the format of `registry.json`; OTTY reads the catalog
with its types (issue 10). The workflows install it from the commit OTTY's
`main` branch is at when they run (`cargo install --git
https://github.com/otty-shell/otty --rev <commit of main>
otty-plugin-registry`; owner, 2026-12-01: no OTTY commit is pinned in the
registry) and do the git, build and GitHub steps themselves. Its commands and the formats of `SHA256SUMS` and `CONTRACTS`
are in its README.

Decided while building it:

- an old version may drop `yanked` only when it becomes `blocked`;
  `blocked` never goes away;
- no pre-release and no build metadata in versions;
- `repository` is written exactly as `https://github.com/<owner>/<repo>`;
- a blocked version is never built, since the build runs its code;
- a plugin with no published version yet is left out of `registry.json`;
- `registry.json` is read leniently: an unknown field or contract is
  skipped, so an older OTTY keeps reading a newer catalog.

## The three plugins

- Each repository drops its `release.yml`: the registry builds the files.
- Each gets a `rust-toolchain.toml` with an exact Rust version.
- The template and its README say how to add a plugin to the registry.

## Who pushes

The coordinator prepares and commits the registry repository and the
plugin repositories locally. The owner pushes, turns on immutable
releases and Pages (source: GitHub Actions) and sets the branch rules.

## Comments

- 2026-11-27: first version (one `plugins.toml`, files in authors'
  releases, hashes per tag).
- 2026-12-01 (owner): one file per plugin, CI on `main` builds and keeps
  the files in the registry's own immutable releases, `registry.json` on
  GitHub Pages, no signature, `blocked` as the kill switch. Install from a
  link that is not in the registry is removed (issue 10).
- 2026-12-01 (owner): the catalog shows each plugin's logo. Each version
  names its `icon`; OTTY downloads it from the release with the catalog,
  checks its SHA-256 and the icon rules, and keeps it in its cache by its
  hash. No plugin needs a new version.
