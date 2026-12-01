use otty_app_i18n as i18n;

use super::state::{NotificationKind, NotificationsState};

/// Most characters a toast shows; a longer text is cut and ends with "…".
/// The list shows the whole text.
const TOAST_TEXT_LIMIT: usize = 300;

/// What the toast stack shows: the toasts, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToastStackViewModel {
    pub(super) toasts: Vec<ToastStackItemViewModel>,
}

impl ToastStackViewModel {
    /// Build the view model from the widget state.
    pub(super) fn from_state(state: &NotificationsState) -> Self {
        let toasts = state
            .toasts()
            .map(|toast| ToastStackItemViewModel {
                id: toast.id(),
                is_done: toast.kind() == NotificationKind::Done,
                opens: toast.place().is_some(),
                text: toast_text(toast.text()),
            })
            .collect();

        Self { toasts }
    }
}

/// One toast: the id its cross sends, whether it tells a finished action
/// rather than an error, whether a press opens the place it names, and
/// its text, cut when long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToastStackItemViewModel {
    pub(super) id: u64,
    pub(super) is_done: bool,
    pub(super) opens: bool,
    pub(super) text: String,
}

/// What the open list shows: the notifications, newest first, and whether
/// the broom has anything to clear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotificationListViewModel<'a> {
    pub(super) rows: Vec<NotificationListRowViewModel<'a>>,
    pub(super) can_clear: bool,
}

impl<'a> NotificationListViewModel<'a> {
    /// Build the view model from the widget state, or `None` while the
    /// list is closed.
    pub(super) fn from_state(state: &'a NotificationsState) -> Option<Self> {
        let opened_at = state.list_opened_at()?;

        let rows: Vec<NotificationListRowViewModel<'a>> = state
            .items()
            .map(|item| NotificationListRowViewModel {
                id: item.id(),
                is_done: item.kind() == NotificationKind::Done,
                opens: item.place().is_some(),
                text: item.text(),
                age: i18n::time_ago(
                    opened_at.saturating_duration_since(item.at()),
                ),
            })
            .collect();

        Some(Self {
            can_clear: !rows.is_empty(),
            rows,
        })
    }
}

/// One row of the list: the id its cross removes, whether it tells a
/// finished action rather than an error, whether a press opens the place
/// it names, the whole text and how long ago it came, counted to the
/// moment the list opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotificationListRowViewModel<'a> {
    pub(super) id: u64,
    pub(super) is_done: bool,
    pub(super) opens: bool,
    pub(super) text: &'a str,
    pub(super) age: String,
}

/// Return `text` as a toast shows it: whole up to 300 characters, else its
/// first 300 characters and "…".
fn toast_text(text: &str) -> String {
    match text.char_indices().nth(TOAST_TEXT_LIMIT) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use otty_app_i18n::Key;

    use super::*;

    fn state_with(texts: &[&str]) -> NotificationsState {
        let mut state = NotificationsState::default();
        for text in texts {
            state.push(String::from(*text), crate::testing::now());
        }

        state
    }

    #[test]
    fn the_toasts_show_newest_first_with_their_ids() {
        let state = state_with(&["disk full", "busy"]);
        let ids: Vec<u64> = state.toasts().map(|toast| toast.id()).collect();

        let vm = ToastStackViewModel::from_state(&state);

        assert_eq!(
            vm.toasts,
            vec![
                ToastStackItemViewModel {
                    id: ids[0],
                    is_done: false,
                    opens: false,
                    text: String::from("busy"),
                },
                ToastStackItemViewModel {
                    id: ids[1],
                    is_done: false,
                    opens: false,
                    text: String::from("disk full"),
                },
            ]
        );
    }

    /// Issue 35: a finished action is marked done in its toast and its row.
    #[test]
    fn a_finished_action_is_marked_done_in_its_toast_and_row() {
        let mut state = NotificationsState::default();
        state.push_done(
            String::from("Plugin X reloaded"),
            crate::testing::now(),
        );
        let toasts = ToastStackViewModel::from_state(&state);
        let _ = state.open_list(crate::testing::now());

        let list = NotificationListViewModel::from_state(&state)
            .expect("the list is open");

        assert!(toasts.toasts[0].is_done);
        assert!(list.rows[0].is_done);
    }

    /// Issue 01 of spec 2026-11-25-agents-review: the toast and the row of
    /// a notification that names a place can be pressed to open it.
    #[test]
    fn a_notification_with_a_place_opens_from_its_toast_and_row() {
        let mut state = NotificationsState::default();
        let place = otty_app_domain::place::AppPlace::AgentsAccount {
            plugin: String::from("openai"),
            account: String::from("chatgpt:made-up"),
        };
        state.push_with_place(
            String::from("refused"),
            place,
            crate::testing::now(),
        );
        state.push(String::from("disk full"), crate::testing::now());
        let toasts = ToastStackViewModel::from_state(&state);
        let _ = state.open_list(crate::testing::now());

        let list = NotificationListViewModel::from_state(&state)
            .expect("the list is open");

        let opens: Vec<bool> =
            toasts.toasts.iter().map(|toast| toast.opens).collect();
        let rows: Vec<bool> = list.rows.iter().map(|row| row.opens).collect();
        assert_eq!(opens, [false, true]);
        assert_eq!(rows, [false, true]);
    }

    #[test]
    fn no_toast_shows_nothing() {
        let vm =
            ToastStackViewModel::from_state(&NotificationsState::default());

        assert!(vm.toasts.is_empty());
    }

    /// A long error, such as a whole engine answer, does not fill the
    /// window: the toast shows its first 300 characters and "…". Letters
    /// that take several bytes are never cut in half.
    #[test]
    fn a_long_text_is_cut_at_300_characters_with_an_ellipsis() {
        let long = "ж".repeat(TOAST_TEXT_LIMIT + 20);
        let state = state_with(&[&long]);

        let vm = ToastStackViewModel::from_state(&state);

        let text = &vm.toasts[0].text;
        assert_eq!(text.chars().count(), TOAST_TEXT_LIMIT + 1);
        assert!(text.ends_with('…'), "{text}");
        assert!(text.starts_with(&"ж".repeat(TOAST_TEXT_LIMIT)));
    }

    #[test]
    fn the_list_has_no_view_model_while_it_is_closed() {
        let state = state_with(&["disk full"]);

        assert_eq!(NotificationListViewModel::from_state(&state), None);
    }

    /// Owner, Q3: the list shows relative times, counted to the moment it
    /// opened. Each row carries the id its cross removes.
    #[test]
    fn the_rows_show_newest_first_with_their_ids_and_age_when_the_list_opened()
    {
        let mut state = NotificationsState::default();
        let first = crate::testing::now();
        state.push(String::from("disk full"), first);
        state.push(String::from("busy"), first + Duration::from_secs(180));
        let _ = state.open_list(first + Duration::from_secs(210));
        let ids: Vec<u64> = state.items().map(|item| item.id()).collect();

        let vm = NotificationListViewModel::from_state(&state)
            .expect("the list is open");

        assert_eq!(
            vm.rows,
            vec![
                NotificationListRowViewModel {
                    id: ids[0],
                    is_done: false,
                    opens: false,
                    text: "busy",
                    age: i18n::t(Key::JustNow).to_owned(),
                },
                NotificationListRowViewModel {
                    id: ids[1],
                    is_done: false,
                    opens: false,
                    text: "disk full",
                    age: i18n::with_count(Key::TplMinutesAgo, 3),
                },
            ]
        );
        assert_ne!(ids[0], ids[1]);
        assert!(vm.can_clear);
    }

    /// The list shows the whole text, not the cut one of a toast.
    #[test]
    fn a_row_shows_the_whole_text() {
        let long = "a".repeat(TOAST_TEXT_LIMIT + 20);
        let mut state = state_with(&[&long]);
        let _ = state.open_list(crate::testing::now());

        let vm = NotificationListViewModel::from_state(&state)
            .expect("the list is open");

        assert_eq!(vm.rows[0].text, long);
    }

    #[test]
    fn an_empty_list_has_nothing_to_clear() {
        let mut state = NotificationsState::default();
        let _ = state.open_list(crate::testing::now());

        let vm = NotificationListViewModel::from_state(&state)
            .expect("the list is open");

        assert!(vm.rows.is_empty());
        assert!(!vm.can_clear);
    }

    #[test]
    fn a_text_of_300_characters_stays_whole() {
        let exact = "a".repeat(TOAST_TEXT_LIMIT);
        let state = state_with(&[&exact]);

        let vm = ToastStackViewModel::from_state(&state);

        assert_eq!(vm.toasts[0].text, exact);
    }
}
