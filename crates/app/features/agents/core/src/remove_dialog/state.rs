use otty_agents::{Account, Profile};

/// What the remove dialog asks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Removal {
    /// An added profile, which leaves the agents setup; its config folder and
    /// its sessions stay on disk.
    Profile(Profile),
    /// OTTY's own login of this account, which leaves the agents setup with
    /// its private folder.
    OwnLogin(Account),
}
