//! The Settings popup: Appearance, General, Terminal and Export and import
//! sections in a wide dialog over every mode, with Reset and Save under
//! them.

use iced::Element;
use iced::widget::{Id, column, row};
use otty_app_i18n::{self as i18n, Key};
use otty_app_theme::theme::{BuiltinTheme, ThemeProps};
use otty_ui_kit::components::button::{Button, ButtonKind};
use otty_ui_kit::components::dialog::Dialog;
use otty_ui_kit::components::form_section::FormSection;
use otty_ui_kit::components::note_select::{NoteSelect, NoteSelectOption};
use otty_ui_kit::components::segmented::Segmented;
use otty_ui_kit::components::setting_row::SettingRow;
use otty_ui_kit::components::switch::Switch;
use otty_ui_kit::components::text_field::TextField;
use otty_ui_kit::palette::UiPalette;
use otty_ui_kit::{size, spacing};

use crate::event::SettingsIntent;
use crate::model::SettingsViewModel;
use crate::types::LanguageSetting;

/// Widget id of the Shell field.
const SHELL_FIELD: Id = Id::new("settings_shell");
/// Widget id of the Default editor field.
const EDITOR_FIELD: Id = Id::new("settings_editor");

/// Props for the Settings popup.
pub(crate) struct SettingsDialogProps<'a> {
    pub(crate) vm: SettingsViewModel<'a>,
    pub(crate) theme: ThemeProps<'a>,
}

/// Render the Settings popup: the title with the close cross, the
/// Appearance, General and Terminal sections, then Reset and Save. A press on
/// the dimmed area around it closes it like the cross. In a low window the
/// sections scroll under the title while Reset and Save stay; in a narrow
/// one the popup shrinks to the window.
pub(crate) fn view(
    props: SettingsDialogProps<'_>,
) -> Element<'_, SettingsIntent> {
    let palette = props.theme.theme.ui();

    let sections = column![
        appearance_section(&props, palette),
        general_section(&props, palette),
        terminal_section(&props, palette),
        transfer_section(&props, palette),
    ]
    .spacing(spacing::SPACE_6);
    let (reset, save) = reset_and_save(&props, palette);

    Dialog::new(i18n::t(Key::SettingsTitle), palette)
        .width(size::DIALOG_WIDE)
        .on_close(SettingsIntent::Close, i18n::t(Key::ButtonClose))
        .body(sections)
        .action(reset)
        .action(save)
        .into()
}

/// Reset and Save, which work only while there is something to save.
fn reset_and_save<'a>(
    props: &SettingsDialogProps<'a>,
    palette: &UiPalette,
) -> (Element<'a, SettingsIntent>, Element<'a, SettingsIntent>) {
    let is_enabled =
        props.vm.is_dirty && !props.vm.is_saving && !props.vm.is_transferring;

    let mut reset =
        Button::new(i18n::t(Key::ButtonReset), palette).kind(ButtonKind::Ghost);
    let mut save = Button::new(i18n::t(Key::ButtonSave), palette)
        .kind(ButtonKind::Primary);
    if is_enabled {
        reset = reset.on_press(SettingsIntent::Reset);
        save = save.on_press(SettingsIntent::Save);
    }

    (reset.into(), save.into())
}

fn appearance_section<'a>(
    props: &SettingsDialogProps<'a>,
    palette: &UiPalette,
) -> Element<'a, SettingsIntent> {
    let theme_selector = Segmented::new(
        &BuiltinTheme::ALL,
        &props.vm.draft.theme(),
        SettingsIntent::ThemeSelected,
        palette,
    );

    FormSection::new(i18n::t(Key::SectionAppearance), palette)
        .field(
            SettingRow::new(i18n::t(Key::FieldTheme), palette)
                .description(i18n::t(Key::DescTheme))
                .control(theme_selector),
        )
        .into()
}

fn general_section<'a>(
    props: &SettingsDialogProps<'a>,
    palette: &UiPalette,
) -> Element<'a, SettingsIntent> {
    let languages = LanguageSetting::all();
    let options = languages
        .iter()
        .map(|language| NoteSelectOption::new(language.to_string()))
        .collect();
    let picked = languages
        .iter()
        .position(|language| *language == props.vm.draft.language());
    let language_selector = NoteSelect::new(options, picked, palette)
        .open(props.vm.is_language_list_open)
        .on_toggle(SettingsIntent::LanguageListToggled)
        .on_pick(|index| {
            let language = languages.get(index).copied();
            SettingsIntent::LanguageChanged(language.unwrap_or_default())
        });

    FormSection::new(i18n::t(Key::SectionGeneral), palette)
        .field(
            SettingRow::new(i18n::t(Key::FieldLanguage), palette)
                .description(i18n::t(Key::DescLanguage))
                .control(language_selector),
        )
        .into()
}

/// The Shell and Editor fields and the pane switch. A focused field keeps
/// Esc for itself, so each field closes the popup on Esc too.
fn terminal_section<'a>(
    props: &SettingsDialogProps<'a>,
    palette: &UiPalette,
) -> Element<'a, SettingsIntent> {
    let is_editable = !props.vm.is_saving && !props.vm.is_transferring;

    // The label stays empty: the row around the field already names it.
    let mut shell =
        TextField::new("", props.vm.draft.terminal_shell(), palette)
            .id(SHELL_FIELD)
            .on_escape(SettingsIntent::Close);
    let mut editor =
        TextField::new("", props.vm.draft.terminal_editor(), palette)
            .id(EDITOR_FIELD)
            .on_escape(SettingsIntent::Close);
    let mut equalize_panes =
        Switch::new(props.vm.draft.equalize_panes(), palette);
    if is_editable {
        shell = shell.on_input(SettingsIntent::ShellChanged);
        editor = editor.on_input(SettingsIntent::EditorChanged);
        equalize_panes =
            equalize_panes.on_toggle(SettingsIntent::EqualizePanesToggled);
    }

    FormSection::new(i18n::t(Key::SectionTerminal), palette)
        .field(
            SettingRow::new(i18n::t(Key::FieldShell), palette)
                .description(i18n::t(Key::DescShell))
                .control(shell),
        )
        .field(
            SettingRow::new(i18n::t(Key::FieldDefaultEditor), palette)
                .description(i18n::t(Key::DescDefaultEditor))
                .control(editor),
        )
        .field(
            SettingRow::new(i18n::t(Key::OptionEqualizePanes), palette)
                .description(i18n::t(Key::DescEqualizePanes))
                .control(equalize_panes),
        )
        .into()
}

/// Export... and Import... of the settings, the quick launches and the
/// pinned modes (issue 09 of spec 2026-11-27-plugins-on-trust). They wait
/// while a save, an export or an import runs.
fn transfer_section<'a>(
    props: &SettingsDialogProps<'a>,
    palette: &UiPalette,
) -> Element<'a, SettingsIntent> {
    let is_enabled = !props.vm.is_saving && !props.vm.is_transferring;

    let mut export = Button::new(i18n::t(Key::ButtonExport), palette)
        .kind(ButtonKind::Ghost);
    let mut import = Button::new(i18n::t(Key::ButtonImport), palette)
        .kind(ButtonKind::Ghost);
    if is_enabled {
        export = export.on_press(SettingsIntent::Export);
        import = import.on_press(SettingsIntent::Import);
    }
    let buttons = row![export, import].spacing(spacing::SPACE_2);

    FormSection::new(i18n::t(Key::SectionTransfer), palette)
        .field(
            SettingRow::new(i18n::t(Key::FieldSettingsFile), palette)
                .description(i18n::t(Key::DescSettingsFile))
                .control(buttons),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use iced::Theme;
    use iced::keyboard::key::Named;
    use iced::widget::row;
    use iced_test::selector::Candidate;
    use iced_test::{Simulator, simulator};
    use otty_app_testing::temp_dir::TempDir;
    use otty_app_theme::theme::AppTheme;
    use otty_ui_kit::size;

    use super::*;
    use crate::types::SettingsData;

    /// The right edge of the popup's content in a window `width` wide that
    /// has room for the whole popup.
    fn content_right(width: f32) -> f32 {
        (width + size::DIALOG_WIDE) / 2.0 - spacing::SPACE_5
    }

    fn props<'a>(
        draft: &'a SettingsData,
        app_theme: &'a AppTheme,
        is_dirty: bool,
        is_saving: bool,
    ) -> SettingsDialogProps<'a> {
        SettingsDialogProps {
            vm: SettingsViewModel {
                draft,
                is_dirty,
                is_saving,
                is_language_list_open: false,
                is_import_asked: false,
                is_transferring: false,
            },
            theme: ThemeProps::new(app_theme),
        }
    }

    /// Draws the popup in a window of the given size.
    fn popup_in<'a>(
        props: SettingsDialogProps<'a>,
        width: f32,
        height: f32,
    ) -> Simulator<'a, SettingsIntent> {
        Simulator::with_size(
            iced::Settings::default(),
            (width, height),
            view(props),
        )
    }

    fn click_in_popup(
        draft: &SettingsData,
        is_dirty: bool,
        label: &str,
    ) -> Vec<SettingsIntent> {
        let app_theme = AppTheme::default();
        let mut ui = simulator(view(props(draft, &app_theme, is_dirty, false)));

        ui.click(label).expect("label should be visible");

        ui.into_messages().collect()
    }

    /// Scrolls the fields of the popup as far as `y` goes, with the pointer
    /// on the first section.
    fn wheel(ui: &mut Simulator<'_, SettingsIntent>, y: f32) {
        let section = ui
            .find(i18n::t(Key::SectionAppearance))
            .expect("the first section should exist")
            .visible_bounds()
            .expect("the first section should be in view");

        ui.point_at(section.center());
        let _ = ui.simulate([iced::Event::Mouse(
            iced::mouse::Event::WheelScrolled {
                delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y },
            },
        )]);
    }

    /// How many scrollers the popup has.
    fn scroller_count(ui: &mut Simulator<'_, SettingsIntent>) -> usize {
        let mut count = 0;

        let _ = ui.find(|candidate: Candidate<'_>| {
            if matches!(candidate, Candidate::Scrollable { .. }) {
                count += 1;
            }
            None::<()>
        });

        count
    }

    /// Opens the language list at `x`, level with the middle of its row,
    /// and picks the entry two rows under it. The list shows its text
    /// itself, so the test finds it by place: the control sits at the right
    /// edge of the row. The popup must not be scrolled down.
    #[test]
    fn given_a_small_window_then_the_popup_has_one_scroller() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let mut ui =
            popup_in(props(&draft, &app_theme, true, false), 300.0, 300.0);

        assert_eq!(scroller_count(&mut ui), 1);
    }

    #[test]
    fn the_popup_is_titled_settings_and_shows_every_section() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let mut ui = simulator(view(props(&draft, &app_theme, false, false)));

        for text in [
            i18n::t(Key::SettingsTitle),
            "Appearance",
            "General",
            "Terminal",
            "The window and the terminal switch together",
            "Menus, forms and messages",
            "Program started in every new terminal",
            "Opens files from the Files panel",
            "Give every pane the same size after a split",
        ] {
            assert!(ui.find(text).is_ok(), "{text} should be visible");
        }
    }

    /// Issue 33: plugins are managed in Plugins mode, so Settings has no
    /// section for them.
    #[test]
    fn the_popup_has_no_plugins_section() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let mut ui = simulator(view(props(&draft, &app_theme, false, false)));

        for text in ["Plugins", "Installed plugins", "Manage plugins…"] {
            assert!(ui.find(text).is_err(), "{text} should not show");
        }
    }

    #[test]
    fn given_a_normal_window_then_reset_and_save_end_the_popup_at_its_right() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let width = 1024.0;
        // A window high enough to show the whole popup.
        let mut ui =
            popup_in(props(&draft, &app_theme, true, false), width, 1000.0);

        let save = ui.find("Save").expect("Save should exist").bounds();
        let reset = ui.find("Reset").expect("Reset should exist").bounds();
        let title = ui
            .find(i18n::t(Key::SettingsTitle))
            .expect("the title should exist")
            .bounds();
        let last = ui
            .find(i18n::t(Key::DescSettingsFile))
            .expect("the last field should exist")
            .bounds();

        assert!(save.y > last.y + last.height, "Save comes after the fields");
        assert_eq!(reset.y, save.y);
        assert!(reset.x + reset.width < save.x, "Reset comes before Save");
        assert!(save.x + save.width <= content_right(width));
        assert!(save.x + save.width > content_right(width) - 20.0);
        assert!(title.y < last.y);
    }

    /// The cross in the title closes the popup.
    #[test]
    fn the_cross_closes_the_popup() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let width = 1024.0;
        let mut ui =
            popup_in(props(&draft, &app_theme, true, false), width, 768.0);
        let title = ui
            .find(i18n::t(Key::SettingsTitle))
            .expect("the title should exist")
            .bounds();

        ui.point_at(iced::Point::new(
            content_right(width) - size::CONTROL_MD / 2.0,
            title.center_y(),
        ));
        let _ = ui.simulate(iced_test::simulator::click());

        let messages: Vec<SettingsIntent> = ui.into_messages().collect();
        assert!(matches!(messages.as_slice(), [SettingsIntent::Close]));
    }

    /// Owner, 2026-11-09: a press on the dimmed area around the popup closes
    /// it like the cross, with any mouse button, as for every dialog.
    #[test]
    fn a_press_on_the_dimmed_area_closes_the_popup() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();

        for button in [
            iced::mouse::Button::Left,
            iced::mouse::Button::Right,
            iced::mouse::Button::Middle,
        ] {
            let mut ui =
                popup_in(props(&draft, &app_theme, true, false), 1024.0, 768.0);

            ui.point_at(iced::Point::new(20.0, 384.0));
            let _ = ui.simulate([
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(button)),
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(button)),
            ]);

            let messages: Vec<SettingsIntent> = ui.into_messages().collect();
            assert!(
                matches!(messages.as_slice(), [SettingsIntent::Close]),
                "{button:?}: {messages:?}"
            );
        }
    }

    /// The popup itself is no dimmed area: a press on its text keeps it
    /// open.
    #[test]
    fn a_press_inside_the_popup_does_not_close_it() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let mut ui =
            popup_in(props(&draft, &app_theme, true, false), 1024.0, 768.0);

        ui.click(i18n::t(Key::SectionTerminal))
            .expect("the section should show");
        ui.click(i18n::t(Key::DescLanguage))
            .expect("the note should show");

        let messages: Vec<SettingsIntent> = ui.into_messages().collect();
        assert!(messages.is_empty(), "{messages:?}");
    }

    /// A focused field keeps Esc for itself, so without its own Esc the
    /// field would only lose its focus and the popup would stay.
    #[test]
    fn esc_in_the_shell_or_the_editor_field_closes_the_popup() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();

        for field in [SHELL_FIELD, EDITOR_FIELD] {
            let mut ui =
                simulator(view(props(&draft, &app_theme, false, false)));

            ui.click(field.clone()).expect("the field should show");
            ui.tap_key(Named::Escape);

            let messages: Vec<SettingsIntent> = ui.into_messages().collect();
            assert!(
                matches!(messages.as_slice(), [SettingsIntent::Close]),
                "{field:?}: {messages:?}"
            );
        }
    }

    /// Reset has the look of Cancel in the other forms, with Save beside it,
    /// enabled and disabled.
    #[test]
    fn given_any_state_and_theme_then_reset_looks_like_cancel() {
        let folder = TempDir::new("settings-reset");
        let draft = SettingsData::default();
        let window = (300.0, 60.0);

        for builtin in [BuiltinTheme::OttyDark, BuiltinTheme::OttyLight] {
            for is_dirty in [true, false] {
                let reference =
                    folder.path().join(format!("{builtin:?}-{is_dirty}"));
                let app_theme = AppTheme::new(builtin);
                let palette = app_theme.ui();
                let props = props(&draft, &app_theme, is_dirty, false);
                let mut cancel_look =
                    Button::new(i18n::t(Key::ButtonReset), palette)
                        .kind(ButtonKind::Ghost);
                let mut save = Button::new(i18n::t(Key::ButtonSave), palette)
                    .kind(ButtonKind::Primary);
                if is_dirty {
                    cancel_look = cancel_look.on_press(SettingsIntent::Reset);
                    save = save.on_press(SettingsIntent::Save);
                }
                let expected: Element<'_, SettingsIntent> =
                    row![cancel_look, save].spacing(spacing::SPACE_3).into();
                let (reset, save) = reset_and_save(&props, palette);
                let drawn: Element<'_, SettingsIntent> =
                    row![reset, save].spacing(spacing::SPACE_3).into();

                let expected_saved = Simulator::with_size(
                    iced::Settings::default(),
                    window,
                    expected,
                )
                .snapshot(&Theme::Dark)
                .expect("the buttons should draw")
                .matches_hash(&reference)
                .expect("reference should be readable");
                let buttons_match = Simulator::with_size(
                    iced::Settings::default(),
                    window,
                    drawn,
                )
                .snapshot(&Theme::Dark)
                .expect("the buttons should draw")
                .matches_hash(&reference)
                .expect("reference should be readable");

                assert!(expected_saved);
                assert!(buttons_match, "{builtin:?}, dirty {is_dirty}");
            }
        }
    }

    /// Issue 33: in a low window only the fields scroll; the title, Reset
    /// and Save stay in view.
    #[test]
    fn given_a_low_window_then_save_stays_in_view_and_the_fields_scroll() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let mut ui =
            popup_in(props(&draft, &app_theme, true, false), 1024.0, 360.0);

        let hidden = ui
            .find(i18n::t(Key::DescSettingsFile))
            .expect("the last field should exist")
            .visible_bounds();
        ui.click("Save").expect("Save should be in view");
        wheel(&mut ui, -10_000.0);
        let shown = ui
            .find(i18n::t(Key::DescSettingsFile))
            .expect("the last field should exist")
            .visible_bounds();
        let title = ui
            .find(i18n::t(Key::SettingsTitle))
            .expect("the title should exist")
            .visible_bounds();
        let messages: Vec<SettingsIntent> = ui.into_messages().collect();

        assert_eq!(hidden, None, "the last field should start out of view");
        assert!(shown.is_some(), "the last field should scroll into view");
        assert!(title.is_some(), "the title should stay in view");
        assert!(matches!(messages.as_slice(), [SettingsIntent::Save]));
    }

    #[test]
    fn given_a_clean_draft_in_a_low_window_then_save_and_reset_stay_off() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let mut ui =
            popup_in(props(&draft, &app_theme, false, false), 1024.0, 360.0);

        ui.click("Save").expect("Save should be in reach");
        ui.click("Reset").expect("Reset should be in reach");
        let messages: Vec<SettingsIntent> = ui.into_messages().collect();

        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn given_a_saving_form_then_save_and_reset_send_nothing() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let mut ui =
            popup_in(props(&draft, &app_theme, true, true), 1024.0, 768.0);

        ui.click("Save").expect("Save should be in reach");
        ui.click("Reset").expect("Reset should be in reach");
        let messages: Vec<SettingsIntent> = ui.into_messages().collect();

        assert!(messages.is_empty(), "{messages:?}");
    }

    /// The language drop-down: a press on it opens its list, and a press on
    /// a language in the open list picks it.
    #[test]
    fn given_a_normal_window_then_the_language_list_opens_and_picks() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let open = |is_open: bool| SettingsDialogProps {
            vm: SettingsViewModel {
                is_language_list_open: is_open,
                ..props(&draft, &app_theme, true, false).vm
            },
            theme: ThemeProps::new(&app_theme),
        };
        let mut closed = popup_in(open(false), 1024.0, 768.0);
        let mut listed = popup_in(open(true), 1024.0, 768.0);

        closed
            .click(i18n::t(Key::LanguageSystem))
            .expect("the drop-down should show");
        listed.click("Deutsch").expect("the list should show");
        let toggled: Vec<SettingsIntent> = closed.into_messages().collect();
        let picked: Vec<SettingsIntent> = listed.into_messages().collect();

        assert!(
            matches!(toggled.as_slice(), [SettingsIntent::LanguageListToggled]),
            "{toggled:?}"
        );
        assert!(
            matches!(
                picked.as_slice(),
                [SettingsIntent::LanguageChanged(LanguageSetting::Fixed(
                    otty_app_i18n::Locale::De
                ))]
            ),
            "{picked:?}"
        );
    }

    /// In a window narrower than the popup, the popup shrinks to it and
    /// Save stays in reach without scrolling sideways.
    #[test]
    fn given_a_narrow_window_then_the_popup_shrinks_to_it_and_save_is_in_reach()
    {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let width = 480.0;
        let mut ui =
            popup_in(props(&draft, &app_theme, true, false), width, 600.0);

        let save = ui
            .find("Save")
            .expect("Save should exist")
            .visible_bounds()
            .expect("Save should be in view");
        ui.click("Save").expect("Save should be in reach");
        let messages: Vec<SettingsIntent> = ui.into_messages().collect();

        assert!(save.x + save.width <= width, "{save:?}");
        assert!(matches!(messages.as_slice(), [SettingsIntent::Save]));
    }

    #[test]
    fn given_dirty_draft_when_save_clicked_then_save_intent_is_sent() {
        let draft = SettingsData::default();

        let messages = click_in_popup(&draft, true, "Save");

        assert!(matches!(messages.as_slice(), [SettingsIntent::Save]));
    }

    #[test]
    fn given_clean_draft_when_save_clicked_then_nothing_is_sent() {
        let draft = SettingsData::default();

        let messages = click_in_popup(&draft, false, "Save");

        assert!(messages.is_empty());
    }

    #[test]
    fn given_dirty_draft_when_reset_clicked_then_reset_intent_is_sent() {
        let draft = SettingsData::default();

        let messages = click_in_popup(&draft, true, "Reset");

        assert!(matches!(messages.as_slice(), [SettingsIntent::Reset]));
    }

    #[test]
    fn given_light_theme_clicked_then_theme_selected_intent_is_sent() {
        let draft = SettingsData::default();

        let messages = click_in_popup(&draft, false, "OTTY Light");

        assert!(matches!(
            messages.as_slice(),
            [SettingsIntent::ThemeSelected(BuiltinTheme::OttyLight)]
        ));
    }

    /// Issue 09 of spec 2026-11-27-plugins-on-trust: Export… and Import…
    /// are in the dialog, and wait while an export or an import runs.
    #[test]
    fn export_and_import_send_their_intents_unless_one_runs() {
        let draft = SettingsData::default();
        let app_theme = AppTheme::default();
        let click = |is_transferring: bool, label: &str| {
            let mut props = props(&draft, &app_theme, false, false);
            props.vm.is_transferring = is_transferring;
            // A window high enough to show the whole popup.
            let mut ui = popup_in(props, 1024.0, 1200.0);
            ui.click(label).expect("the button should be in view");

            ui.into_messages().collect::<Vec<_>>()
        };

        let exported = click(false, i18n::t(Key::ButtonExport));
        let imported = click(false, i18n::t(Key::ButtonImport));
        let while_running = click(true, i18n::t(Key::ButtonImport));

        assert!(matches!(exported.as_slice(), [SettingsIntent::Export]));
        assert!(matches!(imported.as_slice(), [SettingsIntent::Import]));
        assert!(while_running.is_empty());
    }
}
