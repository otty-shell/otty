# otty-plugin-releases

Installs, updates and removes OTTY plugins. A plugin comes from a GitHub
release of its author's repository or from a local folder that holds a
built copy; OTTY carries no plugin of its own. This crate finds the newest
release this OTTY can run, downloads and checks its files, keeps them in
the plugins folder, records them through the plugin records it is given
(the app's state database), and installs a new version on its own, since a
plugin has full access (ADR 0002). At every load it reads an installed
plugin's manifest and `.wasm` back, checked against the hashes it recorded,
so files changed outside OTTY never load.

It is a separate crate so that the network, the files on disk and the
user's choices stay apart from running plugins and from Plugins mode. It
uses `otty-plugin-host` only to read which contracts a `.wasm` exports
and to hash its files as the compile cache names them; the compile itself
runs in the plugin process, through the compiler the app gives it. The
plain values it records and reports, such as the installed plugins, an
install plan and the one constant with the name of the official GitHub
organization, are in `otty-plugin-types`, so Plugins mode shows them
without building this crate. It must not depend on
`iced` or on any crate under `crates/app/`: the records of the installed
plugins reach it through the `PluginRecords` trait of `otty-plugin-types`.
