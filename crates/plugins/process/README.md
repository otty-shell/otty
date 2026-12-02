# otty-plugin-process

Runs every OTTY plugin in one plugin process, `otty --plugin-host`, and
talks to it from OTTY (ADR 0002, point 3). The process runs the engine of
`otty-plugin-host` and all host operations; OTTY sends it the calls of
the contracts over the child's stdin and stdout, as JSON with a 4-byte
length, and gets the answers and the plugins' log lines back.

It is a separate crate so that a plugin, or OTTY's host code running for
it, that crashes, hangs or runs out of memory takes down only that
process, never the window: OTTY kills a call that runs far past its
deadline, or a process that stops taking its requests, starts the process
again and loads the plugins again from the
compile cache, and pauses a plugin that keeps stopping it. It must not
depend on `iced` or on any crate under `crates/app/`, so the process loads
no window, GPU or font code; `otty-agents-plugins` and the app's plugin
crates use it in place of the engine.
