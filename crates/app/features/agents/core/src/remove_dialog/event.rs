/// What the user does in the remove dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoveDialogIntent {
    /// Remove was pressed: the removal is confirmed.
    Confirmed,
    /// Cancel, the cross or Esc was pressed: nothing is removed.
    Cancelled,
}
