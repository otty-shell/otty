# otty-plugin-host

Runs OTTY plugins: WebAssembly components whose parts fill the extension
points of a domain of OTTY, such as an agent or a provider of Agents mode.
It holds the one wasmtime engine, the cache of compiled plugins, the
bindings of the one version of each contract OTTY supports (v1), and the host operations a
plugin calls. A plugin has full access, as ADR 0002 decides, but it reaches
the system only through those operations, so OTTY still sees what it does:
its log, the deadlines of its calls and its waits. The file and SQLite
operations themselves are `otty-plugin-operations`, which the test host
of `otty-plugin-sdk` serves too.

It is a separate crate so that running plugin code stays in one place. It
runs inside the plugin process (`otty-plugin-process`), never in OTTY's
window, and starts no program itself: the app gives it the way to start
programs and hidden terminals. Its generic parts know no domain, so Plugins
mode lists the parts of any domain without knowing one. The plain values
the app shows, such as a part and why a call into it failed, are in
`otty-plugin-types`, so the app's core crates show them without building
wasmtime. It must not depend on `iced`, on any crate under `crates/app/`,
or on `otty-agents`.
