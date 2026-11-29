/// What the Add account dialog was used for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddAccountIntent {
    /// The Provider select was pressed: open or close its list.
    ProviderListToggled,
    /// The provider at this place of the list was picked.
    ProviderPicked(usize),
    /// Continue: log in with the agent of the picked provider.
    Continued,
    /// Cancel, the cross or Esc: close the dialog and make nothing.
    Cancelled,
    /// Manage plugins… of a dialog with no provider part on: open Plugins
    /// mode.
    PluginsOpened,
}
