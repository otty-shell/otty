# 02 Stopped plugin work keeps the plugin list

Status: done

Moved from issue 12 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: medium (checked by the coordinator)

## Problem

In `crates/app/features/plugins/io/src/work.rs:148, 179, 232` reload,
reinstall and the update check have a fallback for when their thread
panics or can not start. That fallback answers with an empty plugin list
(`Vec::new()`). `plugins/core/src/reducer.rs:431` (`take_plugins`) then
sees a changed list (`:437`), empties Plugins mode and sends
`LoadParts([])`. Every agent and provider part unloads until restart.
The update check runs every hour (`plugins/core/src/lib.rs:100`). Its
fallback (`work.rs:232`) gives the empty list even when no check was due.

Compiling a plugin now runs in the plugin process, so a panic in this
thread is less likely than before. A panic or a thread that can not
start still empties the list.

The same fallback puts an English sentence,
"The work on the plugins stopped before it finished", inside
`InstallError::Disk` (`work.rs:241-246`). `words.rs:85` shows it through
`_ => error.to_string()`, untranslated in every language. Also
`words.rs:89-101` (`needs_newer_otty`) gets its detail by splitting the
English error text at the parentheses: `InstallError::NeedsNewerOtty` is
still a `String` (`crates/plugins/releases/src/error.rs:39`, made at
`package.rs:257` and `installer/updates.rs:121`).

## What to build

1. The fallback means "list unknown" (`Option<Vec<ListedPlugin>>`, `None`
   keeps the current list), or reads `shared.plugins()` again.
2. An `InstallError::Stopped` variant with an i18n key; `NeedsNewerOtty`
   carries its version as data.
3. Tests: a stopped reload keeps the list and the loaded parts.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07. Every point still holds; only the line numbers changed.
- 2026-11-28: done. Reload, Reinstall and the update checks answer
  `None` for the plugin list when their work stops (point 1, the
  `Option`), and the mode keeps its list and loaded parts. A stopped
  Check for updates says it failed; a stopped hourly check says nothing,
  as one that was not due. `InstallError::Stopped` has the key
  `plugins_error_stopped`. `NeedsNewerOtty` carries the contract and its
  version, and `tpl_plugins_error_needs_newer_otty` takes `{contract}`
  and `{version}`; `plugins_needs_newer_otty` was only the fallback of
  the text split and is gone.
