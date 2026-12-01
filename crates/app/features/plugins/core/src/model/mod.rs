//! What Plugins mode shows, built from its state: the list of the left
//! panel and the menu of a plugin in it, the page of the selected plugin
//! in the main area, and the dialog open over the window.

mod catalog;
mod details;
mod dialogs;
mod first_action;
mod plugin_menu;
mod progress;
mod side_panel;

#[cfg(test)]
pub(crate) use catalog::catalog_part;
pub(crate) use catalog::{CatalogTileViewModel, CatalogViewModel};
#[cfg(test)]
pub(crate) use details::LastFailureViewModel;
#[cfg(test)]
pub(crate) use details::PartHealthView;
#[cfg(test)]
pub(crate) use details::TrustTagViewModel;
pub(crate) use details::{
    MainViewModel, PartRowViewModel, PluginPageViewModel, SourceViewModel,
    failed,
};
pub(crate) use dialogs::{InstallDialogViewModel, InstallPartViewModel};
#[cfg(test)]
pub(crate) use first_action::FirstAction;
use otty_app_domain::plugin_load::LoadFailure;
use otty_app_i18n::{self as i18n, Key};
use otty_plugin_types::{InstalledFilesError, VersionMark};
use otty_ui_kit::components::log_view::LogViewState;
pub(crate) use plugin_menu::PluginMenuViewModel;
pub(crate) use progress::ProgressViewModel;
#[cfg(test)]
pub(crate) use side_panel::PluginSign;
pub(crate) use side_panel::{
    PluginListRowViewModel, ProcessNote, SidePanelViewModel,
};

use crate::state::{Dialog, PluginsState};
use crate::types::ListedPlugin;

/// What the open dialog shows.
#[derive(Debug, Clone)]
pub(crate) enum DialogViewModel<'a> {
    /// Add plugin…: the catalog of the registry.
    AddPlugin {
        /// A tile for each plugin of the catalog, and how fresh it is.
        catalog: CatalogViewModel,
        /// Why the plugin could not be found or installed.
        error: Option<&'a str>,
        /// The step of the look for the plugin while it runs.
        progress: Option<ProgressViewModel>,
    },
    /// Add plugin from folder…: the folder.
    AddFolder {
        /// The folder typed so far.
        folder: &'a str,
        /// Why no plugin was found there.
        error: Option<&'a str>,
        /// The step of the read of the folder while it runs.
        progress: Option<ProgressViewModel>,
    },
    /// The install dialog.
    Install(InstallDialogViewModel),
    /// The log of a plugin.
    Log {
        /// "Log of Example".
        title: String,
        /// What the plugin wrote, or that it wrote nothing, as text that
        /// can be selected.
        log: &'a LogViewState,
    },
    /// The dialog that asks before a plugin is removed.
    Remove {
        /// "Remove Example?".
        title: String,
        /// "OTTY's own logins of this plugin are removed too: 2", only
        /// when it made any.
        own_logins: Option<String>,
        /// Why the removal failed.
        error: Option<&'a str>,
        /// Whether the removal runs.
        is_busy: bool,
    },
}

impl<'a> DialogViewModel<'a> {
    /// What the open dialog shows; `None` while none is open, or when the
    /// plugin of the dialog is gone, as after a removal elsewhere.
    pub(crate) fn from_state(state: &'a PluginsState) -> Option<Self> {
        let error = state.error();
        let is_busy = state.is_busy();

        let dialog = match state.dialog()? {
            Dialog::AddPlugin => Self::AddPlugin {
                catalog: catalog::catalog_part(state),
                error,
                progress: progress::dialog_progress(state, Key::PluginsLooking),
            },
            Dialog::AddFolder { folder } => Self::AddFolder {
                folder,
                error,
                progress: progress::dialog_progress(state, Key::PluginsLooking),
            },
            Dialog::Install { plan } => {
                Self::Install(dialogs::install_dialog(state, plan))
            },
            Dialog::Log(plugin) => {
                let name = state.plugin(plugin)?.installed().name();
                Self::Log {
                    title: i18n::filled(
                        Key::TplPluginsLogTitle,
                        &[("name", name)],
                    ),
                    log: state.log(),
                }
            },
            Dialog::Remove { plugin, own_logins } => Self::Remove {
                title: i18n::filled(
                    Key::TplPluginsRemoveTitle,
                    &[("name", state.plugin(plugin)?.installed().name())],
                ),
                own_logins: (*own_logins > 0).then(|| {
                    i18n::filled(
                        Key::TplPluginsRemoveOwnLogins,
                        &[("count", &own_logins.to_string())],
                    )
                }),
                error,
                is_busy,
            },
        };

        Some(dialog)
    }
}

/// Why `plugin` is broken, in plain words, or `None` when it reads and
/// loads fine: the catalog blocks its installed version, so it is not
/// loaded (issue 10 of spec 2026-11-27-plugins-on-trust), the manifest of
/// its installed version can not be read, or
/// the binary could not load it, as when its `.wasm` does not match its
/// manifest (issue 17 of spec 2026-11-23-accounts-apart-from-profiles),
/// or its files changed outside OTTY, whether the listing or the load
/// found it (issue 23 of spec 2026-11-25-agents-review).
pub(crate) fn broken_reason(
    state: &PluginsState,
    plugin: &ListedPlugin,
) -> Option<String> {
    if let Some(VersionMark::Blocked { reason }) = plugin.mark() {
        return Some(i18n::filled(
            Key::TplPluginsBlocked,
            &[
                ("version", &plugin.installed().version().to_string()),
                ("reason", reason),
            ],
        ));
    }
    if let Some(error) = plugin.manifest_error() {
        let reason = match error {
            InstalledFilesError::Changed { .. } => files_changed_text(plugin),
            _ => i18n::filled(
                Key::TplPluginsManifestUnreadable,
                &[
                    ("version", &plugin.installed().version().to_string()),
                    ("reason", &error.to_string()),
                ],
            ),
        };
        return Some(reason);
    }

    state
        .load_failure_of(plugin.id())
        .map(|failure| match failure {
            LoadFailure::FilesChanged => files_changed_text(plugin),
            LoadFailure::Refused(reason) => {
                i18n::filled(Key::TplPluginsLoadFailed, &[("reason", reason)])
            },
        })
}

/// "The files of plugin {name} changed outside OTTY": why `plugin` is
/// broken, and the error notification that tells it.
pub(crate) fn files_changed_text(plugin: &ListedPlugin) -> String {
    i18n::filled(
        Key::TplPluginsFilesChanged,
        &[("name", plugin.installed().name())],
    )
}
