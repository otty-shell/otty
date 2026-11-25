//! The views of Plugins mode: the left panel of the installed plugins,
//! the Add plugin menu under its chevron and the menu of a plugin, the
//! page of the selected plugin in the main area, and the dialogs over the
//! window, Add plugin… with the plugins OTTY recommends.

pub(crate) mod add_menu;
mod can_access;
pub(crate) mod details;
mod forms;
mod permissions;
pub(crate) mod plugin_menu;
mod progress;
mod recommended;
pub(crate) mod side_panel;

pub(crate) use forms::{FOLDER_FIELD, URL_FIELD};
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
        DialogViewModel::AddUrl {
            url,
            error,
            progress,
            recommended,
        } => forms::add_url(url, error, progress, recommended, palette),
        DialogViewModel::AddFolder {
            folder,
            error,
            progress,
        } => forms::add_folder(folder, error, progress, palette),
        DialogViewModel::Install(dialog) => {
            permissions::install(dialog, palette)
        },
        DialogViewModel::Update(dialog) => permissions::update(dialog, palette),
        DialogViewModel::CanAccess(dialog) => {
            can_access::dialog(dialog, palette)
        },
        DialogViewModel::Log { title, text } => {
            forms::log(title, text, palette)
        },
        DialogViewModel::Remove {
            title,
            own_logins,
            error,
            is_busy,
        } => forms::remove(title, own_logins, error, is_busy, palette),
    }
}
