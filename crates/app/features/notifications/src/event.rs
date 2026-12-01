use otty_app_domain::place::AppPlace;

/// What the notifications feature is asked to do.
#[derive(Debug, Clone)]
pub enum NotificationsIntent {
    /// Tell the user about an error: a toast at the top of the window.
    /// Carries the text, already in the user's language.
    Push(String),
    /// Tell the user about an error whose cause shows at `place`, such as
    /// the need of a refused command on a profile's page: as
    /// [`NotificationsIntent::Push`], and a press on its toast or its row
    /// opens that place.
    PushWithPlace {
        /// The text, already in the user's language.
        text: String,
        /// The place a press opens.
        place: AppPlace,
    },
    /// Tell the user that an action finished, such as "Plugin OpenCode
    /// reloaded": a neutral toast with a green check. Carries the text,
    /// already in the user's language.
    PushDone(String),
    /// The cross of a toast was pressed; carries the toast's id.
    DismissToast(u64),
    /// A tick of the toast timer: toasts shown long enough go away.
    Tick,
    /// The bell or the palette entry asked for the list.
    OpenList,
    /// Esc, a press outside the list, a shortcut or another menu closed
    /// the list.
    CloseList,
    /// The broom of the list was pressed: every notification goes.
    Clear,
    /// The cross of a row in the list was pressed; carries the id of the
    /// notification it removes.
    Remove(u64),
    /// A toast or a row of the list was pressed; carries the id of its
    /// notification. One with a place opens it; one without does nothing.
    Open(u64),
}

/// What the notifications feature reports back to the frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationsOutcome {
    /// The list opened: it takes the keyboard from every widget, as any
    /// menu does.
    ListOpened,
    /// The list closed: in Terminal mode the active pane gets the keyboard
    /// back.
    ListClosed,
    /// A notification with a place was pressed: the binary shows that
    /// place, such as the page of a profile in Agents mode.
    OpenPlace(AppPlace),
}
