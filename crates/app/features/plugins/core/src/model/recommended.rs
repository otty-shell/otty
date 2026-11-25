//! The Recommended part of the Add plugin dialog: one tile for each
//! plugin OTTY recommends, and whether it is installed (issue 28 of spec
//! 2026-11-23-accounts-apart-from-profiles).

use otty_app_i18n as i18n;

use crate::recommended::RECOMMENDED;
use crate::state::PluginsState;

/// One tile of the Recommended part: Install, or "Installed" when the
/// plugin is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecommendedViewModel {
    /// Its name, such as "Anthropic"; its letter icon shows its first
    /// letter.
    pub(crate) name: &'static str,
    /// What it brings, one line in the language of the app.
    pub(crate) description: &'static str,
    /// The GitHub repository Install installs it from.
    pub(crate) repository: &'static str,
    /// Whether a plugin with its id is installed: no Install then.
    pub(crate) is_installed: bool,
}

/// The tiles of the plugins OTTY recommends, in the order of the list.
pub(crate) fn recommended_tiles(
    state: &PluginsState,
) -> Vec<RecommendedViewModel> {
    RECOMMENDED
        .iter()
        .map(|plugin| RecommendedViewModel {
            name: plugin.name(),
            description: i18n::t(plugin.description()),
            repository: plugin.repository(),
            is_installed: state.plugin(plugin.id()).is_some(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use otty_app_i18n::{self as i18n, Key, Locale};

    use super::*;
    use crate::testing::{official_example, with_id};

    /// What the tiles show, in order: name, description, repository and
    /// whether the plugin is installed.
    fn shown(state: &PluginsState) -> Vec<(&str, &str, &str, bool)> {
        recommended_tiles(state)
            .into_iter()
            .map(|tile| {
                (
                    tile.name,
                    tile.description,
                    tile.repository,
                    tile.is_installed,
                )
            })
            .collect()
    }

    /// Issue 28 of spec 2026-11-23-accounts-apart-from-profiles: Add
    /// plugin… recommends the three official plugins, each with its name,
    /// its one-line description and its repository.
    #[test]
    fn add_plugin_recommends_the_three_official_plugins() {
        let state = PluginsState::new(vec![official_example()]);

        let tiles = shown(&state);

        assert_eq!(
            tiles,
            vec![
                (
                    "Anthropic",
                    i18n::t(Key::PluginsRecommendedAnthropic),
                    "https://github.com/otty-shell/anthropic-plugin",
                    false,
                ),
                (
                    "OpenAI",
                    i18n::t(Key::PluginsRecommendedOpenai),
                    "https://github.com/otty-shell/openai-plugin",
                    false,
                ),
                (
                    "OpenCode",
                    i18n::t(Key::PluginsRecommendedOpencode),
                    "https://github.com/otty-shell/opencode-plugin",
                    false,
                ),
            ]
        );
    }

    /// Issue 28: a recommended plugin that is installed, from its
    /// repository or from a folder, is marked installed: the plugin id is
    /// what tells.
    #[test]
    fn an_installed_recommended_plugin_is_marked_installed() {
        let state = PluginsState::new(vec![
            with_id("openai", "https://github.com/otty-shell/openai-plugin"),
            with_id("opencode", "https://github.com/someone/opencode-fork"),
        ]);

        let installed: Vec<bool> =
            shown(&state).iter().map(|tile| tile.3).collect();

        assert_eq!(installed, vec![false, true, true]);
    }

    /// Issue 28: the English descriptions are the ones the issue gives.
    #[test]
    fn the_descriptions_say_what_each_plugin_brings() {
        let descriptions = [
            Key::PluginsRecommendedAnthropic,
            Key::PluginsRecommendedOpenai,
            Key::PluginsRecommendedOpencode,
        ]
        .map(|key| i18n::text_in(Locale::En, key));

        assert_eq!(
            descriptions,
            [
                "Claude Code and Anthropic accounts in OTTY.",
                "Codex, ChatGPT and OpenAI accounts in OTTY.",
                "OpenCode sessions and usage in OTTY.",
            ]
        );
    }
}
