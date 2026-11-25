# 27 Installing or updating a plugin shows its progress

Status: ready
Blocked by: 26

## Why

Owner, 2026-11-25: installing a plugin from its repository gives no sign
of what is happening; the owner wants a progress bar while it installs.

## What to build

1. **Steps the installer reports.** Installing or updating from a
   repository (`crates/plugins/releases`: listing the releases, picking
   one, downloading each file, checking the `.wasm`, compiling, putting
   it in place) and from a folder (reading, checking, compiling, putting
   in place) reports where it is: the step, and for a download the bytes
   received and the total when the server tells it (`Content-Length`).
   Keep it simple: a progress callback or a channel from the install
   work to the app (`crates/app/features/plugins/io/src/work.rs`), no
   new dependency.
2. **What the user sees.** Where the install runs today (the Add plugin
   dialog after Install, the update dialog after Update, Reload and
   Reinstall), the button row shows a kit progress bar
   (`otty-ui-kit` `ProgressBar`, determinate during a download, else the
   kit's indeterminate line, `progress_line`, if it fits better) with one
   line under it: "Checking releases…", "Downloading anthropic.wasm,
   1.2 of 4.7 MB", "Checking the plugin…", "Installing…". The dialog's
   buttons are off while it runs, and a failure shows its reason as today.
   The result notification stays as it is.
3. Words in all ten languages (commas, no semicolons, no middle dots);
   the Plugins docs say what the user sees.

## Done when

- Tests first: the installer reports its steps in order for a release
  and for a folder, with byte counts during a download; the install
  dialog shows the bar and the line of the current step and turns its
  buttons off while it runs; a failure ends the progress and shows the
  reason.
- The checks of `AGENTS.md` pass.

## Comments
