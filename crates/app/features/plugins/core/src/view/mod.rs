//! The views of Plugins mode: the left panel of the installed plugins,
//! the Add plugin menu under its chevron and the menu of a plugin, the
//! page of the selected plugin in the main area, and the dialogs over the
//! window, Add plugin… with the catalog of the registry.

pub(crate) mod add_menu;
mod catalog;
pub(crate) mod details;
mod forms;
mod install;
pub(crate) mod plugin_menu;
mod progress;
pub(crate) mod side_panel;

pub(crate) use forms::FOLDER_FIELD;
use iced::Element;
use otty_ui_kit::palette::UiPalette;

use crate::event::PluginsIntent;
use crate::model::DialogViewModel;

/// Render the open dialog as its view model shows it.
pub(crate) fn dialog<'a>(
    vm: DialogViewModel<'a>,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    match vm {
        DialogViewModel::AddPlugin {
            catalog,
            error,
            progress,
        } => forms::add_plugin(catalog, error, progress, palette),
        DialogViewModel::AddFolder {
            folder,
            error,
            progress,
        } => forms::add_folder(folder, error, progress, palette),
        DialogViewModel::Install(dialog) => install::install(dialog, palette),
        DialogViewModel::Log { title, log } => forms::log(title, log, palette),
        DialogViewModel::Remove {
            title,
            own_logins,
            error,
            is_busy,
        } => forms::remove(title, own_logins, error, is_busy, palette),
    }
}
