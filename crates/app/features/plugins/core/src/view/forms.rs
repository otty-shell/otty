//! The small dialogs of Plugins mode: the plugins OTTY recommends and the
//! GitHub link of Add plugin…, the folder of Add plugin from folder…, the
//! log of a plugin and the question before Remove.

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
use crate::model::{ProgressViewModel, RecommendedViewModel};

/// Widget id of the GitHub link field.
pub(crate) const URL_FIELD: Id = Id::new("plugins_url");
/// Widget id of the folder field.
pub(crate) const FOLDER_FIELD: Id = Id::new("plugins_folder");
/// Height of the log in the Log dialog: about eighteen lines, and the
/// dialog still fits a small window.
const LOG_HEIGHT: f32 = 340.0;

/// Add plugin…: the plugins OTTY recommends, each with Install, then the
/// GitHub link, Next and Cancel, and the step of the look for the release
/// while it runs.
pub(super) fn add_url<'a>(
    url: &'a str,
    error: Option<&'a str>,
    progress: Option<ProgressViewModel>,
    recommended: Vec<RecommendedViewModel>,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let is_running = progress.is_some();
    let mut field = TextField::new(i18n::t(Key::PluginsUrlLabel), url, palette)
        .id(URL_FIELD)
        .placeholder(i18n::t(Key::PluginsUrlHint))
        .on_escape(PluginsIntent::Back);
    if !is_running {
        field = field
            .on_input(PluginsIntent::UrlChanged)
            .on_submit(PluginsIntent::Find);
    }
    let fields = column![
        super::recommended::recommended(recommended, is_running, palette),
        field
    ]
    .spacing(spacing::SPACE_5);

    find_dialog(
        i18n::t(Key::PluginsAddPluginTitle),
        fields.into(),
        error,
        progress,
        !url.trim().is_empty(),
        palette,
    )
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

    use super::*;
    use crate::model::{RecommendedViewModel, recommended_tiles};
    use crate::state::PluginsState;
    use crate::testing::with_id;
    use crate::types::ListedPlugin;

    /// The tiles of the plugins OTTY recommends, with `installed`
    /// installed.
    fn tiles(installed: Vec<ListedPlugin>) -> Vec<RecommendedViewModel> {
        recommended_tiles(&PluginsState::new(installed))
    }

    /// Add plugin… with nothing typed and `recommended`, in a window
    /// `width` wide, with the step of a look that runs, if any.
    fn add_plugin_dialog<'a>(
        width: f32,
        recommended: Vec<RecommendedViewModel>,
        progress: Option<ProgressViewModel>,
        palette: &UiPalette,
    ) -> Simulator<'a, PluginsIntent> {
        Simulator::with_size(
            iced::Settings::default(),
            (width, 900.0),
            add_url("", None, progress, recommended, palette),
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

    /// Issue 28 of spec 2026-11-23-accounts-apart-from-profiles: Add
    /// plugin… shows the plugins OTTY recommends under "Recommended", each
    /// with its name, its description and Install.
    #[test]
    fn add_plugin_lists_the_recommended_plugins_with_install() {
        let palette = UiPalette::otty_dark();
        let mut ui =
            add_plugin_dialog(1024.0, tiles(Vec::new()), None, &palette);

        let heading = ui.find(i18n::t(Key::PluginsRecommended)).is_ok();
        let names = ["Anthropic", "OpenAI", "OpenCode"]
            .map(|name| ui.find(name).is_ok());
        let descriptions = [
            Key::PluginsRecommendedAnthropic,
            Key::PluginsRecommendedOpenai,
            Key::PluginsRecommendedOpencode,
        ]
        .map(|key| ui.find(i18n::t(key)).is_ok());
        let installs = texts(&mut ui, i18n::t(Key::PluginsInstall)).len();

        assert!(heading);
        assert_eq!(names, [true; 3]);
        assert_eq!(descriptions, [true; 3]);
        assert_eq!(installs, 3);
    }

    /// Issue 28: Install of a tile installs the plugin from its
    /// repository.
    #[test]
    fn install_of_a_tile_installs_from_its_repository() {
        let palette = UiPalette::otty_dark();
        let mut ui =
            add_plugin_dialog(1024.0, tiles(Vec::new()), None, &palette);
        let openai = ui.find("OpenAI").expect("the tile shows").bounds();
        let install = texts(&mut ui, i18n::t(Key::PluginsInstall))
            .into_iter()
            .find(|bounds| bounds.x >= openai.x - 40.0 && bounds.y > openai.y)
            .expect("the tile of OpenAI has Install");

        press(&mut ui, install);

        let sent: Vec<PluginsIntent> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [PluginsIntent::InstallRecommended(repository)]
                if repository == "https://github.com/otty-shell/openai-plugin"
        ));
    }

    /// Issue 28: a recommended plugin that is installed shows a muted
    /// "Installed" and no Install.
    #[test]
    fn an_installed_plugin_shows_installed_and_no_install() {
        let palette = UiPalette::otty_dark();
        let installed = with_id(
            "anthropic",
            "https://github.com/otty-shell/anthropic-plugin",
        );
        let mut ui =
            add_plugin_dialog(1024.0, tiles(vec![installed]), None, &palette);

        let openai = ui.find("OpenAI").expect("the tile shows").bounds();
        let marks = texts(&mut ui, i18n::t(Key::PluginsRecommendedInstalled));
        let installs = texts(&mut ui, i18n::t(Key::PluginsInstall));

        assert_eq!(marks.len(), 1);
        assert!(marks[0].x < openai.x, "the mark is in the Anthropic tile");
        assert_eq!(installs.len(), 2);
    }

    /// Issue 28: in a wide dialog the tiles stand in one row; in a narrow
    /// one, one per row, each inside the window.
    #[test]
    fn the_tiles_wrap_to_one_per_row_in_a_narrow_dialog() {
        let palette = UiPalette::otty_dark();
        let names = ["Anthropic", "OpenAI", "OpenCode"];
        let mut wide =
            add_plugin_dialog(1024.0, tiles(Vec::new()), None, &palette);
        let mut narrow =
            add_plugin_dialog(420.0, tiles(Vec::new()), None, &palette);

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

    /// Issue 28: while a look for a release runs, Install of a tile does
    /// nothing.
    #[test]
    fn install_of_a_tile_is_off_while_a_look_runs() {
        let palette = UiPalette::otty_dark();
        let progress = ProgressViewModel {
            line: String::from("Checking releases…"),
            bytes: None,
        };
        let mut ui = add_plugin_dialog(
            1024.0,
            tiles(Vec::new()),
            Some(progress),
            &palette,
        );
        let install = texts(&mut ui, i18n::t(Key::PluginsInstall))[0];

        press(&mut ui, install);

        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn next_under_a_typed_link_looks_for_the_plugin() {
        let palette = UiPalette::otty_dark();
        let mut ui = simulator(add_url(
            "https://github.com/someone/plugin",
            None,
            None,
            Vec::new(),
            &palette,
        ));

        let _ = ui.click(i18n::t(Key::PluginsNext));

        let sent: Vec<PluginsIntent> = ui.into_messages().collect();
        assert!(matches!(sent.as_slice(), [PluginsIntent::Find]));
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

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: while the
    /// release is looked for, the button row shows the line of its step,
    /// and Next does nothing.
    #[test]
    fn a_running_look_shows_its_step_and_next_is_off() {
        let palette = UiPalette::otty_dark();
        let mut ui = simulator(add_url(
            "https://github.com/someone/plugin",
            None,
            Some(ProgressViewModel {
                line: String::from("Checking releases…"),
                bytes: None,
            }),
            Vec::new(),
            &palette,
        ));

        let line = ui.find("Checking releases…");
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
