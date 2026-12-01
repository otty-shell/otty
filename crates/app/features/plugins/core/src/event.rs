use std::path::PathBuf;

use iced::widget::Id;
use iced::widget::text_editor::Action;
use otty_app_domain::mode::Mode;
use otty_app_domain::place::AppPlace;
use otty_app_domain::plugin_load::{PartsToLoad, PluginLoadFailure};
use otty_app_domain::plugins::{PluginNotes, PluginsPlace};
use otty_app_domain::web_page::{PageOpenError, WebPage};
use otty_plugin_manifest::PartRef;
use otty_plugin_types::{
    CatalogListing, InstallError, InstallPlan, InstallStep, UpdateOutcome,
    UpdateReport,
};

use crate::types::{ListedPlugin, PluginsSnapshot};

/// The installed plugins after a change, as `otty-app-plugins-io` read
/// them again, or why the change did not happen.
pub type ChangeAnswer = Result<Vec<ListedPlugin>, InstallError>;

/// What Plugins mode is asked to do: a press in its views, the answer of
/// its I/O, or news from the binary. The items of the menu of a plugin
/// send the intents of the buttons of its page, and the menu closes.
#[derive(Debug, Clone)]
pub enum PluginsIntent {
    /// Show `PluginsPlace` in the mode: from Settings, from "Read by" or a
    /// need of Agents mode. The binary switches to the mode first.
    Open(PluginsPlace),
    /// A press on a plugin of the left panel: its page.
    Select(String),
    /// A right click on a plugin of the left panel: its menu at the
    /// pointer, with the actions of its page. What is selected stays.
    OpenMenu(String),
    /// A press away from the menu of a plugin, or Esc: it closes.
    CloseMenu,
    /// The search field of the left panel was edited or cleared.
    SearchChanged(String),
    /// Cancel or the close cross of a dialog, or Esc: the dialog closes.
    Back,
    /// The binary showed this mode: Plugins mode reads the catalog of the
    /// registry again when it opens.
    ModeChanged(Mode),
    /// Add plugin…: the catalog of the registry.
    AddPlugin,
    /// Add plugin from folder…: the field for a folder.
    AddFromFolder,
    /// The folder was edited.
    FolderChanged(String),
    /// Next under the folder: find the plugin there.
    Find,
    /// Install of a plugin of the catalog in Add plugin…: find the newest
    /// version of the plugin with this id that this OTTY can install.
    InstallFromCatalog(String),
    /// The catalog was read, or kept from before, or is missing, with the
    /// installed plugins as they are after it: a version it blocks is no
    /// longer loaded.
    CatalogRead {
        /// The plugins of the catalog and how fresh it is.
        catalog: CatalogListing,
        /// The installed plugins with what the catalog says of them;
        /// `None` when the work stopped before it answered.
        plugins: Option<Vec<ListedPlugin>>,
    },
    /// The plugin was found and checked, or why not.
    Found(Result<Box<InstallPlan>, InstallError>),
    /// Install of the install dialog.
    Install,
    /// The switch of a part was flipped.
    SetPartOn {
        /// The plugin id.
        plugin: String,
        /// The part.
        part: PartRef,
        /// Whether the part is to be on.
        on: bool,
    },
    /// Try again of a paused part.
    TryAgain {
        /// The plugin id.
        plugin: String,
        /// The part.
        part: PartRef,
    },
    /// Copy report of the last failed call of a part: the report.
    CopyReport(String),
    /// Check for updates of a plugin.
    CheckForUpdates(String),
    /// Reload of a local plugin.
    Reload(String),
    /// Reinstall of a broken plugin from a repository: its source again.
    Reinstall(String),
    /// Show log of a plugin.
    ShowLog(String),
    /// A selection, cursor or scroll action in the text of the open Log
    /// dialog.
    LogAction(Action),
    /// Open repository of a plugin; answer [`PluginsIntent::PageOpened`].
    OpenRepository(String),
    /// The browser was asked to open a page; the error is why it could
    /// not be started.
    PageOpened(Result<(), PageOpenError>),
    /// Remove of a plugin: the dialog that asks first.
    AskRemove(String),
    /// Remove of that dialog.
    Remove,
    /// The work that runs reached this step, such as a download: the open
    /// dialog or the page that started it shows it until the answer comes.
    Progressed(InstallStep),
    /// A switch of a part on or off finished.
    Changed(ChangeAnswer),
    /// An install finished. It carries the plugin it installed, so the
    /// answer does not depend on the dialog open when it comes.
    Installed {
        /// The id of the plugin it installed.
        plugin: String,
        /// The installed plugins after it, or why it failed.
        answer: ChangeAnswer,
    },
    /// A removal finished. It carries the plugin it removed, so Agents
    /// mode is told even when the user left the dialog before it ended.
    Removed {
        /// The id of the plugin it removed.
        plugin: String,
        /// The installed plugins after it, or why it failed.
        answer: ChangeAnswer,
    },
    /// Update checks finished, the daily one or Check for updates, with
    /// the plugins as they are after them.
    Checked {
        /// What each check did.
        reports: Vec<UpdateReport>,
        /// The installed plugins after the checks; `None` when the work
        /// stopped before it answered, and the mode keeps the list it has.
        plugins: Option<Vec<ListedPlugin>>,
        /// Whether the user asked for the check: "Up to date" shows too.
        asked: bool,
    },
    /// Reload of a local plugin finished.
    Reloaded {
        /// The plugin id.
        plugin: String,
        /// What it did, or why not.
        outcome: Result<UpdateOutcome, InstallError>,
        /// The installed plugins after it; `None` when the work stopped
        /// before it answered, and the mode keeps the list it has.
        plugins: Option<Vec<ListedPlugin>>,
    },
    /// Reinstall of a broken plugin finished.
    Reinstalled {
        /// The plugin id.
        plugin: String,
        /// What it did, or why not.
        outcome: Result<UpdateOutcome, InstallError>,
        /// The installed plugins after it; `None` when the work stopped
        /// before it answered, and the mode keeps the list it has.
        plugins: Option<Vec<ListedPlugin>>,
    },
    /// The timer of the daily update check.
    UpdateTick,
    /// What runs changed: a new log line, a part that paused or ran again,
    /// a plugin process that stopped. `otty-app-plugins-io` sends it when
    /// it sees the change; the page shows this snapshot.
    Snapshot(PluginsSnapshot),
    /// Restart plugins, after the plugin process stopped too often.
    RestartPlugins,
    /// The binary loaded the parts that are on: the plugins it could not
    /// load, which are broken. What runs comes as
    /// [`PluginsIntent::Snapshot`].
    Loaded {
        /// The plugins that were not loaded, with why.
        failed: Vec<PluginLoadFailure>,
    },
}

/// What Plugins mode reports to the binary. The work that finds, installs,
/// updates, reloads or reinstalls a plugin sends each step it reaches as
/// [`PluginsIntent::Progressed`] before its answer.
#[derive(Debug, Clone, PartialEq)]
pub enum PluginsOutcome {
    /// Move the keyboard focus to this field, such as the folder of Add
    /// plugin from folder….
    FocusField(Id),
    /// Read the catalog of the registry again, when an hour has passed
    /// since it was last read: Plugins mode opened; answer
    /// [`PluginsIntent::CatalogRead`].
    RefreshCatalog,
    /// Read the catalog of the registry at once: Add plugin opened, so the
    /// user sees what was published a minute ago; answer
    /// [`PluginsIntent::CatalogRead`].
    ReadCatalog,
    /// Find the newest version of the plugin with this id in the catalog;
    /// answer [`PluginsIntent::Found`].
    FindInCatalog(String),
    /// Find the plugin in this folder; answer [`PluginsIntent::Found`].
    FindLocal(PathBuf),
    /// Install the plugin of the plan; answer [`PluginsIntent::Installed`].
    Install {
        /// What the install dialog showed.
        plan: Box<InstallPlan>,
    },
    /// Turn a part on or off; answer [`PluginsIntent::Changed`].
    SetPartOn {
        /// The plugin id.
        plugin: String,
        /// The part.
        part: PartRef,
        /// Whether it is to be on.
        on: bool,
    },
    /// Remove a plugin; answer [`PluginsIntent::Removed`].
    Remove(String),
    /// The plugin with this id was removed, its own login folders with it:
    /// Agents mode forgets those own logins.
    Removed(String),
    /// Look for a newer version of a plugin in the catalog; answer
    /// [`PluginsIntent::Checked`].
    CheckUpdate(String),
    /// Run the daily update check when a day has passed since the last
    /// one, which reads the catalog again; answer
    /// [`PluginsIntent::Checked`].
    CheckUpdatesIfDue,
    /// Read the folder of a local plugin again; answer
    /// [`PluginsIntent::Reloaded`].
    Reload(String),
    /// Install the source of a broken plugin again; answer
    /// [`PluginsIntent::Reinstalled`].
    Reinstall(String),
    /// Open this page in the user's browser, such as a repository; answer
    /// [`PluginsIntent::PageOpened`].
    OpenPage(WebPage),
    /// Put this text on the clipboard, such as the report of a failed
    /// call.
    CopyText(String),
    /// The parts that are on changed: load these into Agents mode.
    LoadParts(Vec<PartsToLoad>),
    /// What Agents mode shows of the plugins changed: the parts that are
    /// off and the parts of broken plugins.
    Notes(PluginNotes),
    /// Try again of a paused part: start it again, its count of failures
    /// from zero, and Agents mode reads again. The next
    /// [`PluginsIntent::Snapshot`] shows it running.
    TryAgain {
        /// The plugin id.
        plugin: String,
        /// The part.
        part: PartRef,
    },
    /// Start the plugin process again after it stopped too often.
    RestartPlugins,
    /// Tell the user what an action did, such as "Plugin Example
    /// reloaded": a neutral notification (issue 35).
    Done(String),
    /// Tell the user why an action failed, such as "Plugin Example could
    /// not be reloaded: …": an error notification (issue 35).
    Failed(String),
    /// Tell the user about a broken plugin, such as "The files of plugin
    /// Example changed outside OTTY": an error notification whose press
    /// opens `place`, the plugin's page (issue 23 of spec
    /// 2026-11-25-agents-review).
    FailedWithPlace {
        /// The text, in the user's language.
        text: String,
        /// The place a press opens.
        place: AppPlace,
    },
}
