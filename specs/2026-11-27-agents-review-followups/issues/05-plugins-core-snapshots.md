# 05 Plugins core keeps snapshots, not live engine handles

Status: done

Moved from issue 15 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: medium

## Problem

The Plugins core state holds live shared handles, not plain values:

- `PartHealth` (shared counters, `crates/plugins/host/src/part_health.rs:23-24`)
  and `PluginLog` in `RunningPlugin`
  (`crates/app/features/plugins/core/src/types.rs:90-101`). The plugin
  process now sends the log as messages
  (`crates/plugins/process/src/running_plugin.rs:2, 24`), but the mode
  still reads the handle;
- `ProcessHealth` (`crates/plugins/process/src/process_health.rs:21-23`),
  added by plugins-on-trust 01, which says whether the plugin process
  stopped.

The reducer calls `health.try_again()` (`reducer.rs:369`, in `try_again`
at `:353-372`), which changes the running part outside an Outcome. The
model reads `running.log.text()` (`model/mod.rs:107-110`) and
`state.process().stop()` (`model/side_panel.rs:53`). Both change with no
message, so the page is not a function of its state.

## What to build

1. The io crate keeps a snapshot of each running plugin: the log text,
   and the paused state and last failure of each part. It also keeps
   whether the plugin process stopped and why. It refreshes the snapshot
   with a message, and the core state holds only these plain values.
2. The reducer returns `PluginsOutcome::TryAgain { plugin, part }`, and
   the io crate calls `try_again`.
3. Tests for the reducer: Try again gives the Outcome and changes no
   handle, and a new snapshot message changes what the page shows.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07. Rewritten: the log is no longer filled by a pipe thread;
  the plugin process sends it (01). `ProcessHealth`, a live handle added
  by 01, is added.
- 2026-11-28: done. `PluginsWatch` in `otty-app-plugins-io` keeps the
  handles. The binary asks it after every update (`finish_update`, as it
  does for the right panel of Containers) and sends
  `PluginsIntent::Snapshot` only when something changed. The handles
  change during plugin calls, and each call's answer is an update, so the
  page is as fresh as before without a timer. A log is read again only
  when its `LogListener` reports a write. `PluginsIntent::Running` is now
  `Loaded { failed }`, `WatchProcess` is gone, and `ReadAgain` became
  `TryAgain`.
