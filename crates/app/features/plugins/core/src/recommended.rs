//! The plugins OTTY recommends in the Add plugin dialog (issue 28 of spec
//! 2026-11-23-accounts-apart-from-profiles): a short list built into OTTY,
//! so it shows with no network. To recommend another plugin, add it here
//! with the words of its description in the ten locales. No icon of these
//! plugins ships with OTTY, so their tiles show the kit letter icon.

use otty_app_i18n::Key;

/// One plugin OTTY recommends: its id, its name, what it brings and the
/// GitHub repository it installs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecommendedPlugin {
    id: &'static str,
    name: &'static str,
    description: Key,
    repository: &'static str,
}

impl RecommendedPlugin {
    /// The plugin id in its manifest: an installed plugin with this id is
    /// this plugin, from its repository or from a folder.
    pub(crate) fn id(&self) -> &'static str {
        self.id
    }

    /// Its name, such as "Anthropic".
    pub(crate) fn name(&self) -> &'static str {
        self.name
    }

    /// The words of its one-line description.
    pub(crate) fn description(&self) -> Key {
        self.description
    }

    /// The link of its GitHub repository, as the user would paste it.
    pub(crate) fn repository(&self) -> &'static str {
        self.repository
    }
}

/// The plugins OTTY recommends, in the order their tiles show: today the
/// three official plugins.
pub(crate) const RECOMMENDED: &[RecommendedPlugin] = &[
    RecommendedPlugin {
        id: "anthropic",
        name: "Anthropic",
        description: Key::PluginsRecommendedAnthropic,
        repository: "https://github.com/otty-shell/anthropic-plugin",
    },
    RecommendedPlugin {
        id: "openai",
        name: "OpenAI",
        description: Key::PluginsRecommendedOpenai,
        repository: "https://github.com/otty-shell/openai-plugin",
    },
    RecommendedPlugin {
        id: "opencode",
        name: "OpenCode",
        description: Key::PluginsRecommendedOpencode,
        repository: "https://github.com/otty-shell/opencode-plugin",
    },
];
