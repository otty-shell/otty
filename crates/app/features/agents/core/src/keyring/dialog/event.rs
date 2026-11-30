/// What the user does in the keyring dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringDialogIntent {
    /// Allow was pressed: the plugin parts may read the entries of the
    /// system keyring they declare from now on.
    Allowed,
    /// Not now, the cross or Esc was pressed: nothing is read.
    NotNow,
}
