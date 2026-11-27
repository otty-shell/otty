use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use otty_plugin_manifest::PartRef;
use otty_plugin_process::ProcessHealth;
use otty_plugin_releases::{InstallPlan, InstallStep, PendingUpdate};
use otty_ui_kit::components::context_menu::MenuPlace;

use crate::types::{
    ListedPlugin, LoadFailure, PluginLoadFailure, RunningPlugin,
};

/// A dialog of Plugins mode, over the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Dialog {
    /// Add plugin…: the GitHub link.
    AddUrl {
        /// The link typed so far.
        url: String,
    },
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
    /// The update dialog of the plugin with this id.
    Update {
        /// The plugin id.
        plugin: String,
    },
    /// What one part of an installed plugin can access.
    CanAccess {
        /// The plugin id.
        plugin: String,
        /// The part.
        part: PartRef,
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
    /// A newer version waits for the user's OK: Review on its page.
    Waiting(Box<PendingUpdate>),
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
    running: Vec<RunningPlugin>,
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
    process: ProcessHealth,
}

impl PluginsState {
    /// Whether the plugin process runs, as the binary's client of it
    /// tells.
    pub(crate) fn process(&self) -> &ProcessHealth {
        &self.process
    }

    /// The open dialog, if any.
    pub(crate) fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// The open menu of a plugin in the left panel, if any.
    pub(crate) fn menu(&self) -> Option<&PluginMenu> {
        self.menu.as_ref()
    }

    /// The installed plugins.
    pub(crate) fn plugins(&self) -> &[ListedPlugin] {
        &self.plugins
    }

    /// The installed plugin `id`.
    pub(crate) fn plugin(&self, id: &str) -> Option<&ListedPlugin> {
        self.plugins.iter().find(|plugin| plugin.id() == id)
    }

    /// The running plugin `id`.
    pub(crate) fn running_plugin(&self, id: &str) -> Option<&RunningPlugin> {
        self.running.iter().find(|running| running.plugin == id)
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

    /// The waiting update of the plugin `id`.
    pub(crate) fn waiting_update(&self, id: &str) -> Option<&PendingUpdate> {
        match self.news.get(id)? {
            PluginNews::Waiting(update) => Some(update),
            _ => None,
        }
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
            plugins,
            running: Vec::new(),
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
            process: ProcessHealth::default(),
        }
    }

    /// The same state, with `~` in a typed folder standing for `home`.
    pub(crate) fn with_home(mut self, home: PathBuf) -> Self {
        self.home = home;
        self
    }

    /// Shows `dialog`, with no error and nothing waited for.
    pub(crate) fn show(&mut self, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.error = None;
        self.set_busy(false);
    }

    /// Closes the open dialog, with no error and nothing waited for.
    pub(crate) fn close_dialog(&mut self) {
        self.dialog = None;
        self.error = None;
        self.set_busy(false);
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

    /// Watches `process`, the plugin process the plugins run in.
    pub(crate) fn watch_process(&mut self, process: ProcessHealth) {
        self.process = process;
    }

    pub(crate) fn set_running(&mut self, running: Vec<RunningPlugin>) {
        self.running = running;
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
