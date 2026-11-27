# Review of branch `agents` (2026-11-25)

Status: closed (2026-11-27)

ADR `docs/adr/0002-plugins-on-trust.md` replaced the permission model this
review worked on.

- Its work goes on in `specs/2026-11-27-plugins-on-trust`, which also
  undoes the permission parts of issues 01, 02, 04, 09 and 10.
- The other open issues moved to `specs/2026-11-27-agents-review-followups`.
- This folder stays because code comments cite its issues. The moved
  issues are stubs that point to their new place.

## What this is

A review of branch `agents` against `main` (merge base `5c0d0dc`, HEAD
`3187214e`, 208 commits, about 133k lines). The owner asked for it on
2026-11-25 to fix the findings step by step. Eight read-only reviewers
read the code; the coordinator checked the most serious findings by hand
(marked "checked" in the issues).

The review did not compare the code with the older specs: the code
deliberately went its own way and the owner likes how it works now.
Coverage was not part of it.

Axes: security (for a local desktop app), architecture boundaries, code in
the wrong place or crate, duplicated code and UI components, AGENTS.md
rules.

## Security model

ADR `docs/adr/0001-plugin-security-model.md` (owner, 2026-11-26, superseded
by 0002 on 2026-11-27): the main
protection is trust in the plugin's source; permissions describe and
refuse the undeclared; OTTY shows each part as Limited or Full access and
does not add containment rules for holes only a Full access part can use.
Judge the security issues below by that.

## How to work on an issue

- Line numbers are at `3187214e`; the code may have moved. Find the place
  again before changing it, and drop a finding that no longer holds.
- Tests first (AGENTS.md), one issue per commit, the usual checks.
- An issue with `Status: needs-triage` waits for an owner decision written
  in its "Open question" section; `ready-for-agent` can start.
- When a finding turns out wrong, say so under `## Comments` and skip it.

## Order

1. Security that breaks the plugin promises: 01–07, 23.
2. Bugs users can hit: 11–13.
3. The rest of security: 08–10.
4. Architecture: 14–16, then 17–19.
5. Duplication and rules: 20–22.

## Issues

| # | Issue | Axis | Status |
|---|---|---|---|
| 01 | [Commands from plugins are checked against the manifest](issues/01-plugin-commands-checked.md) | security | done |
| 02 | [`key.has-prefix` can not spell out a key](issues/02-key-prefix-oracle.md) | security | done |
| 03 | [SQLite key databases are key files](issues/03-sqlite-key-databases-are-key-files.md) | security | wontfix |
| 04 | [Updates compare permissions, not their words](issues/04-permission-diff-by-structure.md) | security | done |
| 05 | [Commands are safe in every login shell](issues/05-shell-quoting.md) | security | moved |
| 06 | [Only https pages open](issues/06-only-https-pages-open.md) | security | done |
| 07 | [Removing a plugin forgets its accounts and keys](issues/07-removed-plugin-forgets-keys.md) | security | done |
| 08 | [Limits on what a plugin call may use](issues/08-plugin-call-limits.md) | security | moved |
| 09 | [Links and folders can not lead outside the permissions](issues/09-links-and-folders.md) | security | done |
| 10 | [Full access is shown, permission words say what they allow](issues/10-honest-permission-words.md) | security | done |
| 11 | [Starting a session runs no plugin on the UI thread](issues/11-launch-off-ui-thread.md) | bug, arch | moved |
| 12 | [Stopped plugin work keeps the plugin list](issues/12-stopped-work-keeps-plugins.md) | bug | moved |
| 13 | [By project keeps folders with the same name apart](issues/13-by-project-same-folder-names.md) | bug | moved |
| 14 | [Core crates build without wasmtime and the installer](issues/14-core-crates-without-engine.md) | arch | moved |
| 15 | [Plugins core keeps snapshots, not live engine handles](issues/15-plugins-core-snapshots.md) | arch | moved |
| 16 | [One copy of the host operations for OTTY and the SDK test host](issues/16-shared-host-operations.md) | dup, arch | wontfix |
| 17 | [otty-agents without leftovers from before plugins](issues/17-otty-agents-cleanup.md) | arch, dup | moved |
| 18 | [Agents core grouped, one save path](issues/18-agents-core-structure.md) | arch, dup | moved |
| 19 | [Binary and io crates without copies of plugin data](issues/19-binary-and-io-copies.md) | arch, dup | moved |
| 20 | [Repeated UI blocks move to the kit](issues/20-ui-blocks-to-kit.md) | dup | moved |
| 21 | [View models: one rule, one place](issues/21-view-model-rules.md) | dup, rules | moved |
| 22 | [Small rule fixes](issues/22-small-rule-fixes.md) | rules | moved |
| 23 | [Installed plugin files are checked at every load](issues/23-installed-files-checked-at-load.md) | security | done |

## What the review found sound

- Paths: `..` refused, links leaving the globs refused on reads, `/./` and
  `//` caught by the real-path check.
- HTTP: https only, no redirects, user names in URLs refused, 8 MiB and
  30 s per request.
- SQLite: `ATTACH` denied, read-only statements only, no extensions, key
  columns read as NULL.
- Install: plain file names, one download checked and installed from the
  same bytes, hash per tag, no downgrade on update, atomic
  `plugins.json`, SVG icon check.
- No agent- or provider-specific Rust in `otty-agents`; it reads no
  environment and has no app dependencies.
- New crates have READMEs; new dependencies carry a comment; no new
  `allow(clippy::disallowed_*)`; kit components stay generic; 974 i18n
  keys match in all 10 languages.

## Comments
