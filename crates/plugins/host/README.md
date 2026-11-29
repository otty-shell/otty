# otty-plugin-host

Runs OTTY plugins: WebAssembly components whose parts fill the
extension points of a domain of OTTY, such as an agent or a provider of
Agents mode. It holds the one wasmtime engine, the cache of compiled
plugins, the bindings of every contract version OTTY keeps, and the host
operations a plugin calls. It calls a plugin with a memory cap and a
deadline; the manifest comes from `otty-plugin-manifest`. A plugin has
full access, as ADR 0002 decides: the host operations are helpers with
no permission checks. A plugin reaches the system only through them,
never through `wasi:filesystem` or other WASI parts, so OTTY still sees
what it does: its log, the deadlines of its calls and its waits. The
host starts no program itself: the app gives it the way to start
programs and hidden terminals, and the host stops each one when the call
that started it ends, and starts a program from where OTTY found it.

It is a separate crate so that running plugin code stays in one place.
Its generic parts know no domain; what a domain needs is the module of
that domain: `agents` holds the contracts of agents and providers, the
price list a part prices its tokens with, the pace of the slow readings
of an account's usage and where OTTY found the programs of the parts,
each kept in one agents slot of the generic types. The plain values the
app shows, such as a part and why a call into it failed, are in
`otty-plugin-types`, so the app's core crates show them without building
wasmtime. It must not depend on `iced`, on any crate under
`crates/app/`, or on `otty-agents`. It runs inside the plugin
process (`otty-plugin-process`, ADR 0002, point 3), never in OTTY's
window: OTTY calls the parts through that crate's client, and the values
of the contracts and the errors of a call are `serde` types so they cross
the channel. The bindings of `otty:host/types` and `otty:host/files` are
made on their own for that, since the rest of the host world holds the
resources of one store, such as a program a part talks to, which never
cross; a host wait that moves a call's deadline is
told to a listener, so OTTY watches the call with the same deadline.

Calling a part is no domain's business, so its pieces live here too: one
read of a part is one batch of calls; a trap or
a missed deadline fails that read, and three failed reads in a row pause
the part until Try again (`PartHealth`, counted by `CalledPart` of
`otty-plugin-process`); the last failure is kept for the part's card in
Plugins mode, and the report of a failure (`PluginFailure` of
`otty-plugin-types`, whose kind the host gives a failed call) names the
plugin, its version and repository, the part, the call and the kind of
error, never a value. What a domain's parts answer is the domain's:
`otty-agents-plugins` turns the `read-error` of the `agents` contracts
into a short tag of the report. So Plugins mode lists the parts of any
domain without knowing one.

A plugin reads keys as text, as it reads any file. The system keyring is
read only for the plugins the user allowed, since a read may make the
system ask to unlock it. The network and the system keyring sit behind
traits, so the tests use mocks and never reach them.

A plugin may also export the language receiver, which belongs to no
part: the engine gives every plugin the language OTTY shows at each
call, and `LoadedPlugin::language_changed` tells a plugin that exports
the receiver that the user picked another one. That call starts no
program.

The bindings read the WIT files of `otty-plugin-sdk`. The contracts of a
domain are a module of that domain, and each contract version has its own
module in it: `agents::agent::v0_1` (`otty:agents-agent@0.1.0`, with the
domain's shared values `otty:agents-agent/types`),
`agents::provider::v0_1` (`otty:agents-provider@0.1.0`), and
`language::v0_1` for the language receiver of no domain. `contract.rs`
reads the contracts a component exports and their versions, from the
compiled component at load and from the bytes of the `.wasm` at install
and at an update check, checks them against the manifest's parts, and is
the one place that maps each exported version, named by the domain and
the point such as `agents.agent`, to them. A new version, such
as `agents.agent` 0.2, is added next to the old one: its WIT folder in
the SDK, `agents::agent::v0_2` here, a line in that map and in the list
of known versions of `otty-plugin-manifest`; the types of the
`agents::agent` module then come from 0.2, and the 0.1 arm of
`AgentCalls` converts between the 0.1 types and them with `From`. The
old version stays as long as plugins use it.

The test plugins are built from `tests/plugins/`, and the example test
plugin, a copy of the plugin template with one agent part and one
provider part, from `tests/example/`, by `scripts/build-test-plugins.sh`.
They are kept in `tests/fixtures/`, the example as the folder an
installed plugin has, so the tests need no WebAssembly target. The tests
of other OTTY crates that need a whole plugin use that example too.
