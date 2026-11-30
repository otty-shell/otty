//! The icon of a plugin, or of an agent or a provider a plugin serves: the
//! SVG the plugin gives, tinted by the app, else the first letter of the
//! name on a rounded square, and the broken plugin icon in the warn colour
//! while the plugin is broken. Plugins mode and Agents mode draw these
//! icons the same way.

use iced::widget::svg;
use iced::{Color, Element};
use otty_ui_kit::components::glyph;
use otty_ui_kit::components::letter_icon::letter_icon;
use otty_ui_kit::components::tree_row::TreeRow;
use otty_ui_kit::palette::UiPalette;

use crate::icons;

/// Which icon a plugin-served item shows.
#[derive(Clone, PartialEq, Eq)]
pub enum PluginIcon {
    /// The SVG the plugin gives, tinted by the app.
    Svg(svg::Handle),
    /// The first letter of this name on a rounded square: the plugin gives
    /// no SVG.
    Letter(String),
    /// The broken plugin icon in the warn colour: the plugin is broken.
    Broken,
}

impl PluginIcon {
    /// The icon of an item named `name` with the SVG `icon`: the broken
    /// plugin icon while `is_broken`, else the SVG, else the letter.
    ///
    /// # Example
    ///
    /// ```
    /// use otty_app_theme::plugin_icon::PluginIcon;
    ///
    /// let icon = PluginIcon::new(None, "Tealcloud", false);
    ///
    /// assert!(icon == PluginIcon::Letter(String::from("Tealcloud")));
    /// ```
    pub fn new(icon: Option<svg::Handle>, name: &str, is_broken: bool) -> Self {
        match icon {
            _ if is_broken => Self::Broken,
            Some(icon) => Self::Svg(icon),
            None => Self::Letter(name.to_string()),
        }
    }

    /// Draws the icon as a square `edge` wide in `color`; the broken plugin
    /// icon in the warn colour instead.
    pub fn view<'a, Message: 'a>(
        self,
        edge: f32,
        color: Color,
        palette: &UiPalette,
    ) -> Element<'a, Message> {
        match self {
            Self::Svg(icon) => glyph::tinted(icon, edge, color).into(),
            Self::Letter(name) => letter_icon(&name, edge, color, palette),
            Self::Broken => glyph::tinted(
                svg::Handle::from_memory(icons::PLUGIN_BROKEN),
                edge,
                palette.status_warn(),
            )
            .into(),
        }
    }

    /// `row` with the icon before its label; the broken plugin icon in the
    /// warn colour.
    pub fn in_row<Message>(
        self,
        row: TreeRow<Message>,
        palette: &UiPalette,
    ) -> TreeRow<Message> {
        match self {
            Self::Svg(icon) => row.icon(icon, None),
            Self::Letter(name) => row.letter_icon(name),
            Self::Broken => row.icon(
                svg::Handle::from_memory(icons::PLUGIN_BROKEN),
                Some(palette.status_warn()),
            ),
        }
    }
}

/// The id of an SVG, not its bytes, so a failed test stays readable.
impl std::fmt::Debug for PluginIcon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Svg(icon) => write!(f, "Svg({})", icon.id()),
            Self::Letter(name) => write!(f, "Letter({name:?})"),
            Self::Broken => write!(f, "Broken"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logo() -> svg::Handle {
        svg::Handle::from_memory(b"<svg/>".as_slice())
    }

    #[test]
    fn a_plugin_with_an_svg_shows_it() {
        let icon = PluginIcon::new(Some(logo()), "OpenAI", false);

        assert_eq!(icon, PluginIcon::Svg(logo()));
    }

    #[test]
    fn a_plugin_without_an_svg_shows_the_letter_of_its_name() {
        let icon = PluginIcon::new(None, "Tealcloud", false);

        assert_eq!(icon, PluginIcon::Letter(String::from("Tealcloud")));
    }

    #[test]
    fn a_broken_plugin_shows_the_broken_icon_even_with_an_svg() {
        assert_eq!(
            PluginIcon::new(Some(logo()), "OpenAI", true),
            PluginIcon::Broken
        );
        assert_eq!(PluginIcon::new(None, "OpenAI", true), PluginIcon::Broken);
    }
}
