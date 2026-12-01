//! The first action of a plugin, the same on its page and in its menu in
//! the left panel: Reload for a local plugin, Check for updates for one
//! the catalog blocks, Reinstall for a broken one from the registry,
//! Update for one whose version the catalog yanked when a newer version
//! runs here, else Check for updates; and the one rule for when it does
//! nothing.

use otty_app_i18n::{self as i18n, Key};
use otty_plugin_types::{Trust, VersionMark};

use super::broken_reason;
use crate::event::PluginsIntent;
use crate::state::PluginsState;
use crate::types::ListedPlugin;

/// The action a plugin offers first, before Show log and Remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FirstAction {
    /// A local plugin is read from its folder again.
    Reload,
    /// A broken plugin from the registry is installed again.
    Reinstall,
    /// A plugin whose version the catalog yanked is updated to the newest
    /// version that runs here.
    Update,
    /// A healthy plugin from the registry looks for a newer version.
    CheckForUpdates,
}

impl FirstAction {
    /// The first action of `plugin` in `state`: Reload for a local plugin,
    /// broken or not; Check for updates for one the catalog blocks, as a
    /// newer version replaces it; Reinstall for a broken one from the
    /// registry; Update for a yanked one with a newer version; else Check
    /// for updates.
    pub(crate) fn of(state: &PluginsState, plugin: &ListedPlugin) -> Self {
        let can_update = matches!(
            plugin.mark(),
            Some(VersionMark::Yanked {
                can_update: true,
                ..
            })
        );

        if plugin.installed().trust() == Trust::Local {
            Self::Reload
        } else if plugin.is_blocked() {
            Self::CheckForUpdates
        } else if broken_reason(state, plugin).is_some() {
            Self::Reinstall
        } else if can_update {
            Self::Update
        } else {
            Self::CheckForUpdates
        }
    }

    /// Its label: "Reload", "Reinstall", "Update" or "Check for updates".
    pub(crate) fn label(self) -> &'static str {
        let key = match self {
            Self::Reload => Key::PluginsReload,
            Self::Reinstall => Key::PluginsReinstall,
            Self::Update => Key::PluginsUpdate,
            _ => Key::PluginsCheckForUpdates,
        };

        i18n::t(key)
    }

    /// What a press on it sends for the plugin `plugin`: Update installs
    /// the newest version as Check for updates does.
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

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: a yanked version
    /// offers Update when a newer version runs here, else Check for
    /// updates, with Remove next to it; a blocked one, Check for updates
    /// though it is broken.
    #[test]
    fn a_yanked_or_blocked_version_offers_its_action() {
        let yanked = |can_update| {
            PluginsState::new(vec![released_example().with_mark(
                VersionMark::Yanked {
                    reason: String::from("a bug"),
                    can_update,
                },
            )])
        };
        let blocked = PluginsState::new(vec![released_example().with_mark(
            VersionMark::Blocked {
                reason: String::from("harm"),
            },
        )]);

        assert_eq!(first_of(&yanked(true)), FirstAction::Update);
        assert_eq!(first_of(&yanked(false)), FirstAction::CheckForUpdates);
        assert_eq!(first_of(&blocked), FirstAction::CheckForUpdates);
        assert_eq!(FirstAction::Update.label(), i18n::t(Key::PluginsUpdate));
        assert!(matches!(
            FirstAction::Update.intent(String::from("example")),
            PluginsIntent::CheckForUpdates(id) if id == "example"
        ));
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
