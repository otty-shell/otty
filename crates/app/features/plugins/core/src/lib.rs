//! Plugins mode of the OTTY app (spec 2026-11-19-agent-plugins,
//! Decision 12, "Install and update flow", "UI changes"; issue 30): the
//! installed plugins in the left panel with a search by name, Add
//! plugin… with the catalog of the registry (issue 10 of spec
//! 2026-11-27-plugins-on-trust) and, in the menu under its chevron, Add
//! plugin from folder…; the page of the selected plugin in the main area
//! with a switch for each of its parts and their health, and why the
//! catalog yanked or blocked its version; the install dialog with each
//! part and the warning that a plugin gets full access to the computer
//! (ADR 0002), and the daily update check, whose updates install on their
//! own. The mode asks for the catalog again each time it opens and with
//! Add plugin…, and the io crate reads it at most once an hour. Settings
//! and the links and needs of Agents mode open the mode at a
//! [`PluginsPlace`]. Two plugins may serve one id: every part that is on
//! reads, and nothing is asked (issue 29). A right click on a plugin in
//! the left panel opens its menu with the actions of its page (issue 37).
//!
//! The mode touches no network and no disk. It reports what it needs as
//! a [`PluginsOutcome`]; `otty-app-plugins-io` does it and answers with a
//! [`PluginsIntent`]. When the installed plugins change, the mode reports
//! [`PluginsOutcome::LoadParts`] and the binary loads the parts that are
//! on into Agents mode, leaving out a plugin whose version the catalog
//! blocks, and [`PluginsOutcome::Notes`] with what Agents mode shows of
//! the plugins: the parts that are off and the parts of broken plugins.
//!
//! [`PluginsPlace`]: otty_app_domain::plugins::PluginsPlace
//!
//! # Example
//!
//! ```
//! use std::path::PathBuf;
//!
//! use otty_app_domain::plugins::PluginsPlace;
//! use otty_app_plugins::{
//!     Plugins, PluginsCtx, PluginsIntent, PluginsOutcome,
//! };
//! use otty_app_slots::Component;
//!
//! let mut plugins = Plugins::new(Vec::new(), PathBuf::from("/home/user"));
//! let ctx = PluginsCtx::default();
//!
//! let opened = plugins
//!     .reduce(PluginsIntent::Open(PluginsPlace::AddPlugin), ctx.clone());
//! let install = plugins.reduce(
//!     PluginsIntent::InstallFromCatalog(String::from("anthropic")),
//!     ctx,
//! );
//!
//! assert_eq!(opened, vec![PluginsOutcome::RefreshCatalog]);
//! assert!(plugins.has_dialog());
//! assert_eq!(
//!     install,
//!     vec![PluginsOutcome::FindInCatalog(String::from("anthropic"))]
//! );
//! ```

mod ctx;
mod event;
mod model;
mod notes;
mod reducer;
mod state;
#[cfg(test)]
mod testing;
mod types;
mod view;
mod words;

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

pub use ctx::PluginsCtx;
pub use event::{ChangeAnswer, PluginsIntent, PluginsOutcome};
use iced::{Element, Subscription};
use model::{
    DialogViewModel, MainViewModel, PluginMenuViewModel, SidePanelViewModel,
};
use otty_app_domain::plugin_load::PartsToLoad;
use otty_app_domain::plugins::PluginNotes;
use otty_app_slots::{
    Component, MainArea, MainContent, Overlay, Overlays, SectionMessage,
    SectionState,
};
use otty_app_theme::theme::ThemeProps;
use otty_ui_kit::components::menu::Menu;
use state::PluginsState;
pub use types::{ListedPlugin, PluginsSnapshot, RunningPart, RunningPlugin};

/// How often the mode asks whether the daily update check is due.
const UPDATE_TICK: Duration = Duration::from_secs(60 * 60);

/// Plugins mode: the installed plugins, the parts that run, what the
/// update checks said, the selected plugin, the search and the dialog
/// while it is open.
pub struct Plugins {
    state: PluginsState,
}

impl Plugins {
    /// Whether a dialog of the mode is open: the install or update dialog,
    /// Add plugin…, the log or the question before Remove.
    pub fn has_dialog(&self) -> bool {
        self.state.dialog().is_some()
    }

    /// Whether the menu of a plugin in the left panel is open.
    pub fn has_menu(&self) -> bool {
        PluginMenuViewModel::from_state(&self.state).is_some()
    }

    /// What Agents mode shows of the installed plugins: the parts that are
    /// off and the updates that wait.
    pub fn notes(&self) -> PluginNotes {
        notes::notes(&self.state)
    }

    /// The parts that are on of the installed plugins, to load into Agents
    /// mode at start; none of a plugin whose version the kept catalog
    /// blocks.
    pub fn parts_to_load(&self) -> Vec<PartsToLoad> {
        self.state
            .plugins()
            .iter()
            .filter_map(ListedPlugin::parts_to_load)
            .collect()
    }

    /// Left panel of the mode under the switcher: the installed plugins,
    /// the search and the Add plugin split button. Its plus sends
    /// [`PluginsIntent::AddPlugin`]; its chevron sends
    /// [`SectionMessage::OpenMenu`], and the frame opens
    /// [`Plugins::add_menu`] and keeps whether it is open in `section`.
    pub fn left_panel<'a>(
        &'a self,
        theme: ThemeProps<'a>,
        section: SectionState,
    ) -> Element<'a, SectionMessage<PluginsIntent>> {
        let vm = SidePanelViewModel::from_state(&self.state);

        view::side_panel::view(vm, section, theme.theme.ui())
    }

    /// The menu under the chevron of Add plugin: Add plugin… from the
    /// catalog and Add plugin from folder…. The frame opens, places and
    /// closes it, as the menus of the other section headers.
    pub fn add_menu(&self, theme: ThemeProps<'_>) -> Menu<PluginsIntent> {
        view::add_menu::menu(theme.theme.ui())
    }

    /// No dialog and nothing selected, with the installed plugins
    /// `plugins` as `otty-app-plugins-io` read them at start; `~` in a
    /// typed folder stands for `home`.
    pub fn new(plugins: Vec<ListedPlugin>, home: PathBuf) -> Self {
        Self {
            state: PluginsState::new(plugins).with_home(home),
        }
    }
}

impl Component for Plugins {
    type Intent = PluginsIntent;
    type Outcome = PluginsOutcome;
    type Ctx<'a> = PluginsCtx;

    fn reduce(
        &mut self,
        intent: PluginsIntent,
        ctx: PluginsCtx,
    ) -> Vec<PluginsOutcome> {
        reducer::reduce(&mut self.state, intent, &ctx)
    }

    /// The timer of the daily update check: once an hour the mode asks
    /// whether a day has passed since the last check.
    fn subscription(&self) -> Subscription<PluginsIntent> {
        iced::time::every(UPDATE_TICK).map(|_| PluginsIntent::UpdateTick)
    }
}

impl MainArea for Plugins {
    type Screen = PluginsScreen;

    /// The page of the selected plugin, or the card that says what to do;
    /// the ages of the last failures count up to `now`.
    fn main_area<'a>(
        &'a self,
        theme: ThemeProps<'a>,
        now: SystemTime,
    ) -> MainContent<'a, PluginsIntent, PluginsScreen> {
        let vm = MainViewModel::from_state(&self.state, now);
        let id = match &vm {
            MainViewModel::Hint { .. } => PluginsScreen::Hint,
            MainViewModel::Plugin(page) => {
                PluginsScreen::Plugin(page.id.clone())
            },
        };

        MainContent::Screen {
            id,
            content: view::details::view(vm, theme.theme.ui()),
        }
    }
}

impl Overlays for Plugins {
    /// The open dialog, in the middle of the window over a dimmed layer,
    /// or else the menu of a plugin at the pointer. Esc closes either, and
    /// Cancel, the cross and a press on the dimmed layer the dialog.
    fn overlay<'a>(
        &'a self,
        theme: ThemeProps<'a>,
    ) -> Option<Overlay<'a, PluginsIntent>> {
        let palette = theme.theme.ui();

        if let Some(vm) = DialogViewModel::from_state(&self.state) {
            return Some(Overlay::dialog(view::dialog(vm, palette)));
        }

        let vm = PluginMenuViewModel::from_state(&self.state)?;
        Some(Overlay::menu(view::plugin_menu::view(vm, palette)))
    }
}

/// Which screen fills the main area of Plugins mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginsScreen {
    /// The card that says what to do.
    Hint,
    /// The page of the plugin with this id.
    Plugin(String),
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;
    use otty_app_domain::plugins::PluginsPlace;
    use otty_app_i18n::{self as i18n, Key};
    use otty_app_slots::OverlayKind;
    use otty_app_theme::theme::ThemeManager;
    use otty_plugin_types::VersionMark;

    use super::*;
    use crate::testing::{official_example, with_id};

    /// Issue 30: the left panel lists the plugins and the main area shows
    /// the page of the selected one.
    #[test]
    fn the_left_panel_lists_the_plugins_and_the_main_area_the_selected() {
        let themes = ThemeManager::new();
        let theme = ThemeProps::new(themes.current());
        let mut plugins =
            Plugins::new(vec![official_example()], PathBuf::from("/home/user"));
        let _ = plugins.reduce(
            PluginsIntent::Open(PluginsPlace::Plugin(String::from("example"))),
            PluginsCtx::default(),
        );

        let mut panel = simulator(
            plugins.left_panel(theme, SectionState::new(true, false)),
        );
        let mut main = simulator(
            plugins
                .main_area(theme, crate::testing::now())
                .into_element(theme),
        );

        assert!(panel.find("Example").is_ok());
        assert!(main.find(i18n::t(Key::PluginsOfficial)).is_ok());
        assert!(plugins.overlay(theme).is_none());
    }

    /// A dialog of the mode lies over the window.
    #[test]
    fn a_dialog_of_the_mode_is_an_overlay() {
        let themes = ThemeManager::new();
        let theme = ThemeProps::new(themes.current());
        let mut plugins = Plugins::new(Vec::new(), PathBuf::from("/home/user"));

        let _ = plugins.reduce(PluginsIntent::AddPlugin, PluginsCtx::default());

        let dialog = plugins.overlay(theme).expect("the dialog");
        assert!(plugins.has_dialog());
        assert_eq!(dialog.kind(), OverlayKind::Dialog);
        let mut ui = simulator(dialog.into_content());
        assert!(ui.find(i18n::t(Key::PluginsAddPluginTitle)).is_ok());
    }

    /// Issue 37: the menu of a plugin lies over the window as a menu, and
    /// a dialog it opens lies over it in its place.
    #[test]
    fn the_menu_of_a_plugin_is_an_overlay() {
        let themes = ThemeManager::new();
        let theme = ThemeProps::new(themes.current());
        let mut plugins =
            Plugins::new(vec![official_example()], PathBuf::from("/home/user"));

        let _ = plugins.reduce(
            PluginsIntent::OpenMenu(String::from("example")),
            PluginsCtx::default(),
        );
        let menu = plugins.overlay(theme).map(|overlay| overlay.kind());
        let has_menu = plugins.has_menu();
        let _ = plugins.reduce(
            PluginsIntent::ShowLog(String::from("example")),
            PluginsCtx::default(),
        );

        assert_eq!(menu, Some(OverlayKind::Menu));
        assert!(has_menu);
        assert!(!plugins.has_menu());
        assert_eq!(
            plugins.overlay(theme).map(|overlay| overlay.kind()),
            Some(OverlayKind::Dialog)
        );
    }

    /// A main area of 900 by 1600 px, much taller than any page.
    const TALL: iced::Size = iced::Size::new(900.0, 1600.0);

    /// The main area of `plugins` drawn in a [`TALL`] window.
    fn tall_main_area<'a>(
        plugins: &'a Plugins,
        theme: ThemeProps<'a>,
    ) -> iced_test::Simulator<'a, PluginsIntent> {
        let content = plugins
            .main_area(theme, crate::testing::now())
            .into_element(theme);

        iced_test::Simulator::with_size(
            iced::Settings::default(),
            TALL,
            content,
        )
    }

    /// Issue 39: the page of a plugin starts at the top of the main area
    /// and runs down, as the pages of Agents mode do; it is no card.
    #[test]
    fn the_page_of_a_plugin_starts_at_the_top() {
        let mut plugins =
            Plugins::new(vec![official_example()], PathBuf::from("/home/user"));
        let _ = plugins.reduce(
            PluginsIntent::Open(PluginsPlace::Plugin(String::from("example"))),
            PluginsCtx::default(),
        );
        let themes = ThemeManager::new();
        let mut ui =
            tall_main_area(&plugins, ThemeProps::new(themes.current()));

        let trust = ui
            .find(i18n::t(Key::PluginsOfficial))
            .expect("the header shows")
            .bounds();

        assert!(trust.y < 80.0, "the header is at the top: {trust:?}");
    }

    /// Issue 39: the card that says what to do stays in the middle of the
    /// main area.
    #[test]
    fn the_hint_card_stays_in_the_middle() {
        let plugins =
            Plugins::new(vec![official_example()], PathBuf::from("/home/user"));
        let themes = ThemeManager::new();
        let mut ui =
            tall_main_area(&plugins, ThemeProps::new(themes.current()));

        let title = ui
            .find(i18n::t(Key::PluginsNoneSelected))
            .expect("the card shows")
            .bounds();

        // The title starts at the left of the card, which is in the middle.
        assert!(
            (title.center_y() - TALL.height / 2.0).abs() < 200.0,
            "the card is in the middle: {title:?}"
        );
        assert!(title.x > TALL.width / 5.0, "{title:?}");
    }

    #[test]
    fn the_parts_that_are_on_are_loaded_at_start() {
        let plugins =
            Plugins::new(vec![official_example()], PathBuf::from("/home/user"));

        let parts = plugins.parts_to_load();

        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].on.len(), 2);
        assert!(plugins.notes().off_parts.is_empty());
    }

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: a plugin whose
    /// version the catalog blocks is not loaded at start, and its parts
    /// show broken in Agents mode; a yanked one still loads.
    #[test]
    fn a_blocked_plugin_is_not_loaded_at_start() {
        let blocked = official_example().with_mark(VersionMark::Blocked {
            reason: String::from("steals keys"),
        });
        let yanked = with_id("kimi", "https://github.com/someone/kimi")
            .with_mark(VersionMark::Yanked {
                reason: String::from("a bug"),
                can_update: false,
            });
        let plugins =
            Plugins::new(vec![blocked, yanked], PathBuf::from("/home/user"));

        let parts = plugins.parts_to_load();

        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].plugin.id(), "kimi");
        assert_eq!(plugins.notes().broken_parts.len(), 2);
    }
}
