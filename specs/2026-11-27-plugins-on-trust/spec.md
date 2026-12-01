# Plugins on trust (2026-11-27)

Status: open

## What this is

The work that ADR `docs/adr/0002-plugins-on-trust.md` (owner, 2026-11-27)
asks for. Read the ADR first: it says why, and what others do.

In short:

- plugins get full access, like VS Code, Cursor and Zed: no permissions
  in the manifest, no checks in the host, no key handles;
- a registry repository decides what can be installed (every version a
  reviewed pull request with its commit, built by the registry's CI into
  immutable releases, SHA-256 of every file, yanked and blocked versions);
- all plugins run in one plugin process, so a plugin that crashes, hangs
  or eats memory takes down only that process;
- the contract is frozen per version, with two renames before the first
  release;
- every agent plugin has wasm, because OTTY sees an agent's sessions
  only through code that reads its files (issue 05, dropped).

The work before this is the review `specs/2026-11-25-agents-review`
(closed). Its open issues that do not belong here moved to
`specs/2026-11-27-agents-review-followups`.

## How to work on an issue

- Tests first (AGENTS.md), one issue per commit, the usual checks.
- Agents mode is unreleased: no migrations and no compatibility with old
  files or formats.
- Each change to the plugin repos (`../otty-plugin-anthropic`,
  `../otty-plugin-openai`, `../otty-plugin-opencode`,
  `../otty-plugin-template`) is made in the same issue. Their tests run
  against the local SDK with
  `cargo test --config 'patch."https://github.com/otty-shell/otty".otty-plugin-sdk.path="<repo>/crates/plugins/sdk"'`.
- An issue with `Status: needs-triage` waits for an owner decision.

## Order

01 first, so the plugin process protects OTTY before the checks go away.
Then 02 to 07 in order, then the followups spec, then 08, then 09.

## Issues

| # | Issue | Status |
|---|---|---|
| 01 | [All plugins run in one plugin process](issues/01-one-plugin-process.md) | done |
| 02 | [No permission model: plugins have full access](issues/02-no-permission-model.md) | done |
| 03 | [The registry repository](issues/03-plugin-registry.md) | ready-for-agent |
| 04 | [Contract names: `read-usage` and `read-spend`](issues/04-contract-renames.md) | done |
| 05 | [An agent may be a manifest alone](issues/05-manifest-only-agent.md) | wontfix |
| 06 | [Commands start directly with the login shell's environment](issues/06-commands-start-directly.md) | done |
| 07 | [OTTY's own robustness](issues/07-otty-robustness.md) | done |
| 08 | [OTTY's state in one SQLite database](issues/08-state-in-sqlite.md) | done |
| 09 | [Export and import of settings, quick launches and pinned modes](issues/09-export-import.md) | done |
| 10 | [OTTY installs and updates plugins from the registry](issues/10-catalog-from-registry.md) | ready-for-agent |
