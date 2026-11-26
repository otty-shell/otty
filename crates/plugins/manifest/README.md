# otty-plugin-manifest

Reads and checks the manifest of an OTTY plugin, `otty-plugin.toml`, and
the permissions each part of a plugin declares, and answers whether a part
may read a path, run a program, call a host, open a key place or compare
a key with a prefix, and whether a command a part returned, such as a new
session or a login, is one its `starts` rules let OTTY start in a
terminal tab. No path inside
OTTY's own config, data and cache folders is ever allowed, whatever the
globs say, also through a symlink. A part is
an extension point of a domain, written under the domain's key, such as
`[[agents.agent]]`. The manifest names no contract version: the SDK a
plugin is built with decides them, and `otty-plugin-host` reads them from
the `.wasm`.

Two places check the same permissions: `otty-plugin-host`, which runs
plugins inside OTTY, and the test host of `otty-plugin-sdk`, which plugin
tests run against. It is a separate crate so that plugin tests do not build
wasmtime. It must not depend on wasmtime, `iced` or any crate under
`crates/app/`.
