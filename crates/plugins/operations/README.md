# otty-plugin-operations

The host operations of OTTY plugins that read files and SQLite databases,
with their limits: listing the files of a glob, reading a small file,
reading the lines of a file batch by batch and running a read-only SQLite
query. They take and give plain values: paths, bytes and SQL values.

It is a separate crate so that OTTY's plugin host (`otty-plugin-host`) and
the test host of `otty-plugin-sdk`, which runs a plugin's tests natively,
serve these operations with the same code and the same rules, and the
test host never drifts from what OTTY does. Each of them turns the values
into the types of its own WIT bindings. It must not depend on wasmtime,
`iced` or any crate under `crates/app/`, so a plugin's tests never build
the engine.
