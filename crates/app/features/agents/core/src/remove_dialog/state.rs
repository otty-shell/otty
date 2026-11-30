use otty_agents::{Account, Profile};

/// What the remove dialog asks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Removal {
    /// An added profile, which leaves the saved profiles; its config folder and
    /// its sessions stay on disk.
    Profile(Profile),
    /// OTTY's own login of this account, which leaves the saved profiles with
    /// its private folder.
    OwnLogin(Account),
}
