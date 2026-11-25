//! `NotificationList`: the popup list of past notifications.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, row, scrollable, svg, text};
use iced::{Alignment, Border, Element, Length, Padding, mouse};

use super::icon_button::{IconButton, IconButtonSize};
use super::icon_hover::IconHover;
use super::notice::NoticeTone;
use super::{glyph, menu, scrollbar};
use crate::palette::UiPalette;
use crate::{fonts, radius, spacing};

/// Width of the list.
const LIST_WIDTH: f32 = 360.0;
/// Height above which the rows scroll.
const LIST_MAX_HEIGHT: f32 = 420.0;
/// Padding around the header and the rows (`padding: 5px`, as in `Menu`).
const LIST_PADDING: f32 = menu::MENU_PADDING;
/// Text size of the title.
const TITLE_SIZE: f32 = 13.0;
/// Text size of the age under a notification.
const AGE_SIZE: f32 = 12.0;
/// Edge of the icon of a row.
const ICON_SIZE: f32 = 14.0;
/// Gap between the icon and the text of a row.
const ROW_GAP: f32 = 10.0;
/// Right padding of a row and of the header, the same for both so that the
/// crosses of the rows line up under the broom.
const ROW_PADDING_RIGHT: f32 = spacing::SPACE_1;

/// One past notification: what it told, its text, how long ago it came,
/// and the message its cross sends.
struct Row<Message> {
    tone: NoticeTone,
    text: String,
    age: String,
    on_remove: Message,
    on_press: Option<Message>,
}

/// The Clear all button: its icon, its tooltip and its message, if any.
struct Clear<Message> {
    icon: svg::Handle,
    label: String,
    on_press: Option<Message>,
}

/// Popup list of past notifications: a header with the title and a Clear
/// all icon button, then one row per notification with its icon, its text,
/// a muted age such as "3 min ago" and a cross that removes it. An error
/// row shows the error icon in `status-error`; a row of a finished action
/// ([`NotificationList::success_row`]) shows the check in `status-ok`. The
/// caller adds the rows newest first. A row lights up while the pointer is
/// over it, but a press on it sends nothing, only its cross does, unless
/// [`NotificationList::on_press_last`] gave it a message. Many rows
/// scroll; no rows show the empty text.
///
/// Components never bundle icons, so the caller passes the error icon, the
/// check of [`NotificationList::success_icon`] and the Clear all icon, such
/// as a broom.
///
/// # Example
///
/// ```
/// use iced::Element;
/// use iced::widget::svg;
/// use otty_ui_kit::components::notification_list::NotificationList;
/// use otty_ui_kit::palette::UiPalette;
///
/// #[derive(Clone)]
/// enum Message {
///     Clear,
///     Remove(u64),
/// }
///
/// let palette = UiPalette::otty_dark();
/// let error = svg::Handle::from_memory(&b"<svg/>"[..]);
/// let check = svg::Handle::from_memory(&b"<svg/>"[..]);
/// let broom = svg::Handle::from_memory(&b"<svg/>"[..]);
/// let list: Element<'_, Message> =
///     NotificationList::new("Notifications", error, &palette)
///         .success_icon(check)
///         .clear(broom, "Clear all", Some(Message::Clear))
///         .remove_label("Remove")
///         .empty("No notifications")
///         .success_row(
///             "Plugin OpenCode reloaded",
///             "just now",
///             Message::Remove(2),
///         )
///         .row(
///             "Could not save the pinned modes: disk full",
///             "just now",
///             Message::Remove(1),
///         )
///         .row(
///             "Could not stop web-1: busy",
///             "3 min ago",
///             Message::Remove(0),
///         )
///         .into();
/// ```
pub struct NotificationList<Message> {
    title: String,
    icon: svg::Handle,
    success_icon: Option<svg::Handle>,
    palette: UiPalette,
    clear: Option<Clear<Message>>,
    remove_label: String,
    empty: String,
    rows: Vec<Row<Message>>,
}

impl<Message> NotificationList<Message> {
    /// Creates an empty list with a `title` and the error `icon` its rows
    /// show.
    pub fn new(
        title: impl Into<String>,
        icon: svg::Handle,
        palette: &UiPalette,
    ) -> Self {
        Self {
            title: title.into(),
            icon,
            success_icon: None,
            palette: palette.clone(),
            clear: None,
            remove_label: String::new(),
            empty: String::new(),
            rows: Vec::new(),
        }
    }

    /// Sets the check the rows of finished actions show. Without it they
    /// show the icon given to [`NotificationList::new`].
    pub fn success_icon(mut self, icon: svg::Handle) -> Self {
        self.success_icon = Some(icon);
        self
    }

    /// Shows a Clear all icon button with `icon` in the header; `label` is
    /// its tooltip, such as "Clear all". It sends `message`, and without one
    /// it is disabled, as when there is nothing to clear.
    pub fn clear(
        mut self,
        icon: svg::Handle,
        label: impl Into<String>,
        message: Option<Message>,
    ) -> Self {
        self.clear = Some(Clear {
            icon,
            label: label.into(),
            on_press: message,
        });
        self
    }

    /// Sets the tooltip of the cross of every row, such as "Remove".
    pub fn remove_label(mut self, label: impl Into<String>) -> Self {
        self.remove_label = label.into();
        self
    }

    /// Sets the text shown while the list has no rows.
    pub fn empty(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    /// Appends a row with the error `text` and its `age`, such as "just
    /// now". Its cross sends `on_remove`.
    pub fn row(
        mut self,
        text: impl Into<String>,
        age: impl Into<String>,
        on_remove: Message,
    ) -> Self {
        self.rows.push(Row {
            tone: NoticeTone::Error,
            text: text.into(),
            age: age.into(),
            on_remove,
            on_press: None,
        });
        self
    }

    /// Appends a row of a finished action, such as "Plugin OpenCode
    /// reloaded", with its `age`: the check in `status-ok` in place of the
    /// error icon. Its cross sends `on_remove`.
    pub fn success_row(
        mut self,
        text: impl Into<String>,
        age: impl Into<String>,
        on_remove: Message,
    ) -> Self {
        self.rows.push(Row {
            tone: NoticeTone::Success,
            text: text.into(),
            age: age.into(),
            on_remove,
            on_press: None,
        });
        self
    }

    /// Makes a press on the row added last send `message`, such as
    /// opening the place it tells about; the pointer turns into a hand
    /// over it. Its cross still sends only its own message.
    pub fn on_press_last(mut self, message: Message) -> Self {
        if let Some(row) = self.rows.last_mut() {
            row.on_press = Some(message);
        }
        self
    }
}

impl<'a, Message: Clone + 'a> From<NotificationList<Message>>
    for Element<'a, Message>
{
    fn from(value: NotificationList<Message>) -> Self {
        let palette = value.palette;

        let header = header_view(value.title, value.clear, &palette);
        let body = if value.rows.is_empty() {
            empty_view(value.empty, &palette)
        } else {
            let icons = RowIcons {
                success: value
                    .success_icon
                    .unwrap_or_else(|| value.icon.clone()),
                error: value.icon,
            };
            rows_view(value.rows, &icons, &value.remove_label, &palette)
        };

        container(column![header, body].width(Length::Fill))
            .width(LIST_WIDTH)
            .padding(LIST_PADDING)
            .style(menu::surface_style(&palette))
            .into()
    }
}

/// The icons of the rows: the error mark and the check.
struct RowIcons {
    error: svg::Handle,
    success: svg::Handle,
}

impl RowIcons {
    /// Returns the icon of a row that tells `tone`: the check of a
    /// success, else the mark of the list.
    fn of(&self, tone: NoticeTone) -> svg::Handle {
        match tone {
            NoticeTone::Success => self.success.clone(),
            _ => self.error.clone(),
        }
    }
}

/// Builds the header: the title, and the Clear all icon button at the
/// right.
fn header_view<'a, Message: Clone + 'a>(
    title: String,
    clear: Option<Clear<Message>>,
    palette: &UiPalette,
) -> Element<'a, Message> {
    let mut line = row![
        text(title)
            .size(TITLE_SIZE)
            .font(fonts::UI_SEMIBOLD)
            .color(palette.text_strong())
            .width(Length::Fill)
    ]
    .align_y(Alignment::Center);
    if let Some(clear) = clear {
        line = line.push(
            IconButton::new(clear.icon, clear.label, palette)
                .size(IconButtonSize::Small)
                .on_press_maybe(clear.on_press),
        );
    }

    container(line)
        .padding(Padding {
            top: 0.0,
            right: ROW_PADDING_RIGHT,
            bottom: spacing::SPACE_1,
            left: menu::ITEM_PADDING_X,
        })
        .into()
}

/// Builds the muted line shown while there are no rows.
fn empty_view<'a, Message: 'a>(
    empty: String,
    palette: &UiPalette,
) -> Element<'a, Message> {
    container(
        text(empty)
            .size(menu::ITEM_TEXT_SIZE)
            .font(fonts::UI)
            .color(palette.text_muted())
            .wrapping(Wrapping::Word),
    )
    .padding(Padding::from([spacing::SPACE_3, menu::ITEM_PADDING_X]))
    .into()
}

/// Builds the rows in a scroller that stops growing at
/// [`LIST_MAX_HEIGHT`].
fn rows_view<'a, Message: Clone + 'a>(
    rows: Vec<Row<Message>>,
    icons: &RowIcons,
    remove_label: &str,
    palette: &UiPalette,
) -> Element<'a, Message> {
    let mut list = column![].width(Length::Fill);
    for notification in rows {
        let icon = icons.of(notification.tone);
        list = list.push(row_view(notification, icon, remove_label, palette));
    }

    container(
        scrollable(list)
            .width(Length::Fill)
            .direction(scrollbar::vertical())
            .style(scrollbar::style(palette)),
    )
    .max_height(LIST_MAX_HEIGHT)
    .into()
}

/// Builds one row: the icon of its tone, then the text with its age under it,
/// then the cross, the icon and the cross centered on the text. Long text
/// wraps before the cross. The row lights up while the pointer is over it.
fn row_view<'a, Message: Clone + 'a>(
    notification: Row<Message>,
    icon: svg::Handle,
    remove_label: &str,
    palette: &UiPalette,
) -> Element<'a, Message> {
    let icon_color = notification.tone.icon_color(palette);
    let icon =
        svg(icon)
            .width(ICON_SIZE)
            .height(ICON_SIZE)
            .style(move |_, _| svg::Style {
                color: Some(icon_color),
            });
    let words = column![
        text(notification.text)
            .size(menu::ITEM_TEXT_SIZE)
            .font(fonts::UI)
            .color(palette.text_body())
            .wrapping(Wrapping::WordOrGlyph),
        text(notification.age)
            .size(AGE_SIZE)
            .font(fonts::UI)
            .color(palette.text_muted()),
    ]
    .spacing(2.0)
    .width(Length::Fill);
    let content = row![icon, words]
        .spacing(ROW_GAP)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    // No hover background on the cross: the lit row already has one, and
    // the cross turns brighter instead, as on a session row.
    let cross = IconButton::new(glyph::cross(), remove_label, palette)
        .size(IconButtonSize::Small)
        .hover_background(false)
        .on_press(notification.on_remove);

    let pointer = IconHover::new();
    let lit_row =
        container(
            row![content, cross]
                .spacing(spacing::SPACE_1)
                .align_y(Alignment::Center),
        )
        .padding(Padding {
            top: spacing::SPACE_2,
            right: ROW_PADDING_RIGHT,
            bottom: spacing::SPACE_2,
            left: menu::ITEM_PADDING_X,
        })
        .style(pointer.container_style(
            row_style(palette, false),
            row_style(palette, true),
        ));
    let watched = pointer.watch(lit_row);

    match notification.on_press {
        Some(message) => mouse_area(watched)
            .on_press(message)
            .interaction(mouse::Interaction::Pointer)
            .into(),
        None => watched,
    }
}

/// Style of a row: the `surface-hover` of menu items while the pointer is
/// over it, no background otherwise.
fn row_style(palette: &UiPalette, is_lit: bool) -> container::Style {
    container::Style {
        background: is_lit.then(|| palette.surface_hover().into()),
        border: Border {
            radius: radius::RADIUS_XS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use iced::{Point, Size};
    use iced_test::selector::Candidate;
    use iced_test::{Simulator, simulator};

    use super::*;
    use crate::components::glyph;
    use crate::size;
    use crate::testing::pictures::draws;
    use crate::testing::temp_dir::TempDir;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Message {
        Clear,
        Remove(u64),
        Open(u64),
    }

    /// A list whose rows send `Remove` with their id from their cross.
    fn list(rows: &[(u64, &str, &str)]) -> NotificationList<Message> {
        let palette = UiPalette::otty_dark();
        let mut list =
            NotificationList::new("Notifications", glyph::plus(), &palette)
                .clear(glyph::plus(), "Clear all", Some(Message::Clear))
                .remove_label("Remove")
                .empty("No notifications");
        for (id, text, age) in rows {
            list = list.row(*text, *age, Message::Remove(*id));
        }

        list
    }

    /// Horizontal center of the broom and of the row crosses, which line
    /// up, when the list sits at the origin.
    fn controls_x() -> f32 {
        LIST_WIDTH - LIST_PADDING - ROW_PADDING_RIGHT - size::CONTROL_SM / 2.0
    }

    /// Presses the cross of the row that shows `text` and `age`: the cross
    /// is centered on the text and the age under it.
    fn press_cross(ui: &mut Simulator<'_, Message>, text: &str, age: &str) {
        let text = ui.find(text).expect("row should show").bounds();
        let age = ui.find(age).expect("age should show").bounds();
        let middle = (text.y + age.y + age.height) / 2.0;

        ui.point_at(Point::new(controls_x(), middle));
        let _ = ui.simulate(simulator::click());
    }

    /// Presses the broom, which is centered on the title line.
    fn press_broom(ui: &mut Simulator<'_, Message>) {
        let title = ui.find("Notifications").expect("title").bounds();

        ui.point_at(Point::new(controls_x(), title.center_y()));
        let _ = ui.simulate(simulator::click());
    }

    /// Issue 35: a finished action joins the list with the check of its
    /// tone, an error with the error icon.
    #[test]
    fn given_success_row_then_it_shows_the_check() {
        let palette = UiPalette::otty_dark();
        let check = glyph::cross();

        let list =
            NotificationList::new("Notifications", glyph::plus(), &palette)
                .success_icon(check.clone())
                .success_row(
                    "Plugin OpenCode reloaded",
                    "just now",
                    Message::Clear,
                )
                .row("disk full", "just now", Message::Clear);
        let icons = RowIcons {
            error: list.icon.clone(),
            success: list.success_icon.clone().expect("the check"),
        };
        let tones: Vec<NoticeTone> =
            list.rows.iter().map(|row| row.tone).collect();

        assert_eq!(tones, [NoticeTone::Success, NoticeTone::Error]);
        assert_eq!(icons.of(NoticeTone::Success), check);
        assert_eq!(icons.of(NoticeTone::Error), glyph::plus());
        let mut ui = simulator(list);
        assert!(ui.find("Plugin OpenCode reloaded").is_ok());
    }

    #[test]
    fn given_rows_then_each_shows_its_text_and_age_in_the_given_order() {
        let mut ui = simulator(list(&[
            (1, "Could not save the pinned modes: disk full", "just now"),
            (0, "Could not stop web-1: busy", "3 min ago"),
        ]));

        let newest = ui
            .find("Could not save the pinned modes: disk full")
            .expect("newest row should show")
            .bounds();
        let older = ui
            .find("Could not stop web-1: busy")
            .expect("older row should show")
            .bounds();

        assert!(ui.find("just now").is_ok());
        assert!(ui.find("3 min ago").is_ok());
        assert!(ui.find("Notifications").is_ok());
        assert!(ui.find("No notifications").is_err());
        assert!(newest.y < older.y);
    }

    #[test]
    fn given_no_rows_then_the_empty_text_shows() {
        let mut ui = simulator(list(&[]));

        assert!(ui.find("Notifications").is_ok());
        assert!(ui.find("No notifications").is_ok());
    }

    #[test]
    fn given_rows_when_a_row_cross_is_pressed_then_only_its_message_is_sent() {
        let mut ui = simulator(list(&[
            (7, "Could not save the pinned modes: disk full", "just now"),
            (3, "Could not stop web-1: busy", "3 min ago"),
        ]));

        press_cross(&mut ui, "Could not stop web-1: busy", "3 min ago");

        let messages: Vec<Message> = ui.into_messages().collect();
        assert_eq!(messages, vec![Message::Remove(3)]);
    }

    /// A row that leads somewhere sends its message on a press of its
    /// text; its cross still only removes it, and a row without one sends
    /// nothing.
    #[test]
    fn given_pressable_row_when_pressed_then_its_message_is_sent() {
        let palette = UiPalette::otty_dark();
        let list =
            NotificationList::new("Notifications", glyph::plus(), &palette)
                .remove_label("Remove")
                .row(
                    "Plugin asked to run a command",
                    "just now",
                    Message::Remove(4),
                )
                .on_press_last(Message::Open(4))
                .row("disk full", "1 h ago", Message::Remove(2));
        let mut ui = simulator(list);

        ui.click("Plugin asked to run a command")
            .expect("row should show");
        ui.click("disk full").expect("row should show");
        press_cross(&mut ui, "Plugin asked to run a command", "just now");

        let messages: Vec<Message> = ui.into_messages().collect();
        assert_eq!(messages, vec![Message::Open(4), Message::Remove(4)]);
    }

    #[test]
    fn given_clear_with_a_message_when_the_broom_is_pressed_then_it_is_sent() {
        let mut ui =
            simulator(list(&[(0, "Could not stop web-1: busy", "1 h ago")]));

        press_broom(&mut ui);

        let messages: Vec<Message> = ui.into_messages().collect();
        assert_eq!(messages, vec![Message::Clear]);
    }

    #[test]
    fn given_clear_without_a_message_when_the_broom_is_pressed_then_nothing_is_sent()
     {
        let palette = UiPalette::otty_dark();
        let mut ui = simulator(
            NotificationList::<Message>::new(
                "Notifications",
                glyph::plus(),
                &palette,
            )
            .clear(glyph::plus(), "Clear all", None)
            .empty("No notifications"),
        );

        press_broom(&mut ui);

        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn given_a_row_when_its_text_is_pressed_then_nothing_is_sent() {
        let mut ui =
            simulator(list(&[(0, "Could not stop web-1: busy", "1 h ago")]));

        ui.click("Could not stop web-1: busy")
            .expect("row should show");

        assert_eq!(ui.into_messages().count(), 0);
    }

    /// Two rows, the first with a long text that wraps, for the pictures
    /// of the hover tests.
    fn hover_list() -> NotificationList<Message> {
        list(&[
            (1, "Could not save the pinned modes: disk full", "just now"),
            (0, "Could not stop web-1: busy", "3 min ago"),
        ])
    }

    /// Spots for the pointer: on the text of the first row, on the left
    /// padding of the first row, on the text of the second row, and on
    /// the title.
    fn pointer_spots() -> [Point; 4] {
        let mut ui = simulator(hover_list());
        let first = ui
            .find("Could not save the pinned modes: disk full")
            .expect("first row should show")
            .bounds();
        let second = ui
            .find("Could not stop web-1: busy")
            .expect("second row should show")
            .bounds();
        let title = ui.find("Notifications").expect("title").bounds();

        [
            Point::new(first.x + 4.0, first.center_y()),
            Point::new(LIST_PADDING + 2.0, first.center_y()),
            Point::new(second.x + 4.0, second.center_y()),
            Point::new(title.x + 4.0, title.center_y()),
        ]
    }

    /// A window for the list, as [`draws`] places it.
    const WINDOW: Size = Size::new(LIST_WIDTH + 80.0, LIST_MAX_HEIGHT + 80.0);

    /// The hover list, for [`draws`].
    fn drawn_hover_list() -> Element<'static, ()> {
        Element::from(hover_list()).map(|_| ())
    }

    /// A row lights up wherever the pointer is on it, the padding too, and
    /// only that row: with the pointer on another row, on the title or
    /// away, it is not lit.
    #[test]
    fn given_a_row_when_the_pointer_is_over_it_then_only_that_row_lights_up() {
        let folder = TempDir::new("notification-list");
        let lit = folder.path().join("first-row-lit");
        let idle = folder.path().join("idle");
        let [on_text, on_padding, on_second_row, on_title] = pointer_spots();

        let matches = |pointer: Option<Point>, reference: &std::path::Path| {
            draws(&drawn_hover_list, WINDOW, pointer, reference)
        };

        assert!(matches(Some(on_text), &lit));
        assert!(matches(Some(on_padding), &lit));
        assert!(!matches(Some(on_second_row), &lit));
        assert!(matches(None, &idle));
        assert!(matches(Some(on_title), &idle));
        assert!(!matches(None, &lit));
    }

    /// A lit row has the hover surface of menu items, as the other rows of
    /// a popup do; an idle row has no background of its own.
    #[test]
    fn given_a_row_then_it_has_the_menu_hover_surface_only_while_lit() {
        for palette in [UiPalette::otty_dark(), UiPalette::otty_light()] {
            let lit = row_style(&palette, true);
            let idle = row_style(&palette, false);

            assert_eq!(lit.background, Some(palette.surface_hover().into()));
            assert_eq!(lit.border.radius, radius::RADIUS_XS.into());
            assert_eq!(idle.background, None);
        }
    }

    /// The scroller of the rows: where it is and how tall its rows are.
    fn rows_scroller(
        ui: &mut Simulator<'_, Message>,
    ) -> (iced::Rectangle, iced::Rectangle) {
        ui.find(|candidate: Candidate<'_>| match candidate {
            Candidate::Scrollable {
                bounds,
                content_bounds,
                ..
            } => Some((bounds, content_bounds)),
            _ => None,
        })
        .expect("the rows should scroll")
    }

    #[test]
    fn given_many_rows_then_the_list_keeps_its_height_and_the_rows_scroll() {
        let texts: Vec<String> = (0..40)
            .map(|index| format!("Could not stop web-{index}: busy"))
            .collect();
        let rows: Vec<(u64, &str, &str)> = texts
            .iter()
            .map(|text| (0, text.as_str(), "just now"))
            .collect();
        let mut ui = simulator(list(&rows));

        let (bounds, content) = rows_scroller(&mut ui);

        assert!(bounds.height <= LIST_MAX_HEIGHT, "{bounds:?}");
        assert!(content.height > bounds.height, "{content:?}");
    }

    /// A long text wraps before the cross, so it never runs under it.
    #[test]
    fn given_a_long_text_then_it_wraps_before_the_cross() {
        let long = "Could not save the pinned modes: the configuration \
                    folder is on a disk that is full, so nothing was written";
        let mut ui = simulator(list(&[(0, long, "just now")]));

        let text = ui.find(long).expect("row should show").bounds();
        let title = ui.find("Notifications").expect("title").bounds();

        let cross_left = controls_x() - size::CONTROL_SM / 2.0;
        assert!(text.x + text.width <= cross_left, "{text:?}");
        assert!(text.height > title.height * 1.5, "{text:?}");
    }

    /// The title fills the header up to the broom, which ends near the
    /// right edge of the fixed-width list.
    #[test]
    fn given_list_then_it_is_its_fixed_width() {
        let mut ui = simulator(list(&[]));

        let title = ui.find("Notifications").expect("title").bounds();

        let broom_left = controls_x() - size::CONTROL_SM / 2.0;
        let right = title.x + title.width;
        assert!((right - broom_left).abs() < 1.0, "{title:?}");
    }
}
