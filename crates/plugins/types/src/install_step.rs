//! The steps an install, an update or a reload goes through, as the
//! installer reports them while it works (issue 27 of spec
//! 2026-11-23-accounts-apart-from-profiles).

/// Where an install, an update or a reload is.
///
/// From the registry: a [`Downloading`](Self::Downloading) for each file of
/// the version, [`Checking`](Self::Checking),
/// [`Compiling`](Self::Compiling) and
/// [`PuttingInPlace`](Self::PuttingInPlace). From a folder:
/// [`ReadingFolder`](Self::ReadingFolder), `Checking`, `Compiling` and
/// `PuttingInPlace`.
///
/// # Example
///
/// ```
/// use otty_plugin_types::InstallStep;
///
/// let step = InstallStep::Downloading {
///     name: String::from("example.wasm"),
///     received: 1_200_000,
///     total: Some(4_700_000),
/// };
///
/// assert_ne!(step, InstallStep::Compiling);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStep {
    /// A file of a version of the registry is downloaded.
    Downloading {
        /// The file name, such as `example.wasm`.
        name: String,
        /// How many bytes came so far.
        received: u64,
        /// How many bytes the file has, when the server told it.
        total: Option<u64>,
    },
    /// The files of a local folder are read.
    ReadingFolder,
    /// The `.wasm` is checked against the manifest.
    Checking,
    /// The plugin is compiled into the cache.
    Compiling,
    /// The files are put in their folder and the plugin is recorded.
    PuttingInPlace,
}
