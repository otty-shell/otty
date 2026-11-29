//! Every piece of this crate that calls the plugin engine or the plugin
//! process (spec 2026-11-19-agent-plugins, Decision 4; issue 01 of spec
//! 2026-11-27-plugins-on-trust): the agent and provider parts as an
//! [`Agent`](crate::Agent) and a provider, the reads through them, and the
//! values of the plugin contracts turned into the values of this crate and
//! back. Nothing outside this folder imports `otty-plugin-host` or
//! `otty-plugin-process`; it uses the rest of the crate, and the rest of
//! the crate uses only the types it exports (issue 14 of spec
//! 2026-11-27-agents-review-followups lifts it into a crate of its own).

pub(crate) mod account_usage;
pub(crate) mod agent;
pub(crate) mod bill;
pub(crate) mod own_login;
pub(crate) mod part_need;
pub(crate) mod places;
pub(crate) mod price_list;
pub(crate) mod provider;
pub(crate) mod read_failure;
pub(crate) mod registry;
pub(crate) mod sessions;
pub(crate) mod spend;
#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod values;
