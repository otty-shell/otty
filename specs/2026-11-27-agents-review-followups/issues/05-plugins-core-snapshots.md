# 05 Plugins core keeps snapshots, not live engine handles

Status: needs-triage

Moved from issue 15 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: medium

## Problem

The Plugins core state holds live engine handles: `PartHealth` (shared
counters) and `PluginLog` (filled by a pipe thread)
(`crates/app/features/plugins/core/src/types.rs:93-95`). The reducer calls
`health.try_again()` (`reducer.rs:364`), which changes the running engine
outside an Outcome, and the model reads `running.log.text()`
(`model/mod.rs:122`), which changes with no message, so the page is not a
function of its state.

## What to build

The io crate keeps a snapshot (log text, paused state and last failure per
part) and refreshes it with a message; the reducer returns
`PluginsOutcome::TryAgain { plugin, part }` and io calls `try_again`.
Tests for the reducer.

## Comments
