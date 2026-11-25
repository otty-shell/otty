//! The permissions of each part of a plugin: what the manifest declares,
//! the checks the host operations make on every call, the commands a part
//! may start in a tab, and the plain words the install dialog shows.

mod check;
mod declared;
mod otty_folders;
mod starts;
mod words;

pub use crate::permissions::check::{
    KeyColumn, KeyPlace, LoginFolder, Permissions,
};
pub(crate) use crate::permissions::declared::check_host;
pub use crate::permissions::declared::{
    JsonPointer, KeyRule, KeyringRule, LoginKeys, LoginRule, PartPermissions,
    ProgramRule,
};
pub(crate) use crate::permissions::starts::start_rules;
pub use crate::permissions::starts::{StartRefusal, StartRule};
pub use crate::permissions::words::PermissionLine;
