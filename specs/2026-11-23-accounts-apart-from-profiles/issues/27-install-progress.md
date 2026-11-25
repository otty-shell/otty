# 27 Installing or updating a plugin shows its progress

Status: done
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

- 2026-11-25, done. `otty-plugin-releases` has `InstallStep` (listing
  releases, downloading a file with the bytes that came and the size when
  the server tells it, reading a folder, checking, compiling, putting in
  place) and `Installer::with_steps`, which sends each step of the work
  it runs to a callback. `HttpClient::get` now gives an `HttpBody` (a
  reader and the `Content-Length`), and the crate reads it within the size
  limit, reporting each 64 KiB: mockall can not mock a closure argument,
  and this way the counting is tested with the made-up GitHub. In
  `otty-app-plugins-io` each work runs on its own thread as before and
  streams `PluginsIntent::Progressed` before its answer, through one
  `Task::stream`, the way the image pull of Containers mode streams; the
  daily update check sends no steps. The mode keeps the last step while
  a dialog waits or while Reload, Reinstall or Check for updates of a
  page runs (Check for updates too, since it may install). The kit has no
  indeterminate bar, so a step with no size shows the kit `Spinner`
  before its line, and a download with a size the kit `ProgressBar` over
  its line, both before the buttons of the dialog, which are off, or
  under the buttons of the page. The `.wasm` downloads after Next, while
  the release is picked, so the Add plugin dialog shows the steps too.
  Sizes are "2 kB" under a megabyte, else "1.2 MB".
