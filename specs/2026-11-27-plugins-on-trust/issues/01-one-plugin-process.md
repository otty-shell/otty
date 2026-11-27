# 01 All plugins run in one plugin process

Status: ready-for-agent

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
   - The process gets an OS memory limit. On Linux use `setrlimit` with
     `RLIMIT_AS`, or say why it does not fit (wasmtime reserves a lot of
     virtual memory). On macOS use what is available, or none, and say
     so.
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
