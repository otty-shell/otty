//! Why a read or a write of OTTY's state failed.

use std::path::{Path, PathBuf};

use rusqlite::ErrorCode;
use serde::de::DeserializeOwned;
use thiserror::Error;

/// Why opening, reading or writing the state database failed.
///
/// # Example
///
/// ```
/// use otty_app_state::StateError;
///
/// let error = StateError::ReadOnly;
///
/// assert!(format!("{error}").contains("newer OTTY"));
/// ```
#[derive(Debug, Error)]
pub enum StateError {
    /// SQLite refused a query, a write or the file.
    #[error("the state database failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// A schema step could not run.
    #[error("a schema step of the state database failed: {0}")]
    Step(#[from] rusqlite_migration::Error),
    /// SQLite's own check found damage in the file: what it reported.
    #[error("the state database is damaged: {0}")]
    Damaged(String),
    /// The folder or a file next to the database could not be made,
    /// copied, moved or removed.
    #[error("the state file {path:?} failed: {source}")]
    File {
        /// The folder or file.
        path: PathBuf,
        /// Why the system refused.
        source: std::io::Error,
    },
    /// The database was made by a newer OTTY or is open in another one:
    /// this one only reads it.
    #[error(
        "the state database is only read: a newer OTTY made it or another OTTY has it open"
    )]
    ReadOnly,
    /// A saved row holds a value this OTTY can not turn back into its
    /// value, such as a version that is no version.
    #[error("a row of `{table}` can not be read: {detail}")]
    BadRow {
        /// The table of the row.
        table: &'static str,
        /// What is wrong with it.
        detail: String,
    },
    /// A path to save is no UTF-8 text, which a text column needs.
    #[error("the path {0:?} is no UTF-8 text")]
    PathNotText(PathBuf),
    /// A value could not be turned into JSON or read back from it.
    #[error("a value of the state database is no JSON: {0}")]
    Json(#[from] serde_json::Error),
}

impl StateError {
    /// Whether the file is no SQLite database or is damaged, so it is
    /// moved aside and a new one is made.
    pub(crate) fn is_damage(&self) -> bool {
        match self {
            Self::Damaged(_) => true,
            Self::Sqlite(error) => matches!(
                error.sqlite_error_code(),
                Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
            ),
            _ => false,
        }
    }
}

/// The text of `path` for a text column, or [`StateError::PathNotText`].
pub(crate) fn path_text(path: &Path) -> Result<&str, StateError> {
    path.to_str()
        .ok_or_else(|| StateError::PathNotText(path.to_path_buf()))
}

/// The value kept as the JSON `text` in a column of `table`. Text the JSON
/// reader refuses is a [`StateError::BadRow`] that names `table` and
/// `what`: the key of the row or the column, such as `terminal.shell` or
/// `args`.
pub(crate) fn json_column<T: DeserializeOwned>(
    table: &'static str,
    what: &str,
    text: &str,
) -> Result<T, StateError> {
    serde_json::from_str(text)
        .map_err(|error| bad_row(table, format!("{what}: {error}")))
}

/// A [`StateError::BadRow`] of `table`, with what is wrong with the row.
pub(crate) fn bad_row(table: &'static str, detail: String) -> StateError {
    StateError::BadRow { table, detail }
}
