//! Runs every OTTY plugin in one plugin process and talks to it (ADR
//! 0002, point 3).
//!
//! The process is OTTY's own binary started as `otty --plugin-host`; its
//! `main` calls [`serve`], which reads OTTY's requests from stdin, runs
//! them with one [`PluginEngine`](otty_plugin_host::PluginEngine) and
//! writes the answers to stdout. Each plugin keeps its own store, memory
//! cap and call deadline inside the process, as before. Its read loop
//! only hands the requests on: the loads run one at a time on a loader
//! thread, the calls on a thread for each batch, so nothing queues behind
//! a slow request.
//!
//! OTTY talks to it with a [`PluginProcess`]: [`PluginProcess::load_wasm`]
//! gives a [`RunningPlugin`], whose [`CallBatch`] makes the calls of the
//! contracts, [`AgentCalls`] and [`ProviderCalls`], each a named
//! [`message::Request`] answered on the calling thread. [`CalledPart`]
//! counts the failed reads of a part and pauses it ([`PartHealth`]); the app
//! keeps the log and the health of the parts of each loaded plugin in
//! [`RunningParts`]. A call that fails is a [`PartCallError`]: the
//! engine's error, or the process stopping under it. A request of OTTY's
//! that is not done is a [`RequestError`]: the process's [`Refusal`], or
//! why it got no answer, [`Unanswered`].
//!
//! The channel is the child's stdin and stdout: each message is a 4-byte
//! length and its JSON ([`frame`]), the types of [`message`]. The process
//! tells OTTY when it begins a request; from then on a request may run
//! twice the deadline of its kind (10 s for a quick call, 20 s for the
//! first call of a plugin in the process), plus the host waits it told,
//! before the process is killed with its process group. So is a process
//! that ends, that does not set up and load the plugins in a minute, or
//! that, running nothing it began, does not begin a waiting request in
//! 30 s. These are the default [`ProcessDeadlines`]; tests give shorter
//! ones with [`PluginProcess::with_deadlines`].
//! Only the certain culprit of a stop is blamed: the plugin of a call that
//! hung, the plugin that was loading, or the one plugin whose calls ran;
//! several plugins running make suspects, whose calls then run alone. A
//! plugin blamed three times in a row, or once while it loaded, is paused
//! and loaded no more. The process starts again at once; after three stops
//! with no culprit within five minutes it waits for Restart plugins
//! ([`ProcessHealth`]). The first request names OTTY's [`BUILD_ID`]; a
//! process of another build, as after an update of the binary, exits with
//! [`VERSION_MISMATCH_EXIT`], and OTTY asks for its own restart.

mod batch_thread;
mod blame;
mod call_batch;
mod called_part;
mod child;
mod client;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
pub mod frame;
pub mod message;
mod named_thread;
mod outbox;
mod part_call_error;
mod part_health;
mod plugin_slot;
mod price_asks;
mod process_deadlines;
mod process_health;
mod refusal;
mod request_error;
mod running_parts;
mod running_plugin;
mod server;
mod stop_window;
#[cfg(test)]
mod testing;

pub use crate::call_batch::{AgentCalls, CallBatch, ProviderCalls};
pub use crate::called_part::CalledPart;
pub use crate::child::PARENT_PID_VARIABLE;
pub use crate::client::{PluginLoadError, PluginProcess, ProcessCommand};
pub use crate::message::{BUILD_ID, EngineSetup, GivenKey};
pub use crate::part_call_error::PartCallError;
pub use crate::part_health::{PAUSE_AFTER, PartHealth};
pub use crate::process_deadlines::ProcessDeadlines;
pub use crate::process_health::ProcessHealth;
pub use crate::refusal::Refusal;
pub use crate::request_error::{RequestError, Unanswered};
pub use crate::running_parts::RunningParts;
pub use crate::running_plugin::RunningPlugin;
pub use crate::server::{Served, VERSION_MISMATCH_EXIT, serve};
