/// What the Rename dialog was used for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameIntent {
    /// The name typed in the field changed.
    NameChanged(String),
    /// Save or Enter: save the name.
    Submitted,
    /// Cancel, the cross or Esc: close the dialog and save nothing.
    Cancelled,
}
