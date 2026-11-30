//! The agent and provider parts of plugins as OTTY's agents and
//! providers: everything of Agents that calls the plugin engine or the
//! plugin process (spec 2026-11-19-agent-plugins, Decision 4; issue 01 of
//! spec 2026-11-27-plugins-on-trust).
//!
//! A [`PluginAgent`] is an agent part of a plugin as an
//! [`Agent`](otty_agents::Agent): OTTY walks the spend places it names,
//! reads only the files that changed, counts an answer once and judges
//! "format changed" from what the part saw. A [`PluginProvider`] finds the
//! accounts of its part and reads their usage, the part reading the logins
//! itself. [`find_accounts`], [`read_account_usage`], [`read_bill`],
//! [`own_login_accounts`] and [`log_in_command`] read through the provider
//! parts, and [`registry_of`] makes the [`Registry`](otty_agents::Registry)
//! of the parts that are on.
//!
//! A trap or a missed deadline fails that read only, as a `PluginFailure`
//! of `otty-plugin-types`; three in a row pause the part (`PartHealth`).
//! This crate turns what the `agents.agent` and `agents.provider` parts
//! answer into the types of `otty-agents`, and back, and gives the parts
//! OTTY's list prices.
//!
//! It is apart from `otty-agents` (issue 14 of spec
//! 2026-11-27-agents-review-followups) so that Agents core, which uses
//! only the data of `otty-agents`, builds without the engine.

mod account_usage;
mod agent;
mod bill;
mod own_login;
mod pacing;
mod part_need;
mod places;
mod price_list;
mod provider;
mod read_failure;
mod registry;
mod sessions;
mod spend;
#[cfg(test)]
mod testing;
mod timestamp;
mod values;

pub use crate::account_usage::{find_accounts, read_account_usage};
pub use crate::agent::PluginAgent;
pub use crate::bill::read_bill;
pub use crate::own_login::{log_in_command, own_login_accounts};
pub use crate::provider::PluginProvider;
pub use crate::registry::registry_of;
