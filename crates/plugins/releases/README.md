# otty-plugin-releases

Installs, updates and removes OTTY plugins. A plugin comes from the
catalog of the plugin registry, by its id, or from a local folder that
holds a built copy; OTTY carries no plugin of its own and installs nothing
from a link that is not in the registry. It reads the catalog,
`registry.json`, at once when the user opens Add plugin or checks for
updates, on its own at most once an hour, and keeps the last one it read, so
a version the registry blocks is not loaded even at a start with no
network. It picks the newest version that is not yanked or blocked and
whose contracts this OTTY knows, downloads its files and refuses them
unless each has the SHA-256 the catalog lists, keeps them in the plugins
folder and records them through the plugin records it is given (the
app's state database). A newer version installs on its own, since a
plugin has full access (ADR 0002). At every load it reads an installed
plugin's manifest and `.wasm` back, checked against the hashes it
recorded, so files changed outside OTTY never load.

It is a separate crate so that the network, the files on disk and the
user's choices stay apart from running plugins and from Plugins mode. It
reads the catalog with the types of `otty-plugin-registry`, which writes
it, so there is one copy of its format. It uses `otty-plugin-host` only to
read which contracts a `.wasm` exports and to hash its files as the
compile cache names them; the compile itself runs in the plugin process,
through the compiler the app gives it. The plain values it records and
reports, such as the installed plugins, the catalog as Plugins mode shows
it, an install plan and the one constant with the name of the official
GitHub organization, are in `otty-plugin-types`, so Plugins mode shows
them without building this crate. It must not depend on `iced` or on any
crate under `crates/app/`: the records of the installed plugins reach it
through the `PluginRecords` trait of `otty-plugin-types`.
