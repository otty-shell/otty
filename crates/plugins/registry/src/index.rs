//! Building `registry.json` from every author file and the releases
//! already made (issue 03 of spec 2026-11-27-plugins-on-trust, "After the
//! merge"). It keeps no state: everything comes from the files. A version
//! whose release is not made yet is left out, so the catalog never names
//! a file that is not there.

use std::collections::BTreeMap;
use std::path::Path;

use crate::entry::{Entry, EntryError, read_entries};
use crate::files::{FileError, read_text, write};
use crate::registry::{
    Registry, RegistryError, RegistryPlugin, RegistryVersion, release_tag,
};
use crate::release_files::{
    CONTRACTS_FILE, ReleaseFilesError, SHA256SUMS_FILE, parse_contracts,
    parse_sha256_sums,
};

/// Why `registry.json` can not be built.
#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    /// An author file can not be read or breaks a rule.
    #[error(transparent)]
    Entry(#[from] EntryError),
    /// A file of a release can not be read.
    #[error(transparent)]
    File(#[from] FileError),
    /// The catalog can not be written as JSON.
    #[error(transparent)]
    Registry(#[from] RegistryError),
    /// `SHA256SUMS` or `CONTRACTS` of a release is broken.
    #[error("the release {tag}: {error}")]
    ReleaseFiles {
        /// The release.
        tag: String,
        /// What is broken.
        error: ReleaseFilesError,
    },
}

/// The catalog of every author file in the folder `plugins`, whose
/// releases are the folders `<id>-v<version>` in `releases`, each holding
/// `SHA256SUMS` and `CONTRACTS`, and whose files are under `download`. A
/// version with no release folder is left out, and so is a plugin with
/// no released version.
pub fn build_index(
    plugins: &Path,
    releases: &Path,
    download: &str,
) -> Result<Registry, IndexError> {
    let entries = read_entries(plugins)?;

    let mut catalog = BTreeMap::new();
    for entry in &entries {
        let versions = released_versions(entry, releases)?;
        if versions.is_empty() {
            continue;
        }
        let plugin = RegistryPlugin::new(
            entry.name(),
            entry.description(),
            &entry.repository().to_string(),
            entry.repository().is_official(),
            versions,
        );
        catalog.insert(entry.id().to_string(), plugin);
    }

    Ok(Registry::new(download, catalog))
}

/// Builds the catalog as [`build_index`] does and writes it as
/// `registry.json` to the file `out`.
pub fn write_index(
    plugins: &Path,
    releases: &Path,
    download: &str,
    out: &Path,
) -> Result<(), IndexError> {
    let registry = build_index(plugins, releases, download)?;
    let text = registry.to_json()?;

    write(out, text.as_bytes())?;

    Ok(())
}

/// The versions of `entry` whose release folder is in `releases`.
fn released_versions(
    entry: &Entry,
    releases: &Path,
) -> Result<Vec<RegistryVersion>, IndexError> {
    let mut versions = Vec::new();

    for version in entry.versions() {
        let tag = release_tag(entry.id(), version.version());
        let folder = releases.join(&tag);
        if !folder.is_dir() {
            continue;
        }
        let broken = |error| IndexError::ReleaseFiles {
            tag: tag.clone(),
            error,
        };

        let sums = read_text(&folder.join(SHA256SUMS_FILE))?;
        let contracts = read_text(&folder.join(CONTRACTS_FILE))?;
        let files = parse_sha256_sums(&sums).map_err(broken)?;
        let contracts = parse_contracts(&contracts).map_err(broken)?;

        let released = RegistryVersion::new(
            version.version(),
            version.commit(),
            contracts,
            files,
        )
        .with_marks(version.yanked(), version.blocked());
        versions.push(released);
    }

    Ok(versions)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use semver::Version;

    use super::*;
    use crate::testing::{COMMIT_A, COMMIT_B, COMMIT_C, TempDir, entry_text};

    const DOWNLOAD: &str = "https://example.com/releases/download";
    const SUM: &str =
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// A registry in `folder`: the example plugin's author file with
    /// `versions` and a release folder for each of `released`.
    fn registry(folder: &Path, versions: &[(&str, &str)], released: &[&str]) {
        let plugins = folder.join("plugins");
        fs::create_dir_all(&plugins).expect("create");
        let text = format!("{}yanked = \"a bug\"\n", entry_text(versions));
        fs::write(plugins.join("example.toml"), text).expect("write");

        for version in released {
            let release =
                folder.join("releases").join(format!("example-v{version}"));
            fs::create_dir_all(&release).expect("create");
            fs::write(
                release.join(SHA256SUMS_FILE),
                format!("{SUM}  example.wasm\n"),
            )
            .expect("write");
            fs::write(release.join(CONTRACTS_FILE), "agents.agent 0.1\n")
                .expect("write");
        }
    }

    fn built(folder: &Path) -> Result<Registry, IndexError> {
        build_index(&folder.join("plugins"), &folder.join("releases"), DOWNLOAD)
    }

    #[test]
    fn released_versions_are_listed_newest_first() {
        let folder = TempDir::new();
        registry(
            folder.path(),
            &[
                ("0.2.0", COMMIT_B),
                ("0.10.0", COMMIT_C),
                ("0.1.0", COMMIT_A),
            ],
            &["0.1.0", "0.2.0", "0.10.0"],
        );

        let registry = built(folder.path()).expect("built");

        let plugin = &registry.plugins()["example"];
        let versions: Vec<String> = plugin
            .versions()
            .iter()
            .map(|version| version.version().to_string())
            .collect();
        assert_eq!(versions, ["0.10.0", "0.2.0", "0.1.0"]);
        assert!(plugin.is_official());
        assert_eq!(plugin.versions()[0].files()["example.wasm"], SUM);
        assert_eq!(plugin.versions()[2].yanked(), Some("a bug"));
        assert_eq!(plugin.versions()[0].commit(), COMMIT_C);
    }

    #[test]
    fn a_version_with_no_release_yet_is_left_out() {
        let folder = TempDir::new();
        registry(
            folder.path(),
            &[("0.1.0", COMMIT_A), ("0.2.0", COMMIT_B)],
            &["0.1.0"],
        );

        let registry = built(folder.path()).expect("built");

        let versions = registry.plugins()["example"].versions();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].version(), &Version::new(0, 1, 0));
    }

    #[test]
    fn a_plugin_with_no_release_yet_is_left_out() {
        let folder = TempDir::new();
        registry(folder.path(), &[("0.1.0", COMMIT_A)], &[]);

        let registry = built(folder.path()).expect("built");

        assert!(registry.plugins().is_empty());
    }

    #[test]
    fn the_same_files_give_the_same_catalog() {
        let folder = TempDir::new();
        registry(folder.path(), &[("0.1.0", COMMIT_A)], &["0.1.0"]);

        let first = built(folder.path())
            .expect("built")
            .to_json()
            .expect("json");
        let second = built(folder.path())
            .expect("built")
            .to_json()
            .expect("json");

        assert_eq!(first, second);
        assert!(first.ends_with("}\n"));
    }

    #[test]
    fn a_release_with_broken_sums_is_refused() {
        let folder = TempDir::new();
        registry(folder.path(), &[("0.1.0", COMMIT_A)], &["0.1.0"]);
        fs::write(
            folder
                .path()
                .join("releases/example-v0.1.0")
                .join(SHA256SUMS_FILE),
            "broken\n",
        )
        .expect("write");

        let error = built(folder.path()).expect_err("refused");

        assert!(
            matches!(&error, IndexError::ReleaseFiles { tag, .. } if tag == "example-v0.1.0"),
            "{error}"
        );
    }
}
