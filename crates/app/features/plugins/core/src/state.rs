use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use iced::widget::svg;
use iced::widget::text_editor::{Action, Motion};
use otty_app_domain::plugin_load::{LoadFailure, PluginLoadFailure};
use otty_plugin_types::{
    CatalogListing, InstallPlan, InstallStep, ProcessStop,
};
use otty_ui_kit::components::context_menu::MenuPlace;
use otty_ui_kit::components::log_view::LogViewState;

use crate::types::{ListedPlugin, PluginsSnapshot, RunningPlugin};

/// A dialog of Plugins mode, over the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Dialog {
    /// Add plugin…: the catalog of the registry.
    AddPlugin,
    /// Add plugin from folder…: the folder.
    AddFolder {
        /// The folder typed so far.
        folder: String,
    },
    /// The install dialog of a plugin found.
    Install {
        /// What was found.
        plan: Box<InstallPlan>,
    },
    /// The log of the plugin with this id.
    Log(String),
    /// The dialog that asks before a plugin is removed.
    Remove {
        /// The plugin id.
        plugin: String,
        /// How many of OTTY's own logins go with it.
        own_logins: usize,
    },
}

/// What the latest update check or reload left to show about one plugin.
/// What it did, such as "Plugin Example updated to 0.5.0", is a
/// notification instead (issue 35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PluginNews {
    /// Why the check or the reload failed, in plain words: its row in the
    /// left panel is signed failed.
    Failed(String),
}

/// The menu of a plugin in the left panel, open at the pointer (issue
/// 37).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PluginMenu {
    plugin: String,
    place: MenuPlace,
}

impl PluginMenu {
    /// The id of the plugin the menu acts on.
    pub(crate) fn plugin(&self) -> &str {
        &self.plugin
    }

    /// Where the menu opens: at the pointer, inside the main area.
    pub(crate) fn place(&self) -> MenuPlace {
        self.place
    }

    /// The menu of the plugin `plugin` at `place`.
    pub(crate) fn new(plugin: String, place: MenuPlace) -> Self {
        Self { plugin, place }
    }
}

/// The state of Plugins mode: the installed plugins, the parts that run,
/// what the checks said, the selected plugin, the search, the open dialog
/// and the open menu of a plugin.
pub(crate) struct PluginsState {
    dialog: Option<Dialog>,
    menu: Option<PluginMenu>,
    plugins: Vec<ListedPlugin>,
    /// The icon of each listed plugin that has one, by its id: made once
    /// when the list comes, so a row or a page copies no SVG.
    icons: HashMap<String, svg::Handle>,
    snapshot: PluginsSnapshot,
    /// The catalog of the registry as the io crate last listed it; `None`
    /// before its first answer.
    catalog: Option<CatalogListing>,
    /// The icon of each plugin of the catalog that has one, by its id:
    /// made once when the catalog comes, so a tile copies no SVG.
    catalog_icons: HashMap<String, svg::Handle>,
    load_failures: BTreeMap<String, LoadFailure>,
    news: BTreeMap<String, PluginNews>,
    too_new: BTreeMap<String, String>,
    selected: Option<String>,
    search: String,
    error: Option<String>,
    is_busy: bool,
    working_on: Option<String>,
    step: Option<InstallStep>,
    home: PathBuf,
    /// The text the Log dialog shows, which can be selected.
    log: LogViewState,
    /// What `log` was filled with, to tell when the plugin wrote more.
    log_source: String,
}

impl PluginsState {
    /// Why OTTY starts the plugin process no more, as the latest snapshot
    /// tells; `None` while it runs or may start.
    pub(crate) fn process_stop(&self) -> Option<ProcessStop> {
        self.snapshot.process_stop
    }

    /// The open dialog, if any.
    pub(crate) fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// The open menu of a plugin in the left panel, if any.
    pub(crate) fn menu(&self) -> Option<&PluginMenu> {
        self.menu.as_ref()
    }

    /// The catalog of the registry, once the io crate listed it.
    pub(crate) fn catalog(&self) -> Option<&CatalogListing> {
        self.catalog.as_ref()
    }

    /// The icon of the plugin `id` of the catalog, when the catalog
    /// brought one.
    pub(crate) fn catalog_icon(&self, id: &str) -> Option<&svg::Handle> {
        self.catalog_icons.get(id)
    }

    /// The installed plugins.
    pub(crate) fn plugins(&self) -> &[ListedPlugin] {
        &self.plugins
    }

    /// The icon of the installed plugin `id`, the one of its first part,
    /// when it can be read.
    pub(crate) fn icon(&self, id: &str) -> Option<&svg::Handle> {
        self.icons.get(id)
    }

    /// The installed plugin `id`.
    pub(crate) fn plugin(&self, id: &str) -> Option<&ListedPlugin> {
        self.plugins.iter().find(|plugin| plugin.id() == id)
    }

    /// The running plugin `id`.
    pub(crate) fn running_plugin(&self, id: &str) -> Option<&RunningPlugin> {
        self.snapshot
            .running
            .iter()
            .find(|running| running.plugin == id)
    }

    /// Why the binary could not load the plugin `id`, when it could not.
    pub(crate) fn load_failure_of(&self, id: &str) -> Option<&LoadFailure> {
        self.load_failures.get(id)
    }

    /// What the checks said about the plugin `id`.
    pub(crate) fn news_of(&self, id: &str) -> Option<&PluginNews> {
        self.news.get(id)
    }

    /// The newer version of the plugin `id` that needs a newer OTTY.
    pub(crate) fn too_new_of(&self, id: &str) -> Option<&str> {
        self.too_new.get(id).map(String::as_str)
    }

    /// The plugin whose page the main area shows; never one that is not
    /// installed.
    pub(crate) fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// The text typed in the search field of the left panel.
    pub(crate) fn search(&self) -> &str {
        &self.search
    }

    /// Why the latest action failed: in the open dialog, or on the page
    /// of the selected plugin.
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether the mode waits for its I/O: its buttons do nothing.
    pub(crate) fn is_busy(&self) -> bool {
        self.is_busy
    }

    /// The plugin whose Reload, Reinstall or Check for updates runs: the
    /// buttons of its page do nothing meanwhile.
    pub(crate) fn working_on(&self) -> Option<&str> {
        self.working_on.as_deref()
    }

    /// The text of the Log dialog, which can be selected.
    pub(crate) fn log(&self) -> &LogViewState {
        &self.log
    }

    /// The step the work that runs reached, before its answer comes.
    pub(crate) fn step(&self) -> Option<&InstallStep> {
        self.step.as_ref()
    }

    /// The user's home folder, which `~` in a typed folder stands for.
    pub(crate) fn home(&self) -> &Path {
        &self.home
    }

    /// No dialog, nothing selected, with the installed plugins `plugins`.
    pub(crate) fn new(plugins: Vec<ListedPlugin>) -> Self {
        Self {
            dialog: None,
            menu: None,
            icons: plugin_icons(&plugins),
            plugins,
            snapshot: PluginsSnapshot::default(),
            catalog: None,
            catalog_icons: HashMap::new(),
            load_failures: BTreeMap::new(),
            news: BTreeMap::new(),
            too_new: BTreeMap::new(),
            selected: None,
            search: String::new(),
            error: None,
            is_busy: false,
            working_on: None,
            step: None,
            home: PathBuf::from("/"),
            log: LogViewState::new(),
            log_source: String::new(),
        }
    }

    /// The same state, with `~` in a typed folder standing for `home`.
    pub(crate) fn with_home(mut self, home: PathBuf) -> Self {
        self.home = home;
        self
    }

    /// Shows `dialog`, with no error. A change that runs keeps running:
    /// only its answer ends it.
    pub(crate) fn show(&mut self, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.error = None;
    }

    /// Closes the open dialog, with no error. A change that runs keeps
    /// running: only its answer ends it.
    pub(crate) fn close_dialog(&mut self) {
        self.dialog = None;
        self.error = None;
    }

    /// Opens the menu `menu` of a plugin in the left panel.
    pub(crate) fn open_menu(&mut self, menu: PluginMenu) {
        self.menu = Some(menu);
    }

    /// Closes the menu of a plugin, if one is open.
    pub(crate) fn close_menu(&mut self) {
        self.menu = None;
    }

    pub(crate) fn dialog_mut(&mut self) -> Option<&mut Dialog> {
        self.dialog.as_mut()
    }

    /// Keeps `plugins`; the selection and the menu go when their plugin is
    /// gone.
    pub(crate) fn set_plugins(&mut self, plugins: Vec<ListedPlugin>) {
        self.icons = plugin_icons(&plugins);
        self.plugins = plugins;

        let selected = self.selected.take();
        self.select(selected);
        let is_menu_gone = self
            .menu
            .as_ref()
            .is_some_and(|menu| self.plugin(menu.plugin()).is_none());
        if is_menu_gone {
            self.menu = None;
        }
    }

    /// Keeps `catalog` as the catalog of the registry the dialog shows.
    pub(crate) fn set_catalog(&mut self, catalog: CatalogListing) {
        self.catalog_icons = catalog_icons(&catalog);
        self.catalog = Some(catalog);
    }

    /// Keeps `snapshot` as what runs now: the running plugins and whether
    /// the plugin process stopped.
    pub(crate) fn set_snapshot(&mut self, snapshot: PluginsSnapshot) {
        self.snapshot = snapshot;
    }

    /// Keeps the plugins the binary could not load in its latest load;
    /// the ones it loaded are no longer broken.
    pub(crate) fn set_load_failures(
        &mut self,
        failures: Vec<PluginLoadFailure>,
    ) {
        self.load_failures = failures
            .into_iter()
            .map(|failure| (failure.plugin, failure.reason))
            .collect();
    }

    pub(crate) fn set_news(&mut self, plugin: &str, news: PluginNews) {
        self.news.insert(plugin.to_string(), news);
    }

    pub(crate) fn forget_news(&mut self, plugin: &str) {
        self.news.remove(plugin);
    }

    pub(crate) fn set_too_new(
        &mut self,
        plugin: &str,
        version: Option<String>,
    ) {
        match version {
            Some(version) => self.too_new.insert(plugin.to_string(), version),
            None => self.too_new.remove(plugin),
        };
    }

    /// Selects the plugin `plugin`, or nothing when it is not installed.
    /// A new selection drops the error of the page shown before.
    pub(crate) fn select(&mut self, plugin: Option<String>) {
        let plugin = plugin.filter(|id| self.plugin(id).is_some());

        if plugin != self.selected && self.dialog.is_none() {
            self.error = None;
        }
        self.selected = plugin;
    }

    pub(crate) fn set_search(&mut self, search: String) {
        self.search = search;
    }

    pub(crate) fn set_error(&mut self, error: Option<String>) {
        self.error = error;
    }

    /// Waits for the I/O of a dialog, or stops waiting: the step of the
    /// work that ended goes.
    pub(crate) fn set_busy(&mut self, is_busy: bool) {
        self.is_busy = is_busy;
        if !is_busy {
            self.step = None;
        }
    }

    /// Shows `text` in the Log dialog from its first line, nothing
    /// selected.
    pub(crate) fn fill_log(&mut self, text: String) {
        let mut log = LogViewState::new();
        log.push_lines(text.lines());
        log.perform(Action::Move(Motion::DocumentStart));

        self.log = log;
        self.log_source = text;
    }

    /// Shows `text` in the Log dialog as [`Self::fill_log`] does, unless
    /// it shows it already: what is selected stays until the plugin
    /// writes more.
    pub(crate) fn update_log(&mut self, text: String) {
        if text != self.log_source {
            self.fill_log(text);
        }
    }

    /// Applies a selection, cursor or scroll action to the text of the
    /// Log dialog.
    pub(crate) fn perform_log_action(&mut self, action: Action) {
        self.log.perform(action);
    }

    /// Reload, Reinstall or Check for updates of the plugin `plugin`
    /// started.
    pub(crate) fn start_work_on(&mut self, plugin: String) {
        self.working_on = Some(plugin);
    }

    /// The work on the page of a plugin ended: its step goes.
    pub(crate) fn end_work_on(&mut self) {
        self.working_on = None;
        self.step = None;
    }

    /// Keeps `step` as where the work that runs is; a step of a work the
    /// user did not ask for, such as the daily update check, is dropped.
    pub(crate) fn set_step(&mut self, step: InstallStep) {
        if self.is_busy || self.working_on.is_some() {
            self.step = Some(step);
        }
    }
}

/// The icon of each of `plugins` that has one, by its id.
fn plugin_icons(plugins: &[ListedPlugin]) -> HashMap<String, svg::Handle> {
    plugins
        .iter()
        .filter_map(|plugin| {
            let icon = svg::Handle::from_memory(plugin.icon()?.to_vec());
            Some((plugin.id().to_string(), icon))
        })
        .collect()
}

/// The icon of each plugin of `catalog` that has one, by its id.
fn catalog_icons(catalog: &CatalogListing) -> HashMap<String, svg::Handle> {
    catalog
        .entries()
        .iter()
        .filter_map(|entry| {
            let icon = svg::Handle::from_memory(entry.icon()?.to_vec());
            Some((entry.id().to_string(), icon))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{agent, local_example, official_example};

    /// Issue 10 of spec 2026-11-27-agents-review-followups: the icon of a
    /// plugin is made once from the bytes read for the list, and made again
    /// only when the list changes.
    #[test]
    fn the_icon_of_a_plugin_is_made_when_the_list_comes() {
        let with_icon =
            official_example().with_icon(agent(), b"<svg/>".to_vec());
        let mut state = PluginsState::new(vec![with_icon, local_example()]);
        let first = state.icon("example").cloned();

        state.set_plugins(vec![local_example()]);

        assert_eq!(first, Some(svg::Handle::from_memory(b"<svg/>".as_slice())));
        assert_eq!(state.icon("example"), None);
    }
}
