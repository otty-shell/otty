//! Why the files Agents mode keeps could not be read or written, as data:
//! the saved profiles, the config folder of a new profile and the folder of
//! OTTY's own login. `otty-app-agents-io` gives them back with its answers;
//! the feature writes them in the user's language (`failure_text.rs`).
//! The reason the system gave, such as "Permission denied", is kept as it
//! came.

use std::path::PathBuf;

use thiserror::Error;

/// Why the saved profiles could not be read or written.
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
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SavedFileError {
    /// The file or its folder could not be read or written, with the
    /// system's reason.
    #[error("the saved profiles could not be read or written: {0}")]
    Io(String),
    /// The saved profiles are not the layout OTTY writes, or they can
    /// not be written as text, with what the JSON reader said.
    #[error("the saved profiles are not the layout OTTY writes: {0}")]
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
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SaveError {
    /// The config folder of a new profile is there and is no folder.
    #[error("{} is not a folder", .0.display())]
    NotAFolder(PathBuf),
    /// The config folder of a new profile already holds files.
    #[error("the folder {} already has files in it", .0.display())]
    FolderNotEmpty(PathBuf),
    /// The config folder of a new profile could not be created, with the
    /// system's reason.
    #[error("can not create the folder {}: {reason}", path.display())]
    FolderNotCreated {
        /// The folder.
        path: PathBuf,
        /// The system's reason.
        reason: String,
    },
    /// The saved profiles could not be written.
    #[error(transparent)]
    File(#[from] SavedFileError),
    /// The save stopped before it answered.
    #[error("the save stopped")]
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
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OwnFolderError {
    /// The folder could not be made, with the system's reason.
    #[error("could not make the folder {}: {reason}", folder.display())]
    NotMade {
        /// The folder.
        folder: PathBuf,
        /// The system's reason.
        reason: String,
    },
    /// The folder could not be removed, with the system's reason.
    #[error("could not remove the folder {}: {reason}", folder.display())]
    NotRemoved {
        /// The folder.
        folder: PathBuf,
        /// The system's reason.
        reason: String,
    },
    /// The folder is kept: through a link it lies outside the folder of
    /// its plugin.
    #[error("the folder {} leads out of its plugin's own logins", .0.display())]
    LeadsOut(PathBuf),
    /// The folder is kept: the config folder of a profile leads into it.
    #[error("the folder {} is used by a profile", .0.display())]
    UsedByProfile(PathBuf),
    /// The work stopped before it answered.
    #[error("the work on the folder stopped")]
    Stopped,
}
