//! `read_only_field`: a value the user can not change, under a label in the
//! look of the other fields of a form.

use iced::Element;

use super::field_chrome;
use super::small_text::small_text;
use crate::palette::UiPalette;

/// Returns `value` as plain text under `label`, the label in the look of a
/// [`TextField`] label, so a fixed value, such as the provider of a key,
/// lines up with the fields around it.
///
/// [`TextField`]: super::text_field::TextField
///
/// # Example
///
/// ```
/// use iced::Element;
/// use otty_ui_kit::components::read_only_field::read_only_field;
/// use otty_ui_kit::palette::UiPalette;
///
/// let palette = UiPalette::otty_dark();
/// let provider: Element<'_, ()> =
///     read_only_field("Provider", "OpenAI", &palette);
/// ```
pub fn read_only_field<'a, Message: 'a>(
    label: &str,
    value: impl Into<String>,
    palette: &UiPalette,
) -> Element<'a, Message> {
    let value = small_text(value.into(), palette.text_body());

    field_chrome::labelled(label, None, value.into(), None, palette)
}

#[cfg(test)]
mod tests {
    use iced_test::simulator;

    use super::*;
    use crate::components::text_field::TextField;

    #[test]
    fn the_value_sits_under_its_label() {
        let palette = UiPalette::otty_dark();
        let field: Element<'_, ()> =
            read_only_field("Provider", "OpenAI", &palette);
        let mut ui = simulator(field);

        let label = ui.find("Provider").expect("label").bounds();
        let value = ui.find("OpenAI").expect("value").bounds();

        assert!(label.y + label.height <= value.y, "{label:?} {value:?}");
    }

    #[test]
    fn the_label_looks_like_a_text_field_label() {
        let palette = UiPalette::otty_dark();
        let field: Element<'_, ()> =
            read_only_field("Provider", "OpenAI", &palette);
        let text_field: Element<'_, ()> =
            TextField::new("Provider", "", &palette).into();
        let mut field = simulator(field);
        let mut text_field = simulator(text_field);

        let in_field = field.find("Provider").expect("label").bounds();
        let in_text_field =
            text_field.find("Provider").expect("label").bounds();

        assert_eq!(in_field.size(), in_text_field.size());
    }
}
