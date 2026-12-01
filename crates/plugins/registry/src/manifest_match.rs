//! The rule that a version's code is the plugin its author file names:
//! at the version's commit, `otty-plugin.toml` has the id of the file, the
//! version of the entry, the repository of the file and an open source
//! licence.

use std::path::Path;

use otty_plugin_manifest::{MANIFEST_FILE, Manifest, ManifestError};
use otty_plugin_types::{MAX_MANIFEST_BYTES, RepositoryUrl};
use semver::Version;

use crate::entry::{Entry, EntryError};
use crate::files::{FileError, read_limited};
use crate::license::is_open_source_license;

/// Why the manifest at a version's commit does not fit its author file,
/// in plain words for the pull request.
#[derive(Debug, thiserror::Error)]
pub enum ManifestMatchError {
    /// The version is not in the author file.
    #[error(transparent)]
    Entry(#[from] EntryError),
    /// The manifest could not be read.
    #[error(transparent)]
    File(#[from] FileError),
    /// The manifest is refused by OTTY's own rules.
    #[error("{MANIFEST_FILE}: {0}")]
    Manifest(#[from] ManifestError),
    /// The manifest names another plugin.
    #[error(
        "{MANIFEST_FILE} has the id `{manifest}`, the file is {entry}.toml"
    )]
    Id {
        /// The id of the manifest.
        manifest: String,
        /// The id of the author file.
        entry: String,
    },
    /// The manifest has another version.
    #[error("{MANIFEST_FILE} has the version {manifest}, the entry is {entry}")]
    Version {
        /// The version of the manifest.
        manifest: Version,
        /// The version of the entry.
        entry: Version,
    },
    /// The manifest names another repository, or none.
    #[error(
        "{MANIFEST_FILE} has the repository `{manifest}`, the file names \
         {entry}"
    )]
    Repository {
        /// The repository of the manifest, empty when it names none.
        manifest: String,
        /// The repository of the author file.
        entry: String,
    },
    /// The licence is not open source, or not given.
    #[error(
        "{MANIFEST_FILE} has the licence `{0}`, which is not an SPDX \
         expression of open source licences such as `MIT OR Apache-2.0`"
    )]
    License(String),
}

/// Checks the manifest of the plugin folder `source`, the code of the
/// version `version` of `entry` at its commit, and gives it.
pub fn check_manifest(
    entry: &Entry,
    version: &str,
    source: &Path,
) -> Result<Manifest, ManifestMatchError> {
    let path = source.join(MANIFEST_FILE);
    let bytes = read_limited(&path, MAX_MANIFEST_BYTES)?;

    check_manifest_bytes(entry, version, &bytes)
}

/// Checks the manifest in `bytes` against the version `version` of
/// `entry`, and gives it.
pub(crate) fn check_manifest_bytes(
    entry: &Entry,
    version: &str,
    bytes: &[u8],
) -> Result<Manifest, ManifestMatchError> {
    let entry_version = entry.version(version)?;
    let manifest = Manifest::parse_bytes(bytes)?;
    let plugin = manifest.plugin();

    if plugin.id() != entry.id() {
        return Err(ManifestMatchError::Id {
            manifest: plugin.id().to_string(),
            entry: entry.id().to_string(),
        });
    }
    if plugin.version().semver() != entry_version.version() {
        return Err(ManifestMatchError::Version {
            manifest: plugin.version().semver().clone(),
            entry: entry_version.version().clone(),
        });
    }
    let repository = plugin.repository().unwrap_or_default();
    let same_repository = RepositoryUrl::parse(repository)
        .is_some_and(|repository| &repository == entry.repository());
    if !same_repository {
        return Err(ManifestMatchError::Repository {
            manifest: repository.to_string(),
            entry: entry.repository().to_string(),
        });
    }
    let license = plugin.license().unwrap_or_default();
    if !is_open_source_license(license) {
        return Err(ManifestMatchError::License(license.to_string()));
    }

    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        COMMIT_A, EXAMPLE_VERSION, TempDir, entry, example_folder, source_with,
    };

    fn example_entry() -> Entry {
        entry(&[(EXAMPLE_VERSION, COMMIT_A)])
    }

    fn checked_with(
        from: &str,
        to: &str,
    ) -> Result<Manifest, ManifestMatchError> {
        let folder = TempDir::new();
        let source = source_with(folder.path(), from, to);

        check_manifest(&example_entry(), EXAMPLE_VERSION, &source)
    }

    #[test]
    fn a_manifest_that_fits_its_entry_is_kept() {
        let manifest = check_manifest(
            &example_entry(),
            EXAMPLE_VERSION,
            &example_folder(),
        )
        .expect("fits");

        assert_eq!(manifest.plugin().id(), "example");
    }

    #[test]
    fn the_id_is_the_file_name() {
        let error = checked_with("id = \"example\"", "id = \"other\"")
            .expect_err("refused");

        assert!(matches!(error, ManifestMatchError::Id { .. }), "{error}");
    }

    #[test]
    fn the_version_is_the_entry() {
        let error = checked_with(
            &format!("version = \"{EXAMPLE_VERSION}\""),
            "version = \"0.1.12\"",
        )
        .expect_err("refused");

        assert!(
            matches!(error, ManifestMatchError::Version { .. }),
            "{error}"
        );
    }

    #[test]
    fn the_repository_is_the_entry() {
        let error = checked_with(
            "https://github.com/otty-shell/otty-plugin-example",
            "https://github.com/someone/otty-plugin-example",
        )
        .expect_err("refused");

        assert!(
            matches!(error, ManifestMatchError::Repository { .. }),
            "{error}"
        );
    }

    #[test]
    fn the_license_is_open_source() {
        let error = checked_with(
            "license = \"Apache-2.0\"",
            "license = \"Proprietary\"",
        )
        .expect_err("refused");
        let missing = checked_with("license = \"Apache-2.0\"\n", "")
            .expect_err("refused");

        assert!(
            matches!(&error, ManifestMatchError::License(license) if license == "Proprietary"),
            "{error}"
        );
        assert!(
            matches!(&missing, ManifestMatchError::License(license) if license.is_empty()),
            "{missing}"
        );
    }

    #[test]
    fn a_version_not_in_the_entry_is_refused() {
        let error =
            check_manifest(&example_entry(), "9.9.9", &example_folder())
                .expect_err("refused");

        assert!(
            matches!(
                error,
                ManifestMatchError::Entry(EntryError::UnknownVersion { .. })
            ),
            "{error}"
        );
    }
}
