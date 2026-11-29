//! Why the files Agents mode keeps could not be read or written, as data:
//! `agents.json`, the config folder of a new profile and the folder of
//! OTTY's own login. `otty-app-agents-io` gives them back with its answers;
//! the feature writes them in the user's language (`failure_text.rs`).
//! The reason the system gave, such as "Permission denied", is kept as it
//! came.

use std::path::PathBuf;

/// Why `agents.json` could not be read or written.
///
/// # Example
///
/// ```
/// use otty_app_agents::SavedFileError;
///
/// let error = SavedFileError::Io(String::from("Permission denied"));
///
/// assert_ne!(
///     error,
///     SavedFileError::Json(String::from("Permission denied"))
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedFileError {
    /// The file or its folder could not be read or written, with the
    /// system's reason.
    Io(String),
    /// The file is not the layout of `agents.json`, or the profiles can
    /// not be written as text, with what the JSON reader said.
    Json(String),
}

/// Why a save of the profiles failed.
///
/// # Example
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_app_agents::SaveError;
///
/// let error = SaveError::FolderNotEmpty(PathBuf::from("/home/user/.claude"));
///
/// assert_ne!(error, SaveError::Stopped);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The config folder of a new profile is there and is no folder.
    NotAFolder(PathBuf),
    /// The config folder of a new profile already holds files.
    FolderNotEmpty(PathBuf),
    /// The config folder of a new profile could not be created, with the
    /// system's reason.
    FolderNotCreated {
        /// The folder.
        path: PathBuf,
        /// The system's reason.
        reason: String,
    },
    /// `agents.json` could not be written.
    File(SavedFileError),
    /// The save stopped before it answered.
    Stopped,
}

/// Why the folder of OTTY's own login could not be made or removed.
///
/// # Example
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_app_agents::OwnFolderError;
///
/// let folder = PathBuf::from("/plugins/example/accounts/6f0c1e2a");
///
/// assert_ne!(
///     OwnFolderError::LeadsOut(folder.clone()),
///     OwnFolderError::UsedByProfile(folder)
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnFolderError {
    /// The folder could not be made, with the system's reason.
    NotMade {
        /// The folder.
        folder: PathBuf,
        /// The system's reason.
        reason: String,
    },
    /// The folder could not be removed, with the system's reason.
    NotRemoved {
        /// The folder.
        folder: PathBuf,
        /// The system's reason.
        reason: String,
    },
    /// The folder is kept: through a link it lies outside the folder of
    /// its plugin.
    LeadsOut(PathBuf),
    /// The folder is kept: the config folder of a profile leads into it.
    UsedByProfile(PathBuf),
    /// The work stopped before it answered.
    Stopped,
}
