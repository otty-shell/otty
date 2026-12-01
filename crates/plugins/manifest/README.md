# otty-plugin-manifest

Reads and checks the manifest of an OTTY plugin, `otty-plugin.toml`: the
plugin, its parts, their programs and installs, and the agent parts whose
profiles a provider part finds its accounts in. A part is an extension
point of a domain, written under the domain's key, such as
`[[agents.agent]]`. The manifest declares no permissions: a plugin has
full access, as ADR 0002 decides. It names no contract version: the SDK a
plugin is built with decides them, and this crate reads them from the
export names of the `.wasm`, with `wasmparser` alone.

OTTY, the plugin process, the test host of `otty-plugin-sdk` and the
registry's tool `otty-plugin-registry` read the same manifest and the same
contracts. It is a separate crate so that plugin tests do not build
wasmtime. It must not depend on wasmtime, `iced` or any crate under
`crates/app/`.
