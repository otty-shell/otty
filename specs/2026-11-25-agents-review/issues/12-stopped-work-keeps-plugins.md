# 12 Stopped plugin work keeps the plugin list

Status: ready-for-agent
Severity: medium (checked by the coordinator)

## Problem

In `crates/app/features/plugins/io/src/work.rs:157, 188, 241` the fallback
of reload, reinstall and the update check, used when the thread panics or
can not start, answers with an empty plugin list (`Vec::new()`).
`plugins/core/src/reducer.rs:456` (`take_plugins`) sees a changed list,
empties Plugins mode and sends `LoadParts([])`: every agent and provider
part unloads until restart. The hourly update check runs this path.

The same fallback carries an English sentence,
"The work on the plugins stopped before it finished", inside
`InstallError::Disk` (`work.rs:251`); `words.rs:83` shows it untranslated
in every language. Also `words.rs:89` (`needs_newer_otty`) gets its detail
by splitting the English error text at parentheses.

## What to build

1. The fallback means "list unknown" (`Option<Vec<ListedPlugin>>`, `None`
   keeps the current list), or reads `shared.plugins()` again.
2. An `InstallError::Stopped` variant with an i18n key; `NeedsNewerOtty`
   carries its version as data.
3. Tests: a stopped reload keeps the list and the loaded parts.

## Comments
