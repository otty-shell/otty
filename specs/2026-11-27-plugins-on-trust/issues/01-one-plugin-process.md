# 01 All plugins run in one plugin process

Status: done

## Why

ADR 0002, point 3. Today wasmtime and the host operations run inside
OTTY's own process. WASM already catches a plugin's panics, endless
loops and wasm memory growth. It does not catch what OTTY's host code
does for a plugin:

- a huge SQLite answer or a walk of the whole disk;
- running out of native memory, which aborts the process;
- a crash in C code (SQLite) or in wasmtime;
- a host call that never returns (a FIFO, a slow site).

Any of these takes every terminal tab down, or stops plugin work without
a word. A panic in host code kills the plugin work thread
(`crates/app/features/plugins/io/src/work.rs`), and nothing catches it.

## What to build

1. **The plugin process.** It is the same binary, started as
   `otty --plugin-host`. `crates/app/otty/src/main.rs` checks the
   argument before starting iced. The process runs wasmtime with the
   plugin engine (`crates/plugins/host`, `PluginEngine`, `LoadedPlugin`,
   `CalledPart`) and all host operations.
2. **One process for all plugins.** Each plugin keeps its own wasmtime
   `Store`, wasm memory cap and call deadline, as now. The owner refused
   one process per plugin.
3. **The channel.**
   - It is the child's stdin and stdout, carrying length-prefixed JSON
     (`serde_json`).
   - OTTY → process: calls of the contract, each with the plugin id, the
     part and a request number. Process → OTTY: answers with the same
     number, and events (plugin log lines, progress, install steps).
   - There is no bus and no socket on disk.
   - The process writes nothing else to stdout; its own logging goes to
     stderr.
4. **The seam in OTTY.**
   - `otty-agents` (`crates/agents/src/registry.rs`, the plugin agents
     and providers) and the plugins io crate must talk to a client of
     the process instead of `LoadedPlugin` / `CalledPart`.
   - Keep the client's API the same shape where that is simple, so that
     the agents code changes little.
   - Find every place that calls into a plugin, including launch,
     `log-in`, needs, the keyring allowance and the program paths.
5. **Watching the process.**
   - A call that passes its deadline by a margin (2× the deadline of its
     kind, `CallKind` in `calls.rs`) kills and restarts the process.
   - So does a process that exits or stops answering.
   - After a restart the plugins load again from the compile cache.
   - The calls that were running fail with a clear error, so the part
     counts a failure as today.
   - OTTY remembers whose call was running at each crash or kill. After 3
     in a row for one plugin it pauses that plugin and shows it in
     Plugins mode with the reason. The others keep working.
   - No OS memory limit on the process (owner, 2026-11-27): VS Code
     and Zed have none either. The wasm memory cap of each `Store`
     stays.
6. **Tests.**
   - The channel's framing and request matching.
   - Restart on exit, on a hung call and on a crash, using a test child
     process, not the real plugins.
   - The culprit is paused and the others are not.
   - A panic in a host operation does not stop plugin work.

## Notes

- Hidden terminals (`call_terminals.rs`) and the keyring run inside the
  plugin process.
- Review followups 01 (launch on the UI thread) and 02 (stopped work
  keeps the plugin list) touch the same code. Fix them here if the new
  seam makes that natural, and say so in the report.
- New dependencies only after asking the owner.

## Comments

Owner decisions, 2026-11-27, before the work started:

- **Same binary.** The plugin process is `otty --plugin-host`, not a
  second binary. Its code lives in a crate that does not depend on iced,
  so the process loads no window, GPU or font code; `main.rs` only reads
  the argument (`std::env::args`, no `clap` for one flag) and calls the
  window or the plugin process. The report gives the RSS of the plugin
  process with the three official plugins loaded.
- **JSON over the channel.** Both sides are one build of one binary, so
  the messages are plain Rust types with serde, shared by both sides; no
  protobuf and no schema files. Each message is a 4-byte length, then
  JSON.
- **Named calls.** A closure cannot cross a process, so each call of the
  contract becomes a named message (`Call::ReadLimits` and so on), and
  the client answers it on the calling thread, blocking, as today.
- **No memory limit**, see point 5.

Owner decisions, 2026-11-27, during the work (after the second review):

- **A. Strikes are a sliding window per plugin.** Three stops with a
  plugin as the certain culprit within five minutes pause it, whatever it
  answered between them. The limit of the process stays: three stops with
  no certain culprit within five minutes stop the restarts until Restart
  plugins. Certain stops count per plugin, uncertain ones for the process,
  so no restart loop runs for ever. The one-at-a-time rule for suspects
  stays.
- **B. The plugins load in the background at start.** The window opens at
  once; the data of agents and providers shows when the loads finish.

Report of the work, 2026-11-27 (final, after two reviews and the
comparison with VS Code `e433f256`):

- **Built.** `otty-plugin-process` (`crates/plugins/process`, no `iced`):
  the messages (`message.rs`, serde), the framing (4-byte big-endian
  length, then JSON, at most 64 MiB a message), the process side
  (`serve`) and OTTY's client (`client.rs` and `client/`: the state and
  the stop handling, the running process and its clock, the plugins told
  again at each start, how a stop reads, the threads of the channel):
  `PluginProcess`, `RunningPlugin` in place of `LoadedPlugin`,
  `CallBatch`/`AgentCalls`/`ProviderCalls` with the same methods as
  before, and `CalledPart`, moved out of the host. Each call of the
  contract is a named message answered on the calling thread.
  `otty-app-plugin-host` is `otty --plugin-host`: the engine with the
  login shell programs and hidden terminals. `main.rs` reads the flag
  with `std::env::args` before iced starts.
- **The process.** Its read loop only hands requests on: loads one at a
  time on a loader thread, calls on a thread per batch, every other
  request of a plugin on a thread of its own, each waiting for its own
  plugin's load only. A panic in a host operation, or while a batch
  opens, fails only its request; an answer too large for a frame is
  refused at once. Its stderr is OTTY's own (inherited), so what it logs,
  even a failed allocation, shows in OTTY's terminal or journal. It leads
  a process group of its own. On Linux it asks to die with OTTY
  (`PR_SET_PDEATHSIG`, started from one long-lived spawner thread) and
  ends at once when its parent is not the OTTY that named itself in
  `OTTY_PLUGIN_HOST_PARENT`; on macOS the closed stdin is the only sign.
- **Deadlines.** The process tells OTTY when it begins a request
  (`Began`), and before a host operation waits, how long it may wait at
  most (`Waiting`: a program run's time limit, a talk's or a terminal's
  wait, the 30 s of a site, 120 s for a keyring read, which may ask the
  user to unlock the keyring). A request may run twice the deadline of its
  kind from Began, and an announced wait plus one more deadline. The
  setup and loads a new process is told first are watched together: 60 s.
- **Blame** (`blame.rs`). Only requests the process began count. A hang
  strikes the plugin of the hung call; a crash with one plugin's request
  running strikes that plugin; a crash while a plugin was loading pauses
  it at once, and it is not loaded again, by plugin id, until it is
  installed, updated or reloaded; a crash while a plugin was compiled at
  install is that plugin's. A crash with several plugins running, or with
  a request of no plugin running (the setup, a removal from the cache),
  strikes nobody: the plugins running become suspects, and a suspect's
  request runs while no other plugin's runs, until a stop names one or
  each answered three calls; a plugin with a strike in the window runs
  alone too. Three strikes within five minutes pause every part of the
  plugin (`CrashedProcess`) and leave it out of every next process until
  Try again, which loads it again (decision A). Only the culprit's call
  counts against its part; the others fail as `ProcessStopped`, which
  does not.
- **Restarts.** The process starts again at once, right after a stop.
  Three stops with no certain culprit within five minutes stop the
  restarts; Plugins mode shows it over the list with Restart plugins,
  which also loads the parts that are on again. A load that a stop not
  its fault cut off is asked once more of the new process. A
  write the process can not take, as when it closed its stdin, ends it at
  once like an exit. A process of another build (`BUILD_ID`: a protocol
  version bumped by hand, the crate version and the git commit, read by
  `build.rs` with `OTTY_BUILD_COMMIT` for package builds; no clock, so
  builds can be reproduced) says so and exits with code 86, and an exit
  code 86 alone means the same: OTTY shows "Restart OTTY" and neither
  restarts nor counts it. The build is read before the rest of the first
  message. On Linux OTTY starts `/proc/self/exe`. A stop kills the group
  under the lock and reaps the child on a thread of its own; on quit the
  stdin closes, the process gets 5 s, and its group is killed after it in
  any case, so no program it started outlives OTTY.
- **The window never waits.** The plugins load in the background after
  the window opens (decision B); until they did, Agents mode shows
  "Looking for agents…" with its spinner, not "No agent plugin", and
  Plugins mode lists the installed plugins from `plugins.json` at once,
  their parts' health joining when the loads finish. Each load of the
  plugins is numbered, and only the answer of the latest is taken, so the
  load at start can not undo a change made meanwhile. Launch is asked off
  the UI thread (followup 01): `AgentsOutcome::Launch`,
  `agents-io::launch`, `AgentsIntent::Launched`; so is the program path
  for `--version`. While the process can not be reached nothing starts
  and the error says so (`LaunchError::Unreachable`,
  `PluginFailureKind::Unreachable`, texts in ten languages);
  `program_to_start` falls back to the path OTTY last set, else the name.
  Restart plugins starts the process on the UI thread (milliseconds;
  accepted by the owner).
- **Other decisions.** The price list stays in OTTY; a part asks it over
  the channel while its call waits. Given keys cross as text and become
  key handles in the process; the manifest crosses as its text. The WIT
  values got `serde` and `PartialEq` derives (`otty:host/types` and
  `otty:host/files` bound on their own); the contract seen by plugins is
  unchanged and the plugin repos are not touched. Install steps stay in
  OTTY; only the check and compile run in the process. `login.rs`,
  `program_file.rs` and `wait_with_limit` moved to `otty-app-login-shell`,
  the test scripts to `otty-app-testing::scripts`. `deny.toml` lets
  `otty-app-plugin-host` depend on `otty-agents`. New features of the
  workspace `nix`, approved: `signal` in the process crate, `process` in
  `otty-app-plugin-host`.
- **RSS.** Measured with the debug build before the fix rounds, which
  changed no memory use: `target/debug/otty --plugin-host` started by
  hand, fed a start and the loads of the three official plugins of the
  user's install (anthropic, openai, opencode 0.0.1), then `VmRSS` of
  `/proc/<pid>/status`: 28 MB before any request, **59 MB with the three
  plugins loaded from the compile cache** (the usual start and every
  restart), 88 MB right after compiling them the first time. A release
  build was not measured.
- **Followups.** 01 is done (its point 2, the core keeping `AgentList`,
  is left). 02 is not: a panic in a host operation no longer runs in
  OTTY's work thread, its main cause, but the fallback of `work.rs` still
  answers an empty list, and the rest of it is error work of Plugins
  mode, not of this seam.
- **Not covered by a test:** the 60 s startup deadline, the 5 s grace on
  quit, `PR_SET_PDEATHSIG` and the parent check, a panic while a batch
  opens.
