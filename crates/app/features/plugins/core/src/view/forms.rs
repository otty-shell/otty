//! The small dialogs of Plugins mode: the catalog of the registry in Add
//! plugin…, the folder of Add plugin from folder…, the log of a plugin and
//! the question before Remove.

use iced::Element;
use iced::widget::{Id, column};
use otty_app_i18n::{self as i18n, Key};
use otty_ui_kit::components::button::{Button, ButtonKind};
use otty_ui_kit::components::confirm_dialog::ConfirmDialog;
use otty_ui_kit::components::dialog::Dialog;
use otty_ui_kit::components::log_view::{LogView, LogViewState};
use otty_ui_kit::components::small_text::small_text;
use otty_ui_kit::components::text_field::TextField;
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{size, spacing};

use crate::event::PluginsIntent;
use crate::model::{CatalogViewModel, ProgressViewModel};

/// Widget id of the folder field.
pub(crate) const FOLDER_FIELD: Id = Id::new("plugins_folder");
/// Height of the log in the Log dialog: about eighteen lines, and the
/// dialog still fits a small window.
const LOG_HEIGHT: f32 = 340.0;

/// Add plugin…: the plugins of the catalog, each with Install, why the
/// install was refused, and Cancel; the step of the look for the plugin
/// while it runs. A plugin installs from the catalog only; Add plugin from
/// folder… is in the menu of Add plugin.
pub(super) fn add_plugin<'a>(
    catalog: CatalogViewModel,
    error: Option<&'a str>,
    progress: Option<ProgressViewModel>,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let is_running = progress.is_some();
    let mut body =
        column![super::catalog::catalog(catalog, is_running, palette)]
            .spacing(spacing::SPACE_2);
    if let Some(error) = error {
        body = body.push(small_text(error, palette.status_error()));
    }

    let mut cancel = Button::new(i18n::t(Key::ButtonCancel), palette)
        .kind(ButtonKind::Ghost);
    if !is_running {
        cancel = cancel.on_press(PluginsIntent::Back);
    }

    let mut dialog = Dialog::new(i18n::t(Key::PluginsAddPluginTitle), palette)
        .width(size::DIALOG_WIDE)
        .body(body)
        .on_close(PluginsIntent::Back, i18n::t(Key::ButtonClose));
    if let Some(progress) = progress {
        dialog = dialog.action(super::progress::progress(progress, palette));
    }
    dialog.action(cancel).into()
}

/// Add plugin from folder…: the folder, Next and Cancel, and the step of
/// the read of the folder while it runs.
pub(super) fn add_folder<'a>(
    folder: &'a str,
    error: Option<&'a str>,
    progress: Option<ProgressViewModel>,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let mut field =
        TextField::new(i18n::t(Key::PluginsFolderLabel), folder, palette)
            .id(FOLDER_FIELD)
            .placeholder(i18n::t(Key::PluginsFolderHint))
            .on_escape(PluginsIntent::Back);
    if progress.is_none() {
        field = field
            .on_input(PluginsIntent::FolderChanged)
            .on_submit(PluginsIntent::Find);
    }

    find_dialog(
        i18n::t(Key::PluginsAddFromFolderTitle),
        field.into(),
        error,
        progress,
        !folder.trim().is_empty(),
        palette,
    )
}

/// The log of a plugin, as it wrote it, in the kit's log view, whose text
/// can be selected and copied, and Back. A long log scrolls inside the
/// view.
pub(super) fn log<'a>(
    title: String,
    log: &'a LogViewState,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let lines = LogView::new(log, palette)
        .height(LOG_HEIGHT)
        .on_action(PluginsIntent::LogAction);

    Dialog::new(title, palette)
        .width(size::DIALOG_WIDE)
        .on_close(PluginsIntent::Back, i18n::t(Key::ButtonClose))
        .body(lines)
        .action(back(palette))
        .into()
}

/// The question before Remove: what goes and what stays, and how many of
/// OTTY's own logins go with the plugin, if any.
pub(super) fn remove<'a>(
    title: String,
    own_logins: Option<String>,
    error: Option<&'a str>,
    is_busy: bool,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let mut dialog =
        ConfirmDialog::new(title, i18n::t(Key::PluginsRemoveText), palette)
            .on_cancel(
                PluginsIntent::Back,
                i18n::t(Key::ButtonCancel),
                i18n::t(Key::ButtonClose),
            )
            .confirm(i18n::t(Key::PluginsRemove));
    if let Some(own_logins) = own_logins {
        dialog = dialog.line(own_logins);
    }
    if let Some(error) = error {
        dialog = dialog.error(error);
    }
    if !is_busy {
        dialog = dialog.on_confirm(PluginsIntent::Remove);
    }

    dialog.into()
}

/// Back: the dialog closes.
fn back<'a>(palette: &UiPalette) -> Element<'a, PluginsIntent> {
    Button::new(i18n::t(Key::PluginsBack), palette)
        .kind(ButtonKind::Ghost)
        .on_press(PluginsIntent::Back)
        .into()
}

/// A dialog with one field and why no plugin was found there, then
/// Cancel and Next; while the plugin is looked for, the step of the look
/// before them, and they are off.
fn find_dialog<'a>(
    title: &str,
    field: Element<'a, PluginsIntent>,
    error: Option<&'a str>,
    progress: Option<ProgressViewModel>,
    has_text: bool,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let mut body = column![field].spacing(spacing::SPACE_2);
    if let Some(error) = error {
        body = body.push(small_text(error, palette.status_error()));
    }

    let is_running = progress.is_some();
    let mut cancel = Button::new(i18n::t(Key::ButtonCancel), palette)
        .kind(ButtonKind::Ghost);
    let mut next = Button::new(i18n::t(Key::PluginsNext), palette)
        .kind(ButtonKind::Primary);
    if !is_running {
        cancel = cancel.on_press(PluginsIntent::Back);
    }
    if has_text && !is_running {
        next = next.on_press(PluginsIntent::Find);
    }

    let mut dialog = Dialog::new(title, palette)
        .width(size::DIALOG_WIDE)
        .body(body)
        .on_close(PluginsIntent::Back, i18n::t(Key::ButtonClose));
    if let Some(progress) = progress {
        dialog = dialog.action(super::progress::progress(progress, palette));
    }
    dialog.action(cancel).action(next).into()
}

#[cfg(test)]
mod tests {
    use iced::{Point, Rectangle};
    use iced_test::selector::Candidate;
    use iced_test::{Simulator, simulator};
    use otty_plugin_types::{
        CatalogEntry, CatalogFreshness, CatalogListing, Trust,
    };

    use super::*;
    use crate::model::catalog_part;
    use crate::state::PluginsState;
    use crate::testing::with_id;
    use crate::types::ListedPlugin;

    /// The catalog of the three official plugins, as the dialog shows it
    /// with `installed` installed.
    fn catalog(installed: Vec<ListedPlugin>) -> CatalogViewModel {
        let entry = |id: &str, name: &str| {
            CatalogEntry::new(
                id,
                name,
                &format!("{name} in OTTY."),
                Trust::Official,
            )
        };
        let mut state = PluginsState::new(installed);
        state.set_catalog(CatalogListing::new(
            vec![
                entry("anthropic", "Anthropic"),
                entry("openai", "OpenAI"),
                entry("opencode", "OpenCode"),
            ],
            CatalogFreshness::Fresh,
        ));

        catalog_part(&state)
    }

    /// Add plugin… with `catalog`, in a window `width` wide, with the step
    /// of a look that runs, if any.
    fn add_plugin_dialog<'a>(
        width: f32,
        catalog: CatalogViewModel,
        progress: Option<ProgressViewModel>,
        palette: &UiPalette,
    ) -> Simulator<'a, PluginsIntent> {
        Simulator::with_size(
            iced::Settings::default(),
            (width, 900.0),
            add_plugin(catalog, None, progress, palette),
        )
    }

    /// The bounds of every text that reads `content`, from the top down
    /// and from left to right.
    fn texts(
        ui: &mut Simulator<'_, PluginsIntent>,
        content: &str,
    ) -> Vec<Rectangle> {
        let mut found = Vec::new();
        let _ = ui.find(|candidate: Candidate<'_>| {
            if let Candidate::Text {
                content: text,
                bounds,
                ..
            } = candidate
                && text == content
            {
                found.push(bounds);
            }
            None::<()>
        });
        found.sort_by(|one, other| {
            (one.y, one.x)
                .partial_cmp(&(other.y, other.x))
                .expect("bounds are numbers")
        });

        found
    }

    /// A press in the middle of `bounds`.
    fn press(ui: &mut Simulator<'_, PluginsIntent>, bounds: Rectangle) {
        ui.point_at(Point::new(bounds.center_x(), bounds.center_y()));
        let _ = ui.simulate(iced_test::simulator::click());
    }

    /// Issue 10 of spec 2026-11-27-plugins-on-trust: Add plugin… shows the
    /// catalog, each plugin with its name, its description, Official and
    /// Install, and no field for a link.
    #[test]
    fn add_plugin_lists_the_catalog_with_install_and_no_link_field() {
        let palette = UiPalette::otty_dark();
        let mut ui =
            add_plugin_dialog(1024.0, catalog(Vec::new()), None, &palette);

        let heading = ui.find(i18n::t(Key::PluginsCatalog)).is_ok();
        let names = ["Anthropic", "OpenAI", "OpenCode"]
            .map(|name| ui.find(name).is_ok());
        let descriptions = ["Anthropic in OTTY.", "OpenAI in OTTY."]
            .map(|text| ui.find(text).is_ok());
        let official = texts(&mut ui, i18n::t(Key::PluginsOfficial)).len();
        let installs = texts(&mut ui, i18n::t(Key::PluginsInstall)).len();
        let next = ui.find(i18n::t(Key::PluginsNext)).is_ok();

        assert!(heading);
        assert_eq!(names, [true; 3]);
        assert_eq!(descriptions, [true; 2]);
        assert_eq!(official, 3);
        assert_eq!(installs, 3);
        assert!(!next);
    }

    /// Install of a tile installs the plugin of the catalog by its id.
    #[test]
    fn install_of_a_tile_installs_by_id() {
        let palette = UiPalette::otty_dark();
        let mut ui =
            add_plugin_dialog(1024.0, catalog(Vec::new()), None, &palette);
        let openai = ui.find("OpenAI").expect("the tile shows").bounds();
        let install = texts(&mut ui, i18n::t(Key::PluginsInstall))
            .into_iter()
            .find(|bounds| bounds.x >= openai.x - 40.0 && bounds.y > openai.y)
            .expect("the tile of OpenAI has Install");

        press(&mut ui, install);

        let sent: Vec<PluginsIntent> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [PluginsIntent::InstallFromCatalog(id)] if id == "openai"
        ));
    }

    /// A plugin of the catalog that is installed shows a muted "Installed"
    /// and no Install.
    #[test]
    fn an_installed_plugin_shows_installed_and_no_install() {
        let palette = UiPalette::otty_dark();
        let installed = with_id(
            "anthropic",
            "https://github.com/otty-shell/anthropic-plugin",
        );
        let mut ui =
            add_plugin_dialog(1024.0, catalog(vec![installed]), None, &palette);

        let openai = ui.find("OpenAI").expect("the tile shows").bounds();
        let marks = texts(&mut ui, i18n::t(Key::PluginsCatalogInstalled));
        let installs = texts(&mut ui, i18n::t(Key::PluginsInstall));

        assert_eq!(marks.len(), 1);
        assert!(marks[0].x < openai.x, "the mark is in the Anthropic tile");
        assert_eq!(installs.len(), 2);
    }

    /// Issue 28 of spec 2026-11-23-accounts-apart-from-profiles: in a wide
    /// dialog the tiles stand in one row; in a narrow one, one per row,
    /// each inside the window.
    #[test]
    fn the_tiles_wrap_to_one_per_row_in_a_narrow_dialog() {
        let palette = UiPalette::otty_dark();
        let names = ["Anthropic", "OpenAI", "OpenCode"];
        let mut wide =
            add_plugin_dialog(1024.0, catalog(Vec::new()), None, &palette);
        let mut narrow =
            add_plugin_dialog(420.0, catalog(Vec::new()), None, &palette);

        let in_wide =
            names.map(|name| wide.find(name).expect("the tile shows").bounds());
        let in_narrow = names
            .map(|name| narrow.find(name).expect("the tile shows").bounds());

        assert!(in_wide.iter().all(|bounds| bounds.y == in_wide[0].y));
        assert!(in_wide[0].x < in_wide[1].x && in_wide[1].x < in_wide[2].x);
        assert!(in_narrow.iter().all(|bounds| bounds.x == in_narrow[0].x));
        assert!(
            in_narrow[0].y < in_narrow[1].y && in_narrow[1].y < in_narrow[2].y
        );
        assert!(
            in_narrow
                .iter()
                .all(|bounds| bounds.x + bounds.width <= 420.0)
        );
    }

    /// While a look for a plugin runs, Install of a tile and Cancel do
    /// nothing, and the step shows.
    #[test]
    fn install_of_a_tile_is_off_while_a_look_runs() {
        let palette = UiPalette::otty_dark();
        let progress = ProgressViewModel {
            line: String::from("Checking the plugin…"),
            bytes: None,
        };
        let mut ui = add_plugin_dialog(
            1024.0,
            catalog(Vec::new()),
            Some(progress),
            &palette,
        );
        let install = texts(&mut ui, i18n::t(Key::PluginsInstall))[0];
        let line = ui.find("Checking the plugin…").is_ok();

        press(&mut ui, install);
        let _ = ui.click(i18n::t(Key::ButtonCancel));

        assert!(line);
        assert_eq!(ui.into_messages().count(), 0);
    }

    /// With no catalog the dialog says so, and offers no tile.
    #[test]
    fn a_missing_catalog_is_said() {
        let palette = UiPalette::otty_dark();
        let mut state = PluginsState::new(Vec::new());
        state.set_catalog(CatalogListing::missing());
        let mut ui =
            add_plugin_dialog(1024.0, catalog_part(&state), None, &palette);

        let note = ui.find(i18n::t(Key::PluginsCatalogMissing)).is_ok();
        let installs = texts(&mut ui, i18n::t(Key::PluginsInstall)).len();

        assert!(note);
        assert_eq!(installs, 0);
    }

    #[test]
    fn a_folder_that_holds_no_plugin_says_why() {
        let palette = UiPalette::otty_dark();
        let mut ui = simulator(add_folder(
            "/work/nothing",
            Some("The plugin has no file `otty-plugin.toml`"),
            None,
            &palette,
        ));

        assert!(ui.find("The plugin has no file `otty-plugin.toml`").is_ok());
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: while a
    /// folder is read, the button row shows the line of its step, and Next
    /// does nothing.
    #[test]
    fn a_running_look_shows_its_step_and_next_is_off() {
        let palette = UiPalette::otty_dark();
        let mut ui = simulator(add_folder(
            "/work/example",
            None,
            Some(ProgressViewModel {
                line: String::from("Reading the folder…"),
                bytes: None,
            }),
            &palette,
        ));

        let line = ui.find("Reading the folder…");
        let _ = ui.click(i18n::t(Key::PluginsNext));

        assert!(line.is_ok());
        assert_eq!(ui.into_messages().count(), 0);
    }

    /// A Log dialog over a window 600 high showing `state`.
    fn long_log(state: &LogViewState) -> Simulator<'_, PluginsIntent> {
        let palette = UiPalette::otty_dark();

        Simulator::with_size(
            iced::Settings::default(),
            (1024.0, 600.0),
            log(String::from("Log of Example"), state, &palette),
        )
    }

    fn two_hundred_lines() -> LogViewState {
        let mut state = LogViewState::new();
        state.push_lines((0..200).map(|line| format!("line {line}")));
        state
    }

    /// Issue 33: a long log scrolls inside its view, the dialog has one
    /// scrolling body, and Back stays in view.
    #[test]
    fn a_long_log_scrolls_once_and_back_stays_in_view() {
        let state = two_hundred_lines();
        let mut ui = long_log(&state);

        let mut scrollers = 0;
        let _ = ui.find(|candidate: Candidate<'_>| {
            if matches!(candidate, Candidate::Scrollable { .. }) {
                scrollers += 1;
            }
            None::<()>
        });
        ui.click(i18n::t(Key::PluginsBack))
            .expect("Back should be in view");

        let sent: Vec<PluginsIntent> = ui.into_messages().collect();
        assert_eq!(scrollers, 1);
        assert!(matches!(sent.as_slice(), [PluginsIntent::Back]));
    }

    /// Issue 09 of spec 2026-11-27-agents-review-followups: the log is
    /// text that can be selected: a press in it sends its action.
    #[test]
    fn a_press_in_the_log_selects_in_it() {
        let state = two_hundred_lines();
        let mut ui = long_log(&state);
        let title = ui.find("Log of Example").expect("the title").bounds();

        ui.point_at(iced::Point::new(
            title.x + 40.0,
            title.y + title.height + spacing::SPACE_5 + 20.0,
        ));
        let _ = ui.simulate(iced_test::simulator::click());

        let sent: Vec<PluginsIntent> = ui.into_messages().collect();
        assert!(
            sent.iter()
                .any(|intent| matches!(intent, PluginsIntent::LogAction(_))),
            "{sent:?}"
        );
    }
}
