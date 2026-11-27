# Followups of the review of branch `agents` (2026-11-27)

Status: open

## What this is

The open issues of the review `specs/2026-11-25-agents-review` that are
not about the plugin model: bugs users can hit, architecture,
duplication and AGENTS.md rules. They moved here when ADR
`docs/adr/0002-plugins-on-trust.md` replaced the permission model, and
the plugin work moved to `specs/2026-11-27-plugins-on-trust`.

## How to work on an issue

- Every issue starts as `needs-triage`. Re-check it against ADR 0002
  after issue 02 of `specs/2026-11-27-plugins-on-trust`: the code may have
  moved, part of an issue may touch code that is gone, and issue 01 there
  may fix 01 and 02 here. Drop what no longer holds (say so under
  `## Comments`), then set the issue to `ready-for-agent`.
- Line numbers are at `3187214e`. Find the place again before changing it.
- Tests first (AGENTS.md), one issue per commit, the usual checks.

## Order

1. Bugs users can hit: 12 (found later, ready now), then 01–03.
2. Architecture: 04–05, then 06–08.
3. Duplication and rules: 09–11.

## Issues

| # | Issue | Axis | Was | Status |
|---|---|---|---|---|
| 01 | [Starting a session runs no plugin on the UI thread](issues/01-launch-off-ui-thread.md) | bug, arch | 11 | needs-triage |
| 02 | [Stopped plugin work keeps the plugin list](issues/02-stopped-work-keeps-plugins.md) | bug | 12 | needs-triage |
| 03 | [By project keeps folders with the same name apart](issues/03-by-project-same-folder-names.md) | bug | 13 | needs-triage |
| 04 | [Core crates build without wasmtime and the installer](issues/04-core-crates-without-engine.md) | arch | 14 | needs-triage |
| 05 | [Plugins core keeps snapshots, not live engine handles](issues/05-plugins-core-snapshots.md) | arch | 15 | needs-triage |
| 06 | [otty-agents without leftovers from before plugins](issues/06-otty-agents-cleanup.md) | arch, dup | 17 | needs-triage |
| 07 | [Agents core grouped, one save path](issues/07-agents-core-structure.md) | arch, dup | 18 | needs-triage |
| 08 | [Binary and io crates without copies of plugin data](issues/08-binary-and-io-copies.md) | arch, dup | 19 | needs-triage |
| 09 | [Repeated UI blocks move to the kit](issues/09-ui-blocks-to-kit.md) | dup | 20 | needs-triage |
| 10 | [View models: one rule, one place](issues/10-view-model-rules.md) | dup, rules | 21 | needs-triage |
| 11 | [Small rule fixes](issues/11-small-rule-fixes.md) | rules | 22 | needs-triage |
| 12 | [The zsh integration keeps the user's zsh files and folders](issues/12-zsh-integration-zdotdir.md) | bug | new | ready-for-agent |
