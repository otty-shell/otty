//! Where a path really leads, as OTTY checks it (issue 09 of spec
//! 2026-11-25-agents-review): a part reaches a key file, a key database or
//! a file to remove through a link only when the real place is allowed
//! too. The real place is checked as if it were written from the home
//! folder or the variable folder it lies in, so a variable folder that is
//! itself a link keeps working.

use std::fs;
use std::path::{Path, PathBuf};

use otty_plugin_manifest::{Environment, Permissions};

use crate::HostError;
use crate::test_host::files::io_error;
use crate::test_host::not_allowed;

/// The real file behind `path`, every link resolved, when `allows` lets
/// the part reach both `path` as written and that real file.
pub(super) fn reachable_file(
    permissions: &Permissions,
    env: &Environment,
    path: &Path,
    allows: impl Fn(&Permissions, &Path) -> bool,
) -> Result<PathBuf, HostError> {
    if !allows(permissions, path) {
        return Err(not_allowed(path));
    }

    let real =
        fs::canonicalize(path).map_err(|error| io_error(&error, path))?;
    if real != path && !allows_real(permissions, env, &real, allows) {
        return Err(not_allowed(path));
    }

    Ok(real)
}

/// Where the entry `path` itself really is: the links of its folders
/// resolved, not a link it is itself, when `allows` lets the part reach
/// both `path` as written and that real place. A removal finds its file
/// this way, so a link is removed itself.
pub(super) fn reachable_entry(
    permissions: &Permissions,
    env: &Environment,
    path: &Path,
    allows: impl Fn(&Permissions, &Path) -> bool,
) -> Result<PathBuf, HostError> {
    if !allows(permissions, path) {
        return Err(not_allowed(path));
    }
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(not_allowed(path));
    };

    let real_folder =
        fs::canonicalize(folder).map_err(|error| io_error(&error, path))?;
    let real = real_folder.join(name);
    if real != path && !allows_real(permissions, env, &real, allows) {
        return Err(not_allowed(path));
    }

    Ok(real)
}

/// Whether `allows` lets the part reach the real place `real`, as it is
/// or written from the home folder or a variable folder of `env` it lies
/// in.
fn allows_real(
    permissions: &Permissions,
    env: &Environment,
    real: &Path,
    allows: impl Fn(&Permissions, &Path) -> bool,
) -> bool {
    if allows(permissions, real) {
        return true;
    }

    std::iter::once(env.home().to_path_buf())
        .chain(env.vars().map(|(_, value)| PathBuf::from(value)))
        .filter(|folder| folder.is_absolute())
        .any(|folder| {
            let Ok(real_folder) = fs::canonicalize(&folder) else {
                return false;
            };

            real.strip_prefix(&real_folder)
                .is_ok_and(|rest| allows(permissions, &folder.join(rest)))
        })
}
