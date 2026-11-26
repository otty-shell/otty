//! The permissions of each part of a plugin: what the manifest declares,
//! the checks the host operations make on every call, the commands a part
//! may start in a tab, the lines the dialogs build their words from and
//! `plugins.json` keeps as granted, the level those lines give a part, and
//! the `read` masks that also read one of its key places whole.

mod check;
mod declared;
mod level;
mod lines;
mod otty_folders;
mod read_whole;
mod starts;

pub use crate::permissions::check::{
    KeyColumn, KeyPlace, LoginFolder, Permissions,
};
pub(crate) use crate::permissions::declared::check_host;
pub use crate::permissions::declared::{
    JsonPointer, KeyRule, KeyringRule, LoginKeys, LoginRule, PartPermissions,
    ProgramRule,
};
pub use crate::permissions::level::AccessLevel;
pub use crate::permissions::lines::PermissionLine;
pub(crate) use crate::permissions::lines::program_lines;
pub use crate::permissions::read_whole::read_whole_by;
pub(crate) use crate::permissions::starts::start_rules;
pub use crate::permissions::starts::{StartRefusal, StartRule};
