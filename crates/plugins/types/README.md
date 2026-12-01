# otty-plugin-types

The plain values of OTTY plugins that the app shows and keeps: a part of
a plugin and why a call into it failed, why the plugin process stopped,
the installed plugins as the installer records them, the catalog of the
registry as Plugins mode shows it and what it says of an installed
version, an install plan, the steps of an install, why an install was
refused and the report of an update check. It also holds the one trait
the installer keeps its records and the last catalog it read through,
which the app's state store implements, and the user agent of OTTY's
requests. The errors of the engine and of the plugin process live in
those crates: an install error keeps only the text of why a plugin did
not compile.

It is a separate crate so that Plugins mode and Agents mode show these
values without building the engine or the installer: the plugin host,
the plugin process and the installer make the values, and the app's core
crates only read them. It is not a Cargo feature of those crates, since
a workspace build turns every feature on. It must not depend on
`otty-plugin-host`, `otty-plugin-process`, `otty-plugin-releases`,
wasmtime, the network, the keyring or any crate under `crates/app/`.
