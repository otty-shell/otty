# Followups of the review of branch `agents` (2026-11-27)

Status: open

## What this is

The open issues of the review `specs/2026-11-25-agents-review` that are
not about the plugin model: bugs users can hit, architecture,
duplication and AGENTS.md rules. They moved here when ADR
`docs/adr/0002-plugins-on-trust.md` replaced the permission model, and
the plugin work moved to `specs/2026-11-27-plugins-on-trust`.

## How to work on an issue

- All issues were re-checked on 2026-11-28 against `06a5af23`, after
  plugins-on-trust 01, 02, 04, 06 and 07. What no longer held was dropped
  (each issue says why under `## Comments`), and line numbers are at
  `06a5af23`. Find the place again before changing it.
- Tests first (AGENTS.md), one issue per commit, the usual checks.

## Order

1. Bugs users can hit: 12 first (owner, 2026-11-28: a stale `ZDOTDIR`
   also breaks the kept login environment of plugins-on-trust 06), then
   02–03, then 13.
2. Architecture: 04–05, then 06–08.
3. Duplication and rules: 09–11.

## Issues

| # | Issue | Axis | Was | Status |
|---|---|---|---|---|
| 01 | [Starting a session runs no plugin on the UI thread](issues/01-launch-off-ui-thread.md) | bug, arch | 11 | done |
| 02 | [Stopped plugin work keeps the plugin list](issues/02-stopped-work-keeps-plugins.md) | bug | 12 | done |
| 03 | [By project keeps folders with the same name apart](issues/03-by-project-same-folder-names.md) | bug | 13 | done |
| 04 | [Core crates build without wasmtime and the installer](issues/04-core-crates-without-engine.md) | arch | 14 | done |
| 05 | [Plugins core keeps snapshots, not live engine handles](issues/05-plugins-core-snapshots.md) | arch | 15 | done |
| 06 | [otty-agents without leftovers from before plugins](issues/06-otty-agents-cleanup.md) | arch, dup | 17 | done |
| 07 | [Agents core grouped, one save path](issues/07-agents-core-structure.md) | arch, dup | 18 | done |
| 08 | [Binary and io crates without copies of plugin data](issues/08-binary-and-io-copies.md) | arch, dup | 19 | ready-for-agent |
| 09 | [Repeated UI blocks move to the kit](issues/09-ui-blocks-to-kit.md) | dup | 20 | ready-for-agent |
| 10 | [View models: one rule, one place](issues/10-view-model-rules.md) | dup, rules | 21 | ready-for-agent |
| 11 | [Small rule fixes](issues/11-small-rule-fixes.md) | rules | 22 | ready-for-agent |
| 12 | [The zsh integration keeps the user's zsh files and folders](issues/12-zsh-integration-zdotdir.md) | bug | new | done |
| 13 | [Kept login environments do not wait for each other](issues/13-login-env-copies-do-not-wait.md) | bug | new | done |
| 14 | [Agents core builds without the engine](issues/14-agents-plugin-crate.md) | arch | new | done |
| 15 | [Errors one way](issues/15-errors-one-way.md) | rules | new | done |
| 16 | [Typed errors across the plugin process](issues/16-typed-errors-across-the-process.md) | rules | new | done |
| 17 | [The errors that cross the plugin process live in otty-plugin-types](issues/17-process-errors-in-types.md) | rules | new | ready-for-agent |
