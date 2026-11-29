//! The icons of the registry entries as the screen draws them, made once
//! when the registry comes instead of on every frame for every row. A
//! `svg::Handle` shares its bytes, so a row that draws one copies no SVG
//! (issue 10 of spec 2026-11-27-agents-review-followups).

use std::collections::HashMap;

use iced::widget::svg;
use otty_agents::{AgentEntry, AgentId, ProviderEntry, ProviderId, Registry};

/// The SVG of each agent and provider entry that has one. A provider is
/// kept by its plugin and its id, as two plugins may read one provider.
#[derive(Debug, Clone, Default)]
pub(crate) struct EntryIcons {
    agents: HashMap<AgentId, svg::Handle>,
    providers: HashMap<(String, ProviderId), svg::Handle>,
}

impl EntryIcons {
    /// The icon of the agent `entry`, when it has one.
    pub(crate) fn agent(&self, entry: &AgentEntry) -> Option<&svg::Handle> {
        self.agents.get(entry.id())
    }

    /// The icon of the provider `entry`, when it has one.
    pub(crate) fn provider(
        &self,
        entry: &ProviderEntry,
    ) -> Option<&svg::Handle> {
        let key = (entry.part().plugin().to_string(), entry.id().clone());

        self.providers.get(&key)
    }

    /// The icons of the entries of `registry`.
    pub(crate) fn of_registry(registry: &Registry) -> Self {
        let agents = registry
            .agents()
            .iter()
            .filter_map(|entry| {
                let icon = entry.icon()?;
                Some((
                    entry.id().clone(),
                    svg::Handle::from_memory(icon.clone()),
                ))
            })
            .collect();
        let providers = registry
            .providers()
            .iter()
            .filter_map(|entry| {
                let icon = entry.icon()?;
                let key =
                    (entry.part().plugin().to_string(), entry.id().clone());
                Some((key, svg::Handle::from_memory(icon.clone())))
            })
            .collect();

        Self { agents, providers }
    }
}

#[cfg(test)]
mod tests {
    use otty_plugin_types::PluginPart;

    use super::*;

    fn part(plugin: &str, part: &str) -> PluginPart {
        PluginPart::new(plugin, plugin, "0.1.0", "", part)
    }

    fn agent(id: &str, plugin: &str) -> AgentEntry {
        AgentEntry::new(AgentId::new(id), id, id, "", part(plugin, id))
    }

    fn handle(bytes: &'static [u8]) -> svg::Handle {
        svg::Handle::from_memory(bytes)
    }

    #[test]
    fn each_entry_with_an_svg_has_its_icon() {
        let codex =
            agent("codex", "openai").with_icon(b"<svg>codex</svg>".as_slice());
        let coder = agent("coder", "coder");
        let cloud = ProviderEntry::new(
            ProviderId::new("cloud"),
            "Cloud",
            part("cloud", "cloud"),
        )
        .with_icon(b"<svg>cloud</svg>".as_slice());
        let registry = Registry::new(
            vec![codex.clone(), coder.clone()],
            vec![cloud.clone()],
        );

        let icons = EntryIcons::of_registry(&registry);

        assert_eq!(icons.agent(&codex), Some(&handle(b"<svg>codex</svg>")));
        assert_eq!(icons.agent(&coder), None);
        assert_eq!(icons.provider(&cloud), Some(&handle(b"<svg>cloud</svg>")));
    }

    /// Two plugins that read one provider each keep the icon of their own
    /// part.
    #[test]
    fn two_plugins_of_one_provider_keep_their_own_icons() {
        let id = ProviderId::new("anthropic");
        let first = ProviderEntry::new(
            id.clone(),
            "Anthropic",
            part("anthropic", "anthropic"),
        )
        .with_icon(b"<svg>first</svg>".as_slice());
        let second =
            ProviderEntry::new(id, "Anthropic", part("example", "anthropic"))
                .with_icon(b"<svg>second</svg>".as_slice());
        let registry =
            Registry::new(Vec::new(), vec![first.clone(), second.clone()]);

        let icons = EntryIcons::of_registry(&registry);

        assert_eq!(icons.provider(&first), Some(&handle(b"<svg>first</svg>")));
        assert_eq!(
            icons.provider(&second),
            Some(&handle(b"<svg>second</svg>"))
        );
    }
}
