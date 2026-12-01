//! Opening `state.db`: the folder, the lock that keeps a second OTTY to
//! reading, SQLite's own check of the file, moving a damaged file aside,
//! the schema steps, and the read-only open of a database made by a newer
//! OTTY or open in another one.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fmt, fs};

use rusqlite::{Connection, OpenFlags};
use rusqlite_migration::Migrations;

use crate::backup;
use crate::error::StateError;
use crate::migrations::{self, Steps};

/// What the user is told about opening the database.
///
/// # Example
///
/// ```
/// use otty_app_state::OpenNotice;
///
/// let notice = OpenNotice::MadeByNewerOtty {
///     version: 3,
///     known: 2,
/// };
///
/// assert!(format!("{notice}").contains("newer OTTY"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenNotice {
    /// The database was made by a newer OTTY: its schema version is past
    /// the last step this OTTY knows, so it is only read, and nothing the
    /// user changes is saved.
    MadeByNewerOtty {
        /// The schema version of the database.
        version: usize,
        /// The last schema version this OTTY knows.
        known: usize,
    },
    /// Another OTTY has the database open: this one only reads it, so the
    /// two do not write over each other's groups, and nothing the user
    /// changes is saved.
    OpenInAnotherOtty,
    /// The file was no SQLite database or was damaged: it was moved aside,
    /// and the data came back from the copy of the last clean exit, or,
    /// with no good copy, a new empty database was made.
    MovedAside {
        /// Where the old file is now.
        broken: PathBuf,
        /// What was wrong with it.
        reason: String,
        /// When the copy the data came back from was made; `None` when a
        /// new empty database was made.
        restored: Option<SystemTime>,
    },
}

impl fmt::Display for OpenNotice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MadeByNewerOtty { version, known } => write!(
                f,
                "the state database has schema version {version}, made by a newer OTTY \
                 that knows more than version {known}; it is only read"
            ),
            Self::OpenInAnotherOtty => write!(
                f,
                "the state database is open in another OTTY; it is only read"
            ),
            Self::MovedAside {
                broken,
                reason,
                restored: Some(_),
            } => write!(
                f,
                "the state database was damaged ({reason}); it was moved to {} and the copy of the last clean exit was used",
                broken.display()
            ),
            Self::MovedAside { broken, reason, .. } => write!(
                f,
                "the state database was damaged ({reason}); it was moved to {} and a new one was made",
                broken.display()
            ),
        }
    }
}

/// An open database, as the store keeps it.
pub(crate) struct Opened {
    /// The connection for the whole run.
    pub(crate) connection: Connection,
    /// The database is only read.
    pub(crate) is_read_only: bool,
    /// What the user is told about the open.
    pub(crate) notice: Option<OpenNotice>,
    /// The lock file next to the database, locked for as long as it is
    /// kept; `None` when this OTTY only reads or the system has no locks.
    pub(crate) lock: Option<File>,
}

/// The lock on `<state.db>.lock`.
enum Lock {
    /// This OTTY holds it for as long as the file is kept.
    Held(File),
    /// Another OTTY holds it.
    HeldByAnother,
    /// The system has no file locks: the database is written as before
    /// the lock.
    NotSupported,
}

/// Open the database `file` with the schema steps `migrations`. When
/// another OTTY holds the lock next to it, the database is only read: the
/// two write whole groups, so the last to save would erase what the other
/// saved. A file that is no database or is damaged is moved aside, once,
/// and the copy of the last clean exit takes its place, or a new one when
/// there is no good copy.
pub(crate) fn open(
    file: &Path,
    migrations: &Migrations<'_>,
) -> Result<Opened, StateError> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(|source| StateError::File {
            path: folder.to_path_buf(),
            source,
        })?;
    }

    let lock = match take_lock(file)? {
        Lock::Held(lock) => Some(lock),
        Lock::NotSupported => None,
        Lock::HeldByAnother => {
            log::warn!("{}: open in another OTTY; only read", file.display());
            return open_read_only(file, OpenNotice::OpenInAnotherOtty);
        },
    };

    let mut opened = match open_writable(file, migrations) {
        Err(error) if error.is_damage() => {
            let broken = move_aside(file, SystemTime::now())?;
            log::warn!(
                "{}: {error}; moved to {}",
                file.display(),
                broken.display()
            );
            let restored = restored_from_backup(file);

            let mut opened = open_writable(file, migrations)?;
            opened.notice = Some(OpenNotice::MovedAside {
                broken,
                reason: format!("{error}"),
                restored,
            });
            opened
        },
        opened => opened?,
    };
    opened.lock = lock;

    Ok(opened)
}

/// Open a new empty database in memory with the schema steps
/// `migrations`.
pub(crate) fn open_in_memory(
    migrations: &Migrations<'_>,
) -> Result<Opened, StateError> {
    let mut connection = Connection::open_in_memory()?;

    migrations.to_latest(&mut connection)?;
    connection.pragma_update(None, "foreign_keys", true)?;

    Ok(Opened {
        connection,
        is_read_only: false,
        notice: None,
        lock: None,
    })
}

/// Open `file` to read and write it, after SQLite's own check, and run
/// the missing schema steps; a database of a newer OTTY is opened again
/// read-only.
fn open_writable(
    file: &Path,
    migrations: &Migrations<'_>,
) -> Result<Opened, StateError> {
    let mut connection = Connection::open(file)?;
    let version = checked_version(&connection)?;

    let steps =
        migrations::run_steps(&mut connection, file, version, migrations)?;
    if let Steps::TooNew { version, known } = steps {
        drop(connection);
        log::warn!(
            "{}: schema version {version} is past {known}; only read",
            file.display()
        );
        let notice = OpenNotice::MadeByNewerOtty { version, known };
        return open_read_only(file, notice);
    }

    // A crash mid-write leaves the old state. SQLite keeps the WAL mode in
    // the file, but the foreign keys switch only for one connection.
    let journal: String = connection.pragma_update_and_check(
        None,
        "journal_mode",
        "WAL",
        |row| row.get(0),
    )?;
    if !journal.eq_ignore_ascii_case("wal") {
        log::warn!(
            "{}: SQLite keeps the {journal} journal, not WAL",
            file.display()
        );
    }
    connection.pragma_update(None, "foreign_keys", true)?;

    Ok(Opened {
        connection,
        is_read_only: false,
        notice: None,
        lock: None,
    })
}

/// Open the database `file` of a newer OTTY only to read it.
fn open_read_only(
    file: &Path,
    notice: OpenNotice,
) -> Result<Opened, StateError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;

    let connection = Connection::open_with_flags(file, flags)?;
    connection.pragma_update(None, "foreign_keys", true)?;

    Ok(Opened {
        connection,
        is_read_only: true,
        notice: Some(notice),
        lock: None,
    })
}

/// Take the lock on `<file>.lock`, made when it is missing. The lock goes
/// when its file is dropped or the process ends, also after a crash.
fn take_lock(file: &Path) -> Result<Lock, StateError> {
    let path = with_suffix(file, ".lock");
    let lock_file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|source| StateError::File {
            path: path.clone(),
            source,
        })?;

    match lock_file.try_lock() {
        Ok(()) => Ok(Lock::Held(lock_file)),
        Err(TryLockError::WouldBlock) => Ok(Lock::HeldByAnother),
        Err(TryLockError::Error(error)) => {
            log::warn!("{}: no lock: {error}", path.display());
            Ok(Lock::NotSupported)
        },
    }
}

/// The schema version of the database, after SQLite's own quick check of
/// the whole file. A file that is no database fails at the first read.
pub(crate) fn checked_version(
    connection: &Connection,
) -> Result<usize, StateError> {
    let version: i64 =
        connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    let mut check = connection.prepare("PRAGMA quick_check")?;
    let problems = check
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if problems != ["ok"] {
        return Err(StateError::Damaged(problems.join("; ")));
    }

    usize::try_from(version)
        .map_err(|_| StateError::Damaged(format!("schema version {version}")))
}

/// Put the copy of the last clean exit in place of the damaged `file`
/// that was moved aside, and give the time the copy was made; `None` when
/// there is no good copy or it could not be put there, so a new empty
/// database is made.
fn restored_from_backup(file: &Path) -> Option<SystemTime> {
    match backup::restore(file) {
        Ok(restored) => restored,
        Err(error) => {
            log::warn!(
                "the copy of {} was not put back: {error}",
                file.display()
            );
            // A copy that stopped halfway must not be opened as the data.
            if let Err(left) = fs::remove_file(file) {
                log::warn!("{}: {left}", file.display());
            }
            None
        },
    }
}

/// Move the damaged `file`, with its WAL files, to
/// `<file>.broken-<seconds since 1970>` next to it, and return where it is
/// now.
fn move_aside(file: &Path, now: SystemTime) -> Result<PathBuf, StateError> {
    let seconds = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let broken = with_suffix(file, &format!(".broken-{seconds}"));

    rename(file, &broken)?;
    for side in ["-wal", "-shm"] {
        let from = with_suffix(file, side);
        if from.exists() {
            rename(&from, &with_suffix(&broken, side))?;
        }
    }

    Ok(broken)
}

/// `path` with `suffix` after its name, as SQLite names its WAL files.
pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);

    PathBuf::from(name)
}

/// Move `from` to `to`.
fn rename(from: &Path, to: &Path) -> Result<(), StateError> {
    fs::rename(from, to).map_err(|source| StateError::File {
        path: from.to_path_buf(),
        source,
    })
}
