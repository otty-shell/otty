//! The menu of a plugin in the left panel (issue 37): the actions of its
//! page, Reload for a local plugin or Check for updates for one from a
//! repository, Reinstall for a broken one from a repository, Show log and
//! Remove….

use otty_ui_kit::components::context_menu::MenuPlace;

use super::first_action::{FirstAction, is_installer_working};
use crate::state::PluginsState;

/// What the open menu of a plugin shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PluginMenuViewModel {
    /// The plugin id.
    pub(crate) id: String,
    /// Reload, Reinstall or Check for updates, the first item.
    pub(crate) first_action: FirstAction,
    /// Whether the installer works: the items that change the plugin do
    /// nothing.
    pub(crate) is_installer_working: bool,
    /// Where the menu opens.
    pub(crate) place: MenuPlace,
}

impl PluginMenuViewModel {
    /// The open menu of `state`; `None` while none is open, or when its
    /// plugin is gone.
    pub(crate) fn from_state(state: &PluginsState) -> Option<Self> {
        let menu = state.menu()?;
        let id = menu.plugin();
        let plugin = state.plugin(id)?;

        Some(Self {
            id: id.to_string(),
            first_action: FirstAction::of(state, plugin),
            is_installer_working: is_installer_working(state),
            place: menu.place(),
        })
    }
}

#[cfg(test)]
mod tests {
    use iced::{Point, Size};

    use super::*;
    use crate::state::PluginMenu;
    use crate::testing::{local_example, released_example};

    fn place() -> MenuPlace {
        MenuPlace::new(Point::new(40.0, 120.0), Size::new(1024.0, 768.0))
    }

    fn with_menu(state: &mut PluginsState) {
        state.open_menu(PluginMenu::new(String::from("example"), place()));
    }

    #[test]
    fn no_open_menu_shows_nothing() {
        let state = PluginsState::new(vec![released_example()]);

        assert!(PluginMenuViewModel::from_state(&state).is_none());
    }

    /// A local plugin reloads; one from a repository checks for updates.
    #[test]
    fn the_menu_knows_a_local_plugin() {
        let mut local = PluginsState::new(vec![local_example()]);
        with_menu(&mut local);
        let mut released = PluginsState::new(vec![released_example()]);
        with_menu(&mut released);

        let local = PluginMenuViewModel::from_state(&local).expect("menu");
        let released =
            PluginMenuViewModel::from_state(&released).expect("menu");

        assert_eq!(local.first_action, FirstAction::Reload);
        assert_eq!(released.first_action, FirstAction::CheckForUpdates);
        assert_eq!(released.place, place());
    }

    /// Issue 17 of spec 2026-11-23-accounts-apart-from-profiles: a broken
    /// plugin from a repository reinstalls.
    #[test]
    fn the_menu_knows_a_broken_plugin() {
        let mut broken = PluginsState::new(vec![released_example()]);
        broken.set_load_failures(vec![crate::testing::load_failure(
            "example", "no wasm",
        )]);
        with_menu(&mut broken);

        let broken = PluginMenuViewModel::from_state(&broken).expect("menu");

        assert_eq!(broken.first_action, FirstAction::Reinstall);
    }

    /// While a change runs the items that change the plugin do nothing.
    #[test]
    fn the_menu_knows_a_change_runs() {
        let mut state = PluginsState::new(vec![released_example()]);
        with_menu(&mut state);
        state.set_busy(true);

        let vm = PluginMenuViewModel::from_state(&state).expect("menu");

        assert!(vm.is_installer_working);
    }
}
