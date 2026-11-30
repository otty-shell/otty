//! Why an install, an update or a change of a plugin did not happen, as
//! data Plugins mode writes in the user's language. The English text of
//! each value is for the log.

use std::fmt;

use otty_plugin_manifest::{Contract, ContractVersion, ManifestError, PartRef};

use crate::icon_problem::IconProblem;

/// Why an install, an update, a reload or a change was refused. Plugins
/// mode writes each value in the user's language; the English text of
/// each value is for the log.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstallError {
    /// The pasted text is not a GitHub repository link.
    #[error(
        "`{0}` is not a GitHub repository link such as \
         https://github.com/owner/repository"
    )]
    BadUrl(String),
    /// GitHub refuses more requests without a login for now.
    #[error(
        "GitHub refuses more requests from this computer for now. Try again \
         in an hour."
    )]
    RateLimited,
    /// The repository is private or does not exist.
    #[error("The repository {0} is private or does not exist")]
    RepositoryNotFound(String),
    /// GitHub could not be reached.
    #[error("OTTY could not reach GitHub: {0}")]
    Network(String),
    /// GitHub answered something OTTY does not understand.
    #[error("GitHub answered something unexpected: {0}")]
    UnexpectedAnswer(String),
    /// No release has a semver tag and a manifest.
    #[error("This repository has no release OTTY can install")]
    NoRelease,
    /// The `.wasm` exports a contract version this OTTY does not know:
    /// that of every release, or that of a folder.
    #[error("Needs a newer OTTY ({contract} contract {version})")]
    NeedsNewerOtty {
        /// The contract.
        contract: Contract,
        /// The version the `.wasm` exports, without its patch.
        version: ContractVersion,
    },
    /// The manifest is refused.
    #[error("{0}")]
    Manifest(#[from] ManifestError),
    /// The manifest's version is not the release tag.
    #[error(
        "The release {tag} holds the plugin version {version}; they must be \
         the same"
    )]
    VersionIsNotTag {
        /// The release tag.
        tag: String,
        /// The manifest's version.
        version: String,
    },
    /// A file the manifest names is not in the release or the folder.
    #[error("The plugin has no file `{0}`")]
    MissingFile(String),
    /// A file could not be downloaded.
    #[error("The file `{name}` could not be downloaded: {reason}")]
    Download {
        /// The file name.
        name: String,
        /// Why, in plain words.
        reason: String,
    },
    /// A file is larger than OTTY allows.
    #[error("The file `{name}` is larger than {limit} bytes")]
    TooLarge {
        /// The file name.
        name: String,
        /// The limit in bytes.
        limit: u64,
    },
    /// An icon is refused.
    #[error("The icon `{name}` {problem}")]
    BadIcon {
        /// The icon's file name.
        name: String,
        /// Why it is refused.
        problem: IconProblem,
    },
    /// Another plugin with this id is installed from elsewhere.
    #[error("A plugin `{id}` is already installed from {origin}")]
    IdTaken {
        /// The plugin id.
        id: String,
        /// Where the installed one came from, in words.
        origin: String,
    },
    /// The plugin is already installed from the same place.
    #[error("The plugin `{0}` is already installed")]
    AlreadyInstalled(String),
    /// A release tag OTTY installed before now serves other files.
    #[error(
        "The release {tag} of {name} changed after it was installed. OTTY \
         keeps the installed copy."
    )]
    ReleaseChanged {
        /// The release tag.
        tag: String,
        /// The plugin's name.
        name: String,
    },
    /// A newer copy has another plugin id.
    #[error("The new copy is the plugin `{found}`, not `{expected}`")]
    OtherPlugin {
        /// The id of the installed plugin.
        expected: String,
        /// The id the new copy has.
        found: String,
    },
    /// The `.wasm` does not match the manifest or does not compile, with
    /// why, as the engine in the plugin process said it: the reason
    /// crosses that process, so only its text is kept.
    #[error("{0}")]
    Compile(String),
    /// A file or folder could not be read or written: what OTTY was doing
    /// and the reason the system gave.
    #[error("OTTY could not {doing}: {reason}")]
    Disk {
        /// What OTTY was doing.
        doing: DiskWork,
        /// Why, as the system said it.
        reason: String,
    },
    /// A file the plugin names is something else, such as a folder or a
    /// pipe: it is refused before it is opened.
    #[error("OTTY could not read {0}: it is not a regular file")]
    NotRegularFile(String),
    /// No installed plugin has this id.
    #[error("No plugin `{0}` is installed")]
    NotInstalled(String),
    /// The plugin has no such part.
    #[error("The plugin `{plugin}` has no {part}")]
    NoSuchPart {
        /// The plugin id.
        plugin: String,
        /// The part.
        part: PartRef,
    },
    /// Reload is only for plugins installed from a folder.
    #[error("The plugin `{0}` was not installed from a folder")]
    NotLocal(String),
    /// The work on the plugins stopped before it answered, such as when
    /// its thread panicked or could not start.
    #[error("The work on the plugins stopped before it finished")]
    Stopped,
}

impl InstallError {
    /// A disk error: OTTY was `doing` it when the system answered `error`.
    ///
    /// ```
    /// use otty_plugin_types::{DiskWork, InstallError};
    ///
    /// let error = std::io::Error::other("no space left");
    ///
    /// assert_eq!(
    ///     InstallError::disk(DiskWork::SaveInstalledPlugins, &error).to_string(),
    ///     "OTTY could not save the installed plugins: no space left"
    /// );
    /// ```
    pub fn disk(doing: DiskWork, error: &std::io::Error) -> Self {
        Self::Disk {
            doing,
            reason: error.to_string(),
        }
    }
}

/// What OTTY was doing on the disk when a file or a folder could not be
/// read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskWork {
    /// Reading the installed plugins that OTTY keeps.
    ReadInstalledPlugins,
    /// Saving the installed plugins that OTTY keeps.
    SaveInstalledPlugins,
    /// Reading when the plugins were last checked for updates.
    ReadUpdateCheckTime,
    /// Saving when the plugins were last checked for updates.
    SaveUpdateCheckTime,
    /// Opening the folder of a plugin installed from a folder.
    OpenFolder,
    /// Creating the folder the new files of a plugin are written to.
    CreatePluginFolder,
    /// Writing the files of a plugin.
    WritePluginFiles,
    /// Replacing the folder of a version installed before.
    ReplacePluginFolder,
    /// Moving the new folder of a plugin into its place.
    MovePluginFolder,
    /// Reading the file at this path.
    ReadFile(String),
}

impl fmt::Display for DiskWork {
    /// The work in English, as the log writes it after "OTTY could not".
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadInstalledPlugins => {
                formatter.write_str("read the installed plugins")
            },
            Self::SaveInstalledPlugins => {
                formatter.write_str("save the installed plugins")
            },
            Self::ReadUpdateCheckTime => formatter.write_str(
                "read when the plugins were last checked for updates",
            ),
            Self::SaveUpdateCheckTime => formatter.write_str(
                "save when the plugins were last checked for updates",
            ),
            Self::OpenFolder => formatter.write_str("open the folder"),
            Self::CreatePluginFolder => {
                formatter.write_str("create the plugin folder")
            },
            Self::WritePluginFiles => {
                formatter.write_str("write the plugin files")
            },
            Self::ReplacePluginFolder => {
                formatter.write_str("replace the plugin folder")
            },
            Self::MovePluginFolder => {
                formatter.write_str("move the plugin folder into place")
            },
            Self::ReadFile(path) => write!(formatter, "read {path}"),
        }
    }
}
