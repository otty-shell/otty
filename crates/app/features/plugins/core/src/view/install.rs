//! The install dialog: who reviewed the plugin and who made it, the
//! warning that the plugin gets full access to the computer (ADR 0002),
//! and each part as a compact card with its name, the tag of its kind and
//! its description (issues 35, 36). A community plugin's note is a
//! warning too (owner, 2026-11-22).

use iced::widget::{Column, column, row, svg, text};
use iced::{Alignment, Element};
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::icons;
use otty_ui_kit::components::button::{Button, ButtonKind};
use otty_ui_kit::components::card::Card;
use otty_ui_kit::components::dialog::Dialog;
use otty_ui_kit::components::notice::{Notice, NoticeTone};
use otty_ui_kit::components::small_text::small_text;
use otty_ui_kit::components::tag::tag;
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{fonts, size, spacing};

use super::progress::progress;
use crate::event::PluginsIntent;
use crate::model::{InstallDialogViewModel, InstallPartViewModel};

/// Height of the line the kind tag is centred in: the tag is 16 px high.
const TAG_LINE: f32 = 20.0;

/// The install dialog: who reviewed the plugin and who made it, the
/// full-access warning, each part, then Cancel and Install; while the
/// install runs, its step before them, and they are off.
pub(super) fn install<'a>(
    dialog: InstallDialogViewModel,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let trust: Element<'a, PluginsIntent> = if dialog.is_trust_warn {
        warning(dialog.trust, palette)
    } else {
        small_text(dialog.trust, palette.text_body()).into()
    };
    let mut about = column![trust].spacing(spacing::SPACE_1);
    if let Some(authors) = dialog.authors {
        about = about.push(small_text(authors, palette.text_muted()));
    }
    if let Some(repository) = dialog.repository {
        about = about.push(small_text(repository, palette.text_muted()));
    }

    let mut body = column![
        about,
        warning(dialog.full_access, palette),
        parts(dialog.parts, palette),
    ]
    .spacing(spacing::SPACE_5);
    if let Some(error) = dialog.error {
        body = body.push(small_text(error, palette.status_error()));
    }

    let mut cancel = Button::new(i18n::t(Key::ButtonCancel), palette)
        .kind(ButtonKind::Ghost);
    let mut install = Button::new(i18n::t(Key::PluginsInstall), palette)
        .kind(ButtonKind::Primary);
    if dialog.progress.is_none() {
        cancel = cancel.on_press(PluginsIntent::Back);
        install = install.on_press(PluginsIntent::Install);
    }

    let mut shown = Dialog::new(dialog.title, palette)
        .width(size::DIALOG_WIDE)
        .on_close(PluginsIntent::Back, i18n::t(Key::ButtonClose))
        .body(body);
    if let Some(step) = dialog.progress {
        shown = shown.action(progress(step, palette));
    }
    shown.action(cancel).action(install).into()
}

/// The kind of a part, such as "Agent", as a small tag centred on the line
/// of the part's name.
pub(super) fn kind_tag<'a>(
    kind: &str,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    tag(kind.to_string(), TAG_LINE, palette)
}

/// `text` as a warning notice.
fn warning<'a>(
    text: &'a str,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    Notice::new(text, svg::Handle::from_memory(icons::NOTICE_WARN), palette)
        .tone(NoticeTone::Warn)
        .into()
}

/// Each part as its card.
fn parts<'a>(
    parts: Vec<InstallPartViewModel>,
    palette: &UiPalette,
) -> Element<'a, PluginsIntent> {
    let mut list = Column::new().spacing(spacing::SPACE_5);
    for part in parts {
        list = list.push(part_card(part, palette));
    }

    list.into()
}

/// The card of one part: its name, the tag of its kind and what it does.
fn part_card<'a>(
    part: InstallPartViewModel,
    palette: &UiPalette,
) -> Card<'a, PluginsIntent> {
    let title = row![
        text(part.name)
            .font(fonts::UI_SEMIBOLD)
            .color(palette.text_strong()),
        kind_tag(part.kind, palette),
    ]
    .spacing(spacing::SPACE_3)
    .align_y(Alignment::Center);
    let mut head = column![title].spacing(spacing::SPACE_1);
    if let Some(description) = part.description {
        head = head.push(small_text(description, palette.text_muted()));
    }

    Card::new(head, palette)
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::model::ProgressViewModel;

    fn install_dialog(
        trust: &'static str,
        is_trust_warn: bool,
        parts: Vec<InstallPartViewModel>,
    ) -> InstallDialogViewModel {
        InstallDialogViewModel {
            title: String::from("Install Example 0.1.0"),
            authors: None,
            repository: None,
            trust,
            is_trust_warn,
            full_access: i18n::t(Key::PluginsFullAccessWarning),
            parts,
            error: None,
            progress: None,
        }
    }

    fn cloud() -> InstallPartViewModel {
        InstallPartViewModel {
            name: String::from("Example Cloud"),
            kind: "Provider",
            description: Some(String::from(
                "Reads the limits of Example Cloud accounts.",
            )),
        }
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: the install dialog
    /// warns that the plugin gets full access, and shows each part as its
    /// card, with its kind and description.
    #[test]
    fn the_install_dialog_warns_of_full_access_and_shows_each_part() {
        let palette = UiPalette::otty_dark();
        let dialog =
            install_dialog("Official plugin", false, vec![cloud(), cloud()]);
        let mut ui = simulator(install(dialog, &palette));

        assert!(ui.find(i18n::t(Key::PluginsFullAccessWarning)).is_ok());
        assert!(ui.find("Provider").is_ok());
        assert!(
            ui.find("Reads the limits of Example Cloud accounts.")
                .is_ok()
        );
    }

    /// Owner, 2026-11-22: the note of a community plugin, reviewed by its
    /// author only, is a warning; it shows as the line it is.
    #[test]
    fn the_note_of_a_community_plugin_is_a_warning() {
        let palette = UiPalette::otty_dark();
        let dialog = install_dialog(
            "Community plugin: reviewed by its author only",
            true,
            Vec::new(),
        );
        let mut ui = simulator(install(dialog, &palette));

        assert!(
            ui.find("Community plugin: reviewed by its author only")
                .is_ok()
        );
    }

    #[test]
    fn install_of_the_install_dialog_installs() {
        let palette = UiPalette::otty_dark();
        let dialog = install_dialog("Community plugin", true, Vec::new());
        let mut ui = simulator(install(dialog, &palette));

        let _ = ui.click(i18n::t(Key::PluginsInstall));

        let sent: Vec<PluginsIntent> = ui.into_messages().collect();
        assert!(matches!(sent.as_slice(), [PluginsIntent::Install]));
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: while the
    /// install runs, the button row shows the line of its step, and Cancel
    /// and Install do nothing.
    #[test]
    fn a_running_install_shows_its_step_and_its_buttons_are_off() {
        let palette = UiPalette::otty_dark();
        let mut dialog = install_dialog("Community plugin", true, Vec::new());
        dialog.progress = Some(ProgressViewModel {
            line: String::from("Downloading example.wasm, 1.2 MB of 4.7 MB"),
            bytes: Some((1_200_000, 4_700_000)),
        });
        let mut ui = simulator(install(dialog, &palette));

        let line = ui.find("Downloading example.wasm, 1.2 MB of 4.7 MB");
        let _ = ui.click(i18n::t(Key::PluginsInstall));
        let _ = ui.click(i18n::t(Key::ButtonCancel));

        assert!(line.is_ok());
        assert_eq!(ui.into_messages().count(), 0);
    }
}
