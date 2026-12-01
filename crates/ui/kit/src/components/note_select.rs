//! `NoteSelect`: pick one option from a list whose options carry a short
//! note, such as a program and the place it runs.

use iced::widget::{button, row, svg, text};
use iced::{Alignment, Border, Element, Length, Padding};

use super::field_chrome::{self, Note};
use super::floating_list::{FloatingList, open_list};
use super::{glyph, menu};
use crate::palette::UiPalette;
use crate::{fonts, radius, size, spacing, typography};

/// Edge of the logo before the label of an option.
const ICON_SIZE: f32 = 14.0;

/// Edge of the caret after the picked option.
const CARET_SIZE: f32 = 12.0;

/// One option of a [`NoteSelect`]: its label, an optional logo before it
/// and an optional note shown after it, muted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSelectOption {
    label: String,
    icon: Option<svg::Handle>,
    note: Option<String>,
}

impl NoteSelectOption {
    /// An option with `label` and no note.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            note: None,
        }
    }

    /// The same option with `note` after its label.
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// The same option with the one-color SVG `icon`, such as the logo of a
    /// provider, before its label, tinted as the label.
    ///
    /// ```
    /// use iced::widget::svg;
    /// use otty_ui_kit::components::note_select::NoteSelectOption;
    ///
    /// let logo = svg::Handle::from_memory(&b"<svg/>"[..]);
    /// let openai = NoteSelectOption::new("OpenAI")
    ///     .with_icon(logo)
    ///     .with_note("OpenAI plugin");
    /// ```
    pub fn with_icon(mut self, icon: svg::Handle) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// A dropdown whose options each show a muted note after their label, such
/// as "Postgres   Docker". The field shows the
/// picked option with its note and a caret; pressing it sends the toggle
/// message, and the caller opens or closes the list with
/// [`NoteSelect::open`]. The open list floats under the field with the
/// Menu look; pressing an option sends its index, and a press outside the
/// field and the list sends the toggle message again. A label above and a
/// hint below look as those of a [`TextField`].
///
/// [`TextField`]: super::text_field::TextField
///
/// # Example
///
/// ```
/// use iced::Element;
/// use otty_ui_kit::components::note_select::{NoteSelect, NoteSelectOption};
/// use otty_ui_kit::palette::UiPalette;
///
/// #[derive(Clone)]
/// enum Message {
///     Toggle,
///     Picked(usize),
/// }
///
/// let palette = UiPalette::otty_dark();
/// let options = vec![
///     NoteSelectOption::new("Postgres").with_note("Docker"),
///     NoteSelectOption::new("Redis").with_note("Podman"),
/// ];
/// let dropdown: Element<'_, Message> =
///     NoteSelect::new(options, Some(0), &palette)
///         .label("Service")
///         .open(true)
///         .on_toggle(Message::Toggle)
///         .on_pick(Message::Picked)
///         .into();
/// ```
pub struct NoteSelect<'a, Message> {
    options: Vec<NoteSelectOption>,
    selected: Option<usize>,
    is_open: bool,
    label: String,
    hint: Option<String>,
    palette: UiPalette,
    on_toggle: Option<Message>,
    on_pick: Option<Box<dyn Fn(usize) -> Message + 'a>>,
}

impl<'a, Message> NoteSelect<'a, Message> {
    /// Creates a closed dropdown over `options` with the option at
    /// `selected` picked.
    pub fn new(
        options: Vec<NoteSelectOption>,
        selected: Option<usize>,
        palette: &UiPalette,
    ) -> Self {
        Self {
            options,
            selected,
            is_open: false,
            label: String::new(),
            hint: None,
            palette: palette.clone(),
            on_toggle: None,
            on_pick: None,
        }
    }

    /// Shows the list under the field while `is_open`.
    pub fn open(mut self, is_open: bool) -> Self {
        self.is_open = is_open;
        self
    }

    /// Shows `label` above the field, as the label of a text field.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Shows the muted `hint` under the field, as the hint of a text field.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Sets the message sent when the field is pressed, or a press lands
    /// outside the open list. Without it the field is disabled.
    pub fn on_toggle(mut self, message: Message) -> Self {
        self.on_toggle = Some(message);
        self
    }

    /// Sets the message sent when an option of the list is pressed, built
    /// from its index.
    pub fn on_pick(mut self, on_pick: impl Fn(usize) -> Message + 'a) -> Self {
        self.on_pick = Some(Box::new(on_pick));
        self
    }
}

impl<'a, Message: Clone + 'a> From<NoteSelect<'a, Message>>
    for Element<'a, Message>
{
    fn from(value: NoteSelect<'a, Message>) -> Self {
        let palette = value.palette;
        let picked = value
            .selected
            .and_then(|index| value.options.get(index))
            .cloned();

        let field = field_view(
            picked,
            value.is_open,
            value.on_toggle.clone(),
            &palette,
        );
        let mut floating = FloatingList::new(field).on_close(value.on_toggle);
        if value.is_open {
            let rows =
                option_rows(value.options, value.on_pick.as_deref(), &palette);
            floating = open_list(floating, rows, value.selected, &palette);
        }

        field_chrome::labelled(
            &value.label,
            None,
            floating.into(),
            value.hint.map(Note::Hint),
            &palette,
        )
    }
}

/// The field: the picked option with its note, and a caret; lit while the
/// list `is_open`.
fn field_view<'a, Message: Clone + 'a>(
    picked: Option<NoteSelectOption>,
    is_open: bool,
    on_toggle: Option<Message>,
    palette: &UiPalette,
) -> Element<'a, Message> {
    let body = typography::BODY;
    let strong = palette.text_strong();
    let muted = palette.text_muted();
    let (label, icon, note) = match picked {
        Some(option) => (option.label, option.icon, option.note),
        None => (String::new(), None, None),
    };

    let mut content =
        row![].spacing(spacing::SPACE_3).align_y(Alignment::Center);
    if let Some(icon) = icon {
        content = content.push(option_icon(icon, strong));
    }
    content = content.push(
        text(label)
            .size(body.size())
            .line_height(iced::Pixels(body.line_height()))
            .font(fonts::UI)
            .color(strong),
    );
    if let Some(note) = note {
        content = content.push(
            text(note)
                .size(menu::ITEM_TEXT_SIZE)
                .font(fonts::UI)
                .color(muted)
                .width(Length::Fill),
        );
    } else {
        content = content.push(iced::widget::Space::new().width(Length::Fill));
    }
    content =
        content.push(glyph::tinted(glyph::caret(true), CARET_SIZE, muted));

    let field_palette = palette.clone();
    button(content)
        .width(Length::Fill)
        .padding(Padding::from([
            field_chrome::PADDING_Y,
            field_chrome::PADDING_X,
        ]))
        .on_press_maybe(on_toggle)
        .style(move |_, status| field_style(&field_palette, status, is_open))
        .into()
}

/// The rows of the open list: each option with its note, and what a press
/// on it sends.
fn option_rows<'a, Message: 'a>(
    options: Vec<NoteSelectOption>,
    on_pick: Option<&(dyn Fn(usize) -> Message + 'a)>,
    palette: &UiPalette,
) -> Vec<(Element<'a, Message>, Option<Message>)> {
    let muted = palette.text_muted();

    options
        .into_iter()
        .enumerate()
        .map(|(index, option)| {
            let label = text(option.label)
                .size(menu::ITEM_TEXT_SIZE)
                .font(fonts::UI)
                .width(Length::Fill);
            let mut content =
                row![].spacing(spacing::SPACE_3).align_y(Alignment::Center);
            if let Some(icon) = option.icon {
                content = content.push(option_icon(icon, palette.text_body()));
            }
            content = content.push(label);
            if let Some(note) = option.note {
                content = content.push(
                    text(note)
                        .size(menu::ITEM_TEXT_SIZE)
                        .font(fonts::UI)
                        .color(muted),
                );
            }

            (content.into(), on_pick.map(|on_pick| on_pick(index)))
        })
        .collect()
}

/// The logo `icon` of an option, a square as tall as a small icon, tinted
/// `color`.
fn option_icon<'a, Message: 'a>(
    icon: svg::Handle,
    color: iced::Color,
) -> Element<'a, Message> {
    glyph::tinted(icon, ICON_SIZE, color).into()
}

/// The look of the field, as of every boxed dropdown: `surface-raised`
/// with the edge of a field at rest, and `surface-hover` under the pointer
/// and while the list `is_open`.
fn field_style(
    palette: &UiPalette,
    status: button::Status,
    is_open: bool,
) -> button::Style {
    let is_hovered =
        matches!(status, button::Status::Hovered | button::Status::Pressed);
    let background =
        field_chrome::dropdown_background(palette, is_hovered || is_open);

    button::Style {
        background: Some(background.into()),
        text_color: palette.text_strong(),
        border: Border {
            color: field_chrome::rest_border(palette),
            width: size::LINE,
            radius: radius::RADIUS_SM.into(),
        },
        ..button::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::testing::pictures::draws;
    use crate::testing::temp_dir::TempDir;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Message {
        Toggle,
        Picked(usize),
    }

    fn options() -> Vec<NoteSelectOption> {
        vec![
            NoteSelectOption::new("Postgres").with_note("Docker"),
            NoteSelectOption::new("Redis").with_note("Podman"),
        ]
    }

    fn dropdown(is_open: bool) -> Element<'static, Message> {
        let palette = UiPalette::otty_dark();

        NoteSelect::new(options(), Some(0), &palette)
            .open(is_open)
            .on_toggle(Message::Toggle)
            .on_pick(Message::Picked)
            .into()
    }

    #[test]
    fn a_label_sits_above_the_field_and_a_hint_under_it() {
        let palette = UiPalette::otty_dark();
        let dropdown: Element<'_, Message> =
            NoteSelect::new(options(), Some(0), &palette)
                .label("Service")
                .hint("Where it runs")
                .on_toggle(Message::Toggle)
                .into();
        let mut ui = simulator(dropdown);

        let label = ui.find("Service").expect("label").bounds();
        let picked = ui.find("Postgres").expect("picked option").bounds();
        let hint = ui.find("Where it runs").expect("hint").bounds();

        assert!(label.y + label.height <= picked.y, "{label:?} {picked:?}");
        assert!(picked.y + picked.height <= hint.y, "{picked:?} {hint:?}");
    }

    #[test]
    fn a_label_looks_like_a_text_field_label() {
        let palette = UiPalette::otty_dark();
        let dropdown: Element<'_, Message> =
            NoteSelect::new(options(), Some(0), &palette)
                .label("Service")
                .into();
        let field: Element<'_, Message> =
            super::super::text_field::TextField::new("Service", "", &palette)
                .into();
        let mut dropdown = simulator(dropdown);
        let mut field = simulator(field);

        let in_dropdown = dropdown.find("Service").expect("label").bounds();
        let in_field = field.find("Service").expect("label").bounds();

        assert_eq!(in_dropdown.size(), in_field.size());
    }

    #[test]
    fn the_closed_field_shows_the_picked_option_with_its_note() {
        let mut ui = simulator(dropdown(false));

        ui.find("Postgres").expect("the picked option should show");
        ui.find("Docker").expect("its note should show");
        assert!(ui.find("Redis").is_err(), "the list is closed");
    }

    #[test]
    fn pressing_the_field_sends_the_toggle_message() {
        let mut ui = simulator(dropdown(false));

        ui.click("Postgres").expect("the field should show");

        let sent: Vec<Message> = ui.into_messages().collect();
        assert_eq!(sent, vec![Message::Toggle]);
    }

    /// As every boxed dropdown, the field lights up under the pointer and
    /// stays lit while its list is open.
    #[test]
    fn the_field_is_lit_under_the_pointer_and_while_its_list_is_open() {
        let palette = UiPalette::otty_dark();
        let rest = Some(palette.surface_raised().into());
        let lit = Some(palette.surface_hover().into());
        let background =
            |status, is_open| field_style(&palette, status, is_open).background;

        assert_eq!(background(button::Status::Active, false), rest);
        assert_eq!(background(button::Status::Hovered, false), lit);
        assert_eq!(background(button::Status::Pressed, false), lit);
        assert_eq!(background(button::Status::Active, true), lit);
    }

    #[test]
    fn the_open_list_shows_each_option_with_its_note_and_sends_its_index() {
        let mut ui = simulator(dropdown(true));

        ui.find("Podman").expect("the note of Redis should show");
        ui.click("Redis").expect("Redis should show in the list");

        let sent: Vec<Message> = ui.into_messages().collect();
        assert_eq!(sent, vec![Message::Picked(1)]);
    }

    /// A field of one option with a square logo and its note, picked, its
    /// list open or not.
    fn with_logo(is_open: bool, logo: &'static str) -> Element<'static, ()> {
        let palette = UiPalette::otty_dark();
        let icon = svg::Handle::from_memory(logo.as_bytes());
        let options = vec![
            NoteSelectOption::new("OpenAI")
                .with_note("OpenAI plugin")
                .with_icon(icon),
        ];

        let field = NoteSelect::new(options, Some(0), &palette)
            .open(is_open)
            .on_toggle(())
            .on_pick(|_| ());

        iced::widget::container(field).width(260.0).into()
    }

    /// An option may carry a logo, such as a provider's, drawn before its
    /// label in the field and in the list, and the option still picks.
    #[test]
    fn an_option_with_a_logo_draws_it_and_still_picks() {
        let square = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="currentColor"/></svg>"#;
        let empty = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"></svg>"#;
        let folder = TempDir::new("note-select-logo");
        let drawn = folder.path().join("drawn");
        let window = iced::Size::new(300.0, 200.0);
        let mut ui = simulator(with_logo(true, square));

        ui.find("OpenAI plugin").expect("the note should show");
        let _ = ui.click("OpenAI");
        let sent: Vec<()> = ui.into_messages().collect();
        assert!(draws(&|| with_logo(false, square), window, None, &drawn));

        assert!(!sent.is_empty(), "a press on the option picks it");
        assert!(
            !draws(&|| with_logo(false, empty), window, None, &drawn),
            "the logo is drawn"
        );
    }

    /// A list of `count` options, `Option 00` and on, the one at
    /// `selected` picked.
    fn long_list(count: usize, selected: usize) -> Element<'static, Message> {
        let palette = UiPalette::otty_dark();
        let options = (0..count)
            .map(|index| NoteSelectOption::new(format!("Option {index:02}")))
            .collect();

        NoteSelect::new(options, Some(selected), &palette)
            .open(true)
            .on_toggle(Message::Toggle)
            .on_pick(Message::Picked)
            .into()
    }

    /// A long list grows no taller than the lists of the other fields: it
    /// shows about eight options, then scrolls.
    #[test]
    fn a_long_list_shows_about_eight_options_then_scrolls() {
        let mut ui = simulator(long_list(20, 0));

        let eighth = ui.find("Option 07").expect("option should be listed");
        let ninth = ui.find("Option 08").expect("option should be listed");

        assert!(eighth.visible_bounds().is_some());
        assert!(ninth.visible_bounds().is_none(), "the ninth option scrolls");
    }

    #[test]
    fn the_picked_option_of_a_long_list_is_kept_in_view() {
        let mut ui = simulator(long_list(20, 15));

        let picked = ui.find("Option 15").expect("option should be listed");
        let first = ui.find("Option 00").expect("option should be listed");

        assert!(picked.visible_bounds().is_some());
        assert!(first.visible_bounds().is_none(), "the list has scrolled");
    }
}
