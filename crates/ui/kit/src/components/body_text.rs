//! `body_text`: a line of text in the body style, such as the name of a
//! figure or a note under a spinner.

use iced::widget::text::{IntoFragment, Text};
use iced::{Color, Pixels};

use crate::{fonts, typography};

/// Returns `content` in the `body` text style (13/20) of the UI font, in
/// `color`. It is a plain `iced` text, so the caller can still set its
/// font, such as `fonts::UI_MEDIUM` for a name, its width or its wrapping.
///
/// # Example
///
/// ```
/// use iced::widget::Text;
/// use otty_ui_kit::components::body_text::body_text;
/// use otty_ui_kit::fonts;
/// use otty_ui_kit::palette::UiPalette;
///
/// let palette = UiPalette::otty_dark();
/// let note: Text<'_> = body_text("Looking for agents…", palette.text_muted());
/// let name: Text<'_> =
///     body_text("5 hours", palette.text_strong()).font(fonts::UI_MEDIUM);
/// ```
pub fn body_text<'a>(content: impl IntoFragment<'a>, color: Color) -> Text<'a> {
    let style = typography::BODY;

    iced::widget::text(content)
        .size(style.size())
        .line_height(Pixels(style.line_height()))
        .font(fonts::UI)
        .color(color)
}
