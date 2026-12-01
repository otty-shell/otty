//! The registry of the parts that are on (spec Decision 4): each agent
//! part and provider part puts its entry in it.

use otty_agents::{Agent, Registry};

use crate::provider::PluginProvider;

/// The registry of the agent parts `agents` and the provider parts
/// `providers` that are on: each serves its ids and hosts.
pub fn registry_of(
    agents: &[Box<dyn Agent>],
    providers: &[PluginProvider],
) -> Registry {
    let agents = agents.iter().map(|agent| agent.entry().clone());
    let providers = providers.iter().map(|provider| provider.entry().clone());

    Registry::new(agents.collect(), providers.collect())
}
