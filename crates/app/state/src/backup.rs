//! The copy of the database kept at each clean exit, `state.db.backup`
//! next to it, as VS Code keeps `state.vscdb.backup`: when the database is
//! found damaged at a later open, a good copy brings the data back as it
//! was at that exit. The copy kept before a schema step is written the same
//! way ([`copy_into`]).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rusqlite::{Connection, OpenFlags};

use crate::error::{StateError, path_text};
use crate::opening::{checked_version, with_suffix};

/// Keep a copy of the database `file` through `connection`, in place of
/// the copy kept before; a copy that fails keeps the one before.
pub(crate) fn keep(
    connection: &Connection,
    file: &Path,
) -> Result<(), StateError> {
    copy_into(connection, &backup_of(file))
}

/// Copy the database of `connection` to `target`: written to a temporary
/// file next to it first, then put in its place, so a copy that fails or
/// stops halfway never stands under the name of a good one.
pub(crate) fn copy_into(
    connection: &Connection,
    target: &Path,
) -> Result<(), StateError> {
    let temporary = with_suffix(target, ".tmp");

    // `VACUUM INTO` refuses a file that is there.
    match fs::remove_file(&temporary) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(StateError::File {
                path: temporary,
                source: error,
            });
        },
        _ => {},
    }

    let copied = connection.execute("VACUUM INTO ?1", [path_text(&temporary)?]);
    if let Err(error) = copied {
        if let Err(left) = fs::remove_file(&temporary)
            && left.kind() != ErrorKind::NotFound
        {
            log::warn!("{}: {left}", temporary.display());
        }
        return Err(error.into());
    }

    fs::rename(&temporary, target).map_err(|source| StateError::File {
        path: target.to_path_buf(),
        source,
    })
}

/// Put the copy of the damaged database `file` in its place, when there is
/// one and SQLite's own check finds it whole, and give the time it was made.
/// `None` when there is no good copy: a new empty database is made then.
/// The copy itself stays.
pub(crate) fn restore(file: &Path) -> Result<Option<SystemTime>, StateError> {
    let backup = backup_of(file);
    let failed = |source| StateError::File {
        path: backup.clone(),
        source,
    };

    let made_at = match fs::metadata(&backup) {
        Ok(metadata) => metadata.modified().map_err(failed)?,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(error)),
    };
    if let Err(error) = check_whole(&backup) {
        log::warn!("{}: {error}; not used", backup.display());
        return Ok(None);
    }

    fs::copy(&backup, file).map_err(failed)?;
    Ok(Some(made_at))
}

/// The copy of the database `file`: `<file>.backup`.
fn backup_of(file: &Path) -> PathBuf {
    with_suffix(file, ".backup")
}

/// Whether SQLite reads the database `path` as a whole one.
fn check_whole(path: &Path) -> Result<(), StateError> {
    let connection =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;

    checked_version(&connection).map(|_| ())
}
