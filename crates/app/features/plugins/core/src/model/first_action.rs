//! The first action of a plugin, the same on its page and in its menu in
//! the left panel: Reload for a local plugin, Reinstall for a broken one
//! from a repository, else Check for updates; and the one rule for when it
//! does nothing.

use otty_app_i18n::{self as i18n, Key};
use otty_plugin_types::Trust;

use super::broken_reason;
use crate::event::PluginsIntent;
use crate::state::PluginsState;
use crate::types::ListedPlugin;

/// The action a plugin offers first, before Show log and Remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FirstAction {
    /// A local plugin is read from its folder again.
    Reload,
    /// A broken plugin from a repository is installed again.
    Reinstall,
    /// A healthy plugin from a repository looks for a newer version.
    CheckForUpdates,
}

impl FirstAction {
    /// The first action of `plugin` in `state`: Reload for a local plugin,
    /// broken or not, Reinstall for a broken one from a repository, else
    /// Check for updates.
    pub(crate) fn of(state: &PluginsState, plugin: &ListedPlugin) -> Self {
        if plugin.installed().trust() == Trust::Local {
            Self::Reload
        } else if broken_reason(state, plugin).is_some() {
            Self::Reinstall
        } else {
            Self::CheckForUpdates
        }
    }

    /// Its label: "Reload", "Reinstall" or "Check for updates".
    pub(crate) fn label(self) -> &'static str {
        let key = match self {
            Self::Reload => Key::PluginsReload,
            Self::Reinstall => Key::PluginsReinstall,
            _ => Key::PluginsCheckForUpdates,
        };

        i18n::t(key)
    }

    /// What a press on it sends for the plugin `plugin`.
    pub(crate) fn intent(self, plugin: String) -> PluginsIntent {
        match self {
            Self::Reload => PluginsIntent::Reload(plugin),
            Self::Reinstall => PluginsIntent::Reinstall(plugin),
            _ => PluginsIntent::CheckForUpdates(plugin),
        }
    }
}

/// Whether the installer works: a change of a dialog, such as an install
/// or a removal, or a Reload, Reinstall or Check for updates of any plugin
/// runs. The first action and Remove of every plugin do nothing meanwhile,
/// on its page and in its menu. The daily update check does not count: it
/// is not a work the user asked for.
pub(crate) fn is_installer_working(state: &PluginsState) -> bool {
    state.is_busy() || state.working_on().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        broken_local_example, load_failure, local_example, released_example,
    };

    fn first_of(state: &PluginsState) -> FirstAction {
        let plugin = state.plugin("example").expect("the example plugin");

        FirstAction::of(state, plugin)
    }

    #[test]
    fn a_local_plugin_reloads_even_when_it_is_broken() {
        let local = PluginsState::new(vec![local_example()]);
        let broken = PluginsState::new(vec![broken_local_example()]);

        assert_eq!(first_of(&local), FirstAction::Reload);
        assert_eq!(first_of(&broken), FirstAction::Reload);
    }

    #[test]
    fn a_broken_plugin_from_a_repository_reinstalls() {
        let mut state = PluginsState::new(vec![released_example()]);
        state.set_load_failures(vec![load_failure("example", "no wasm")]);

        assert_eq!(first_of(&state), FirstAction::Reinstall);
    }

    #[test]
    fn a_healthy_plugin_from_a_repository_checks_for_updates() {
        let state = PluginsState::new(vec![released_example()]);

        assert_eq!(first_of(&state), FirstAction::CheckForUpdates);
    }

    #[test]
    fn each_action_has_its_label_and_sends_its_intent() {
        let plugin = || String::from("example");

        assert_eq!(FirstAction::Reload.label(), i18n::t(Key::PluginsReload));
        assert_eq!(
            FirstAction::Reinstall.label(),
            i18n::t(Key::PluginsReinstall)
        );
        assert_eq!(
            FirstAction::CheckForUpdates.label(),
            i18n::t(Key::PluginsCheckForUpdates)
        );
        assert!(matches!(
            FirstAction::Reload.intent(plugin()),
            PluginsIntent::Reload(id) if id == "example"
        ));
        assert!(matches!(
            FirstAction::Reinstall.intent(plugin()),
            PluginsIntent::Reinstall(id) if id == "example"
        ));
        assert!(matches!(
            FirstAction::CheckForUpdates.intent(plugin()),
            PluginsIntent::CheckForUpdates(id) if id == "example"
        ));
    }

    /// The owner's rule of 2026-11-29: busy while the installer works,
    /// for a dialog or for any plugin, not only the one of the page.
    #[test]
    fn the_installer_works_for_a_dialog_or_for_any_plugin() {
        let idle = PluginsState::new(vec![released_example()]);
        let mut dialog = PluginsState::new(vec![released_example()]);
        dialog.set_busy(true);
        let mut other = PluginsState::new(vec![released_example()]);
        other.start_work_on(String::from("another"));
        let mut own = PluginsState::new(vec![released_example()]);
        own.start_work_on(String::from("example"));

        assert!(!is_installer_working(&idle));
        assert!(is_installer_working(&dialog));
        assert!(is_installer_working(&other));
        assert!(is_installer_working(&own));
    }
}
