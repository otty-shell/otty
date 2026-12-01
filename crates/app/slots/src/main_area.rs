use std::time::SystemTime;

use otty_app_theme::theme::ThemeProps;

use crate::{Component, MainContent};

/// A feature that draws the main area of a mode.
///
/// The frame owns the main area itself: its place between the side panels,
/// and which feature fills it. In Terminal mode that is the feature of the
/// tab in front (the terminal for a terminal tab), in Containers mode the
/// containers feature. The feature gives only what fills it, drawn from its
/// own state: the tab in front reached that state earlier, through an
/// intent.
///
/// What fills the main area is a [`MainContent`]: a screen, named with the
/// feature's own [`MainArea::Screen`] type so the screens of two features
/// never share their scrolling, or content that scrolls on its own, such as
/// the panes of a terminal.
///
/// The frame reads the clock when it draws and gives the time as `now`: a
/// feature reads no clock (a clippy ban of the feature crates), and an age
/// it shows, such as "Updated 2 min ago", moves with every redraw.
///
/// # Example
///
/// ```
/// use std::time::SystemTime;
///
/// use iced::widget::text;
/// use otty_app_slots::{Component, MainArea, MainContent};
/// use otty_app_theme::theme::{AppTheme, ThemeProps};
///
/// /// A page that shows the note it was given.
/// struct Note {
///     text: String,
/// }
///
/// #[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// enum NoteScreen {
///     Page,
/// }
///
/// impl Component for Note {
///     type Intent = String;
///     type Outcome = ();
///     type Ctx<'a> = ();
///
///     fn reduce(&mut self, text: String, _ctx: ()) -> Vec<()> {
///         self.text = text;
///
///         Vec::new()
///     }
/// }
///
/// impl MainArea for Note {
///     type Screen = NoteScreen;
///
///     fn main_area<'a>(
///         &'a self,
///         _theme: ThemeProps<'a>,
///         _now: SystemTime,
///     ) -> MainContent<'a, String, NoteScreen> {
///         MainContent::Screen {
///             id: NoteScreen::Page,
///             content: text(&self.text).into(),
///         }
///     }
/// }
///
/// let theme = AppTheme::default();
/// let mut note = Note {
///     text: String::new(),
/// };
/// let _ = note.reduce(String::from("Hello"), ());
///
/// let content = note.main_area(ThemeProps::new(&theme), SystemTime::now());
/// assert!(matches!(content, MainContent::Screen { .. }));
/// ```
pub trait MainArea: Component {
    /// The feature's own type that names its screens; see
    /// [`MainContent::Screen`].
    type Screen: Clone + PartialEq + 'static;

    /// Return what fills the main area, drawn with `theme` at the time
    /// `now`, which the ages it shows count up to.
    fn main_area<'a>(
        &'a self,
        theme: ThemeProps<'a>,
        now: SystemTime,
    ) -> MainContent<'a, Self::Intent, Self::Screen>;
}
