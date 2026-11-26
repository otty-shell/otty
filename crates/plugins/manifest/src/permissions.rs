//! The permissions of each part of a plugin: what the manifest declares,
//! the checks the host operations make on every call, the commands a part
//! may start in a tab, and the lines the dialogs build their words from
//! and `plugins.json` keeps as granted.

mod check;
mod declared;
mod lines;
mod otty_folders;
mod starts;

pub use crate::permissions::check::{
    KeyColumn, KeyPlace, LoginFolder, Permissions,
};
pub(crate) use crate::permissions::declared::check_host;
pub use crate::permissions::declared::{
    JsonPointer, KeyRule, KeyringRule, LoginKeys, LoginRule, PartPermissions,
    ProgramRule,
};
pub use crate::permissions::lines::PermissionLine;
pub(crate) use crate::permissions::lines::program_lines;
pub(crate) use crate::permissions::starts::start_rules;
pub use crate::permissions::starts::{StartRefusal, StartRule};
