# otty-plugin-types

The plain values of OTTY plugins that the app shows and keeps: a part of
a plugin and why a call into it failed, why the plugin process stopped,
the installed plugins as the installer records them, an install plan, the
steps of an install and the report of an update check. The errors of the
engine and the plugin process live here too, so the installer keeps them
as values without depending on the process. So does the one trait the
installer keeps its records through, which the app's state store
implements.

It is a separate crate so that Plugins mode and Agents mode show these
values without building the engine or the installer: the plugin host,
the plugin process and the installer make the values, and the app's core
crates only read them. It is not a Cargo feature of those crates, since
a workspace build turns every feature on. It must not depend on
`otty-plugin-host`, `otty-plugin-process`, `otty-plugin-releases`,
wasmtime, the network, the keyring or any crate under `crates/app/`.
