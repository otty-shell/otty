use super::key_place_field::KeyPlaceChoice;

/// What the key dialog was used for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyDialogIntent {
    /// Where the key is kept was picked: a file or a variable.
    KeyChoicePicked(KeyPlaceChoice),
    /// The path of the key file or the name of the variable changed.
    KeyChanged(String),
    /// The page where the key is made was asked for: it opens in the
    /// browser.
    PageOpened,
    /// Save or Enter: save where the key is kept.
    Submitted,
    /// Cancel, the cross or Esc: close the dialog and save nothing.
    Cancelled,
}
