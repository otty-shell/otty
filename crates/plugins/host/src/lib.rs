//! Runs OTTY plugins: WebAssembly components built for `wasm32-wasip2`
//! that teach OTTY about an agent or a provider (spec
//! 2026-11-19-agent-plugins).
//!
//! A plugin is described by its
//! [`Manifest`](otty_plugin_manifest::Manifest), `otty-plugin.toml`, read and
//! checked by `otty-plugin-manifest`: the plugin and its parts. The
//! contract versions are not in it: the component exports them, as the
//! SDK it was built with decides, and
//! [`ExportedApi`](otty_plugin_manifest::ExportedApi) reads them.
//!
//! The one [`PluginEngine`] compiles a plugin, or reads it from the disk
//! cache, refuses imports other than `wasi:cli`, `wasi:io` and `otty:*`,
//! and checks that every part has its contract exported, that every
//! exported contract of a kind of part has a part, and that this OTTY
//! knows every exported version. Why it did not is a [`LoadError`], with
//! the [`ContractError`](otty_plugin_manifest::ContractError) of the exports; why the engine could not be set
//! up, an [`EngineError`]. They cross the plugin process as values.
//! A [`LoadedPlugin`] is then called part by part: a [`CallBatch`] holds a
//! store with an empty WASI context and a 64 MiB memory cap, and each call
//! gets the deadline of its [`CallKind`]. A trap, a missed deadline or the memory cap fails that
//! call only. What the plugin writes to stderr goes to its [`PluginLog`].
//!
//! The extension points of a domain are a module of that domain, such as
//! [`agents`]: [`CallBatch::agent`] and [`CallBatch::provider`] call the
//! functions of the `agents.agent` and `agents.provider` contracts with
//! the types of v1, the one version the host supports (ADR 0002,
//! point 4), [`agents::agent`] and [`agents::provider`], with the
//! bindings of v1 in their own modules, such as [`agents::agent::v1`].
//! An agent part prices the tokens of its answers itself with the price
//! of a model it asks the [`agents::prices::PriceList`] the app gives
//! each read of spend. The host operations a plugin imports are
//! [`operations`]. A plugin may also export the
//! [`language`] receiver, which belongs to no part and no domain:
//! [`PluginEngine::set_language`] gives the
//! plugins the language of OTTY's interface at each call, and
//! [`LoadedPlugin::language_changed`] tells a plugin that it changed.
//!
//! A plugin has full access (ADR 0002): the host operations are helpers
//! with no permission checks, and a plugin reads keys as text. Only
//! `keyring.read` waits for the user, who allows the keyring per plugin
//! ([`PluginEngine::set_keyring_plugins`]), since a read may make the
//! system ask to unlock it.
//!
//! The host starts no program itself: the app gives the engine a
//! [`StartProgram`] and a [`StartTerminal`], and the host keeps the time
//! and output limits, and stops what a call started when it ends. A
//! reading of usage that the host refused a program or a terminal because
//! OTTY starts none now says so, so Agents mode reads it again on screen.
//!
//! The host runs inside the plugin process of `otty-plugin-process`, so
//! the values of the contracts and the errors of a call are `serde` types
//! that cross its channel. The bindings of `otty:host/types` and
//! `otty:host/files` are made on their own for that, since the rest of the
//! host world holds the resources of one store, such as a program a part
//! talks to, which never cross. A host wait that moves a call's deadline is
//! told to a [`WaitListener`], so OTTY watches the call with the same
//! deadline.
//!
//! A trap or a missed deadline fails that call only; the plugin process
//! counts the failed reads of a part and pauses it. The report of a
//! failure names the plugin, its version and repository, the part, the
//! call and the kind of error, never a value; what a domain's parts answer,
//! such as the `read-error` of the `agents` contracts, is the domain's to
//! turn into a short tag of the report.
//!
//! The network and the system keyring sit behind traits, so the tests use
//! mocks and never reach them. The test plugins are built from
//! `tests/plugins/`, and the example test plugin, a test plugin based on
//! the plugin template with one agent part and one provider part, from
//! `tests/example/`, by `scripts/build-test-plugins.sh`. They are kept in
//! `tests/fixtures/`, the example as the folder an installed plugin has, so
//! the tests need no WebAssembly target. The tests of other OTTY crates
//! that need a whole plugin use that example too.

pub mod agents;
mod cache;
mod call_programs;
mod call_slots;
mod call_terminals;
mod calls;
mod contract;
mod engine;
mod engine_error;
mod failure_kind;
mod https;
mod imports;
pub mod language;
mod load_error;
mod memory_cap;
pub mod operations;
mod outside;
mod plugin;
mod plugin_log;
mod program_paths;
mod programs;
mod remove_error;
mod system_keyring;
mod terminal;
#[cfg(test)]
mod testing;

pub use crate::agents::agent::AgentCalls;
pub use crate::agents::provider::ProviderCalls;
pub use crate::cache::{LoadKind, wasm_hash};
pub use crate::call_programs::TalkHandle;
pub use crate::call_terminals::TerminalHandle;
pub use crate::calls::{CallBatch, CallError, CallKind, WaitListener};
pub use crate::engine::PluginEngine;
pub use crate::engine_error::EngineError;
pub use crate::load_error::LoadError;
/// A file `files.list` found: its path, size and change time.
pub use crate::operations::v1::otty::host::files::FileInfo;
pub use crate::plugin::LoadedPlugin;
pub use crate::plugin_log::{LogListener, PluginLog};
pub use crate::program_paths::ProgramPaths;
pub use crate::programs::{
    LineOutput, ProgramCommand, ProgramError, RunOutput, RunningProgram,
    StartProgram,
};
pub use crate::remove_error::RemoveCompiledError;
pub use crate::terminal::{RunningTerminal, ScreenOutput, StartTerminal};
