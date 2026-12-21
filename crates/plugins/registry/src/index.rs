//! Building `registry.json` from every author file and the releases
//! already made (issue 03 of spec 2026-11-27-plugins-on-trust, "After the
//! merge"). It keeps no state: everything comes from the files. A version
//! whose release is not made yet is left out, so the catalog never names
//! a file that is not there. The icon of each version is read from the
//! manifest its release keeps, by the rule OTTY shows an installed plugin
//! by: the icon of its first part. A release whose `CONTRACTS` names a
//! version of the old form `0.<minor>`, such as `agents.agent 0.1`
//! of a release made before v1, is left out too, with why, and the rest
//! of the catalog is built: OTTY could not install it. Any other line of
//! `CONTRACTS` that is not read refuses the build.

use std::collections::BTreeMap;
use std::path::Path;

use otty_plugin_manifest::{
    Contract, ContractVersion, MANIFEST_FILE, Manifest, ManifestError,
};
use otty_plugin_types::MAX_MANIFEST_BYTES;

use crate::entry::{Entry, EntryError, read_entries};
use crate::files::{FileError, read_limited, read_text, write};
use crate::registry::{
    Registry, RegistryError, RegistryPlugin, RegistryVersion, release_tag,
};
use crate::release_files::{
    CONTRACTS_FILE, ReleaseFilesError, SHA256SUMS_FILE, parse_contracts,
    parse_sha256_sums, sha256_hex,
};

/// The catalog built, and the releases left out of it with why. A plugin
/// whose only release is left out is not in the catalog.
///
/// ```
/// use std::fs;
///
/// use otty_plugin_registry::{ReleaseFilesError, build_index};
///
/// let folder = std::env::temp_dir()
///     .join(format!("otty-left-out-example-{}", std::process::id()));
/// let plugins = folder.join("plugins");
/// let release = folder.join("releases").join("example-v0.1.0");
/// fs::create_dir_all(&plugins).expect("a folder");
/// fs::create_dir_all(&release).expect("a folder");
/// fs::write(
///     plugins.join("example.toml"),
///     "name = \"Example\"\ndescription = \"A made-up plugin.\"\n\
///      repository = \"https://github.com/someone/example\"\n\n\
///      [[versions]]\nversion = \"0.1.0\"\n\
///      commit = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n",
/// )
/// .expect("the author file");
/// fs::write(release.join("SHA256SUMS"), "").expect("the sums");
/// fs::write(release.join("CONTRACTS"), "agents.agent 0.1\n")
///     .expect("the contracts");
///
/// let built =
///     build_index(&plugins, &folder.join("releases"), "https://example.com")
///         .expect("the catalog is built");
///
/// assert!(built.registry().plugins().is_empty());
/// let left_out = &built.left_out()[0];
/// assert_eq!(left_out.tag(), "example-v0.1.0");
/// assert_eq!(
///     left_out.error(),
///     &ReleaseFilesError::BadContractLine("agents.agent 0.1".to_string())
/// );
/// # fs::remove_dir_all(&folder).expect("removed");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltIndex {
    registry: Registry,
    left_out: Vec<LeftOutRelease>,
}

impl BuiltIndex {
    /// The catalog.
    ///
    /// ```
    /// use otty_plugin_registry::build_index;
    ///
    /// let folder = std::env::temp_dir().join("otty-build-index-example");
    /// let plugins = folder.join("plugins");
    /// std::fs::create_dir_all(&plugins).expect("a folder");
    ///
    /// let built =
    ///     build_index(&plugins, &folder.join("releases"), "https://example.com")
    ///         .expect("the catalog is built");
    ///
    /// assert!(built.registry().plugins().is_empty());
    /// assert!(built.left_out().is_empty());
    /// ```
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The releases left out because their `CONTRACTS` is not read, in
    /// the order of the author files and their versions.
    ///
    /// ```no_run
    /// use std::path::Path;
    ///
    /// use otty_plugin_registry::build_index;
    ///
    /// let built = build_index(
    ///     Path::new("plugins"),
    ///     Path::new("releases"),
    ///     "https://example.com/releases/download",
    /// )
    /// .expect("the catalog is built");
    ///
    /// println!("{} plugins", built.registry().plugins().len());
    /// for release in built.left_out() {
    ///     eprintln!("{}: {}", release.tag(), release.error());
    /// }
    /// ```
    pub fn left_out(&self) -> &[LeftOutRelease] {
        &self.left_out
    }
}

/// A release left out of the catalog: its `CONTRACTS` names a version of
/// the old form `0.<minor>`, such as `agents.agent 0.1` of a release
/// made before v1. Its text is the warning the registry's tool prints.
///
/// ```
/// use std::fs;
///
/// use otty_plugin_registry::{ReleaseFilesError, build_index};
///
/// let folder = std::env::temp_dir().join(format!(
///     "otty-left-out-release-example-{}",
///     std::process::id()
/// ));
/// let plugins = folder.join("plugins");
/// let release = folder.join("releases").join("example-v0.1.0");
/// fs::create_dir_all(&plugins).expect("a folder");
/// fs::create_dir_all(&release).expect("a folder");
/// fs::write(
///     plugins.join("example.toml"),
///     "name = \"Example\"\ndescription = \"A made-up plugin.\"\n\
///      repository = \"https://github.com/someone/example\"\n\n\
///      [[versions]]\nversion = \"0.1.0\"\n\
///      commit = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n",
/// )
/// .expect("the author file");
/// fs::write(release.join("SHA256SUMS"), "").expect("the sums");
/// fs::write(release.join("CONTRACTS"), "agents.agent 0.1\n")
///     .expect("the contracts");
///
/// let built =
///     build_index(&plugins, &folder.join("releases"), "https://example.com")
///         .expect("the catalog is built");
///
/// assert!(built.registry().plugins().is_empty());
/// let left_out = &built.left_out()[0];
/// assert_eq!(left_out.tag(), "example-v0.1.0");
/// assert!(
///     left_out
///         .to_string()
///         .starts_with("the release example-v0.1.0 is left out")
/// );
/// assert_eq!(
///     left_out.error(),
///     &ReleaseFilesError::BadContractLine("agents.agent 0.1".to_string())
/// );
/// # fs::remove_dir_all(&folder).expect("removed");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the release {tag} is left out: {error}")]
pub struct LeftOutRelease {
    tag: String,
    error: ReleaseFilesError,
}

impl LeftOutRelease {
    /// The release, such as `anthropic-v0.1.0`.
    ///
    /// ```no_run
    /// use std::path::Path;
    ///
    /// use otty_plugin_registry::build_index;
    ///
    /// let built = build_index(
    ///     Path::new("plugins"),
    ///     Path::new("releases"),
    ///     "https://example.com/releases/download",
    /// )
    /// .expect("the catalog is built");
    ///
    /// println!("{} plugins", built.registry().plugins().len());
    /// for release in built.left_out() {
    ///     eprintln!("{}: {}", release.tag(), release.error());
    /// }
    /// ```
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// Why its `CONTRACTS` is not read: a line of the old form, such as
    /// `agents.agent 0.1`.
    ///
    /// ```no_run
    /// use std::path::Path;
    ///
    /// use otty_plugin_registry::build_index;
    ///
    /// let built = build_index(
    ///     Path::new("plugins"),
    ///     Path::new("releases"),
    ///     "https://example.com/releases/download",
    /// )
    /// .expect("the catalog is built");
    ///
    /// println!("{} plugins", built.registry().plugins().len());
    /// for release in built.left_out() {
    ///     eprintln!("{}: {}", release.tag(), release.error());
    /// }
    /// ```
    pub fn error(&self) -> &ReleaseFilesError {
        &self.error
    }
}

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
    /// The manifest of a release is not the one its `SHA256SUMS` lists.
    #[error(
        "the release {tag}: {MANIFEST_FILE} is not the one {SHA256SUMS_FILE} lists"
    )]
    ManifestNotReleased {
        /// The release.
        tag: String,
    },
    /// The manifest of a release can not be read as a manifest.
    #[error("the release {tag}: {error}")]
    Manifest {
        /// The release.
        tag: String,
        /// Why it can not be read.
        error: ManifestError,
    },
}

/// The catalog of every author file in the folder `plugins`, whose
/// releases are the folders `<id>-v<version>` in `releases`, each holding
/// `SHA256SUMS`, `CONTRACTS` and the manifest, and whose files are under
/// `download`. A version with no release folder is left out, and so is a
/// plugin with no released version; a release folder with no manifest is
/// refused. A release whose `CONTRACTS` names a version of the old form
/// `0.<minor>` is left out and named in [`BuiltIndex::left_out`];
/// any other broken line refuses the build.
pub fn build_index(
    plugins: &Path,
    releases: &Path,
    download: &str,
) -> Result<BuiltIndex, IndexError> {
    let entries = read_entries(plugins)?;

    let mut catalog = BTreeMap::new();
    let mut left_out = Vec::new();
    for entry in &entries {
        let versions = released_versions(entry, releases, &mut left_out)?;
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

    Ok(BuiltIndex {
        registry: Registry::new(download, catalog),
        left_out,
    })
}

/// Builds the catalog as [`build_index`] does and writes it as
/// `registry.json` to the file `out`. Gives the releases left out.
pub fn write_index(
    plugins: &Path,
    releases: &Path,
    download: &str,
    out: &Path,
) -> Result<Vec<LeftOutRelease>, IndexError> {
    let built = build_index(plugins, releases, download)?;
    let text = built.registry.to_json()?;

    write(out, text.as_bytes())?;

    Ok(built.left_out)
}

/// The versions of `entry` whose release folder is in `releases`; a
/// release whose `CONTRACTS` names a version of the old form goes to
/// `left_out` instead.
fn released_versions(
    entry: &Entry,
    releases: &Path,
    left_out: &mut Vec<LeftOutRelease>,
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
        let contracts = match parse_contracts(&contracts) {
            Ok(contracts) => contracts,
            Err(ReleaseFilesError::BadContractLine(line))
                if is_old_contract_line(&line) =>
            {
                let error = ReleaseFilesError::BadContractLine(line);
                left_out.push(LeftOutRelease { tag, error });
                continue;
            },
            Err(error) => return Err(broken(error)),
        };
        let manifest = released_manifest(&folder, &tag, &files)?;

        let released = RegistryVersion::new(
            version.version(),
            version.commit(),
            contracts,
            files,
        )
        .with_icon(manifest.icon())
        .with_marks(version.yanked(), version.blocked());
        versions.push(released);
    }

    Ok(versions)
}

/// Whether `line` of `CONTRACTS` names a contract this tool knows at a
/// version of the old form `0.<minor>`, such as `agents.agent 0.1`
/// of a release made before v1. Any other line that is not read is a
/// mistake, which refuses the build.
fn is_old_contract_line(line: &str) -> bool {
    let Some((key, version)) = line.split_once(' ') else {
        return false;
    };
    let is_contract = Contract::ALL.iter().any(|known| known.key() == key);

    is_contract && ContractVersion::is_old_form(version)
}

/// The manifest kept in the release folder `folder` of the release `tag`,
/// which must be the one `files`, its `SHA256SUMS`, lists.
fn released_manifest(
    folder: &Path,
    tag: &str,
    files: &BTreeMap<String, String>,
) -> Result<Manifest, IndexError> {
    let bytes = read_limited(&folder.join(MANIFEST_FILE), MAX_MANIFEST_BYTES)?;

    let listed = files.get(MANIFEST_FILE);
    if listed.map(String::as_str) != Some(sha256_hex(&bytes).as_str()) {
        return Err(IndexError::ManifestNotReleased {
            tag: tag.to_string(),
        });
    }

    Manifest::parse_bytes(&bytes).map_err(|error| IndexError::Manifest {
        tag: tag.to_string(),
        error,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use semver::Version;

    use super::*;
    use crate::testing::{
        COMMIT_A, COMMIT_B, COMMIT_C, EXAMPLE_VERSION, TempDir, entry_text,
        example_folder,
    };

    const DOWNLOAD: &str = "https://example.com/releases/download";
    const SUM: &str =
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// A registry in `folder`: the example plugin's author file with
    /// `versions` and a release folder for each of `released`, holding the
    /// example manifest of that version, its `.wasm` and its icons as
    /// `SHA256SUMS` lists them, and `CONTRACTS`.
    fn registry(folder: &Path, versions: &[(&str, &str)], released: &[&str]) {
        let plugins = folder.join("plugins");
        fs::create_dir_all(&plugins).expect("create");
        let text = format!("{}yanked = \"a bug\"\n", entry_text(versions));
        fs::write(plugins.join("example.toml"), text).expect("write");

        for version in released {
            let release = release_folder(folder, version);
            fs::create_dir_all(&release).expect("create");
            let manifest = manifest_of(version);
            fs::write(release.join(MANIFEST_FILE), &manifest).expect("write");
            write_sums(
                &release,
                &manifest,
                &["example.wasm", "example-agent.svg", "example-cloud.svg"],
            );
            fs::write(release.join(CONTRACTS_FILE), "agents.agent v1\n")
                .expect("write");
        }
    }

    /// The release folder of the version `version` in `folder`.
    fn release_folder(folder: &Path, version: &str) -> PathBuf {
        folder.join("releases").join(format!("example-v{version}"))
    }

    /// The example plugin's manifest with the version `version`.
    fn manifest_of(version: &str) -> String {
        let manifest = fs::read_to_string(example_folder().join(MANIFEST_FILE))
            .expect("the example manifest");

        manifest.replacen(
            &format!("version = \"{EXAMPLE_VERSION}\""),
            &format!("version = \"{version}\""),
            1,
        )
    }

    /// Writes `SHA256SUMS` in `release`: the hash of `manifest` and
    /// [`SUM`] for each of `others`.
    fn write_sums(release: &Path, manifest: &str, others: &[&str]) {
        let mut sums =
            format!("{}  {MANIFEST_FILE}\n", sha256_hex(manifest.as_bytes()));
        for name in others {
            sums.push_str(&format!("{SUM}  {name}\n"));
        }

        fs::write(release.join(SHA256SUMS_FILE), sums).expect("write");
    }

    fn built(folder: &Path) -> Result<Registry, IndexError> {
        build_index(&folder.join("plugins"), &folder.join("releases"), DOWNLOAD)
            .map(|built| built.registry().clone())
    }

    /// The review of PR #147: a release whose `CONTRACTS` this tool does
    /// not read, such as one written before v1, is left out with why, and
    /// the rest of the catalog is built.
    #[test]
    fn a_release_of_an_old_contracts_file_is_left_out_with_why() {
        let folder = TempDir::new();
        registry(
            folder.path(),
            &[("0.2.0", COMMIT_B), ("0.1.0", COMMIT_A)],
            &["0.1.0", "0.2.0"],
        );
        fs::write(
            release_folder(folder.path(), "0.1.0").join(CONTRACTS_FILE),
            "agents.agent 0.1\n",
        )
        .expect("write");

        let built = build_index(
            &folder.path().join("plugins"),
            &folder.path().join("releases"),
            DOWNLOAD,
        )
        .expect("built");

        let versions: Vec<String> = built.registry().plugins()["example"]
            .versions()
            .iter()
            .map(|version| version.version().to_string())
            .collect();
        assert_eq!(versions, ["0.2.0"]);
        assert_eq!(built.left_out().len(), 1);
        assert_eq!(built.left_out()[0].tag(), "example-v0.1.0");
        assert_eq!(
            built.left_out()[0].to_string(),
            "the release example-v0.1.0 is left out: CONTRACTS has a line \
             that is not `<contract> <version>`, such as `agents.agent v1`: \
             agents.agent 0.1"
        );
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

    /// Each version names the icon of the first part of the manifest kept
    /// in its release folder, the rule OTTY shows an installed plugin by.
    #[test]
    fn a_version_names_the_icon_of_its_first_part() {
        let folder = TempDir::new();
        registry(folder.path(), &[("0.1.0", COMMIT_A)], &["0.1.0"]);

        let registry = built(folder.path()).expect("built");

        let version = &registry.plugins()["example"].versions()[0];
        assert_eq!(version.icon(), Some("example-agent.svg"));
        assert!(
            registry
                .to_json()
                .expect("json")
                .contains("\"icon\": \"example-agent.svg\"")
        );
    }

    /// An icon the release does not hold is not named: the catalog never
    /// names a file that is not there.
    #[test]
    fn an_icon_the_release_does_not_hold_is_not_named() {
        let folder = TempDir::new();
        registry(folder.path(), &[("0.1.0", COMMIT_A)], &["0.1.0"]);
        write_sums(
            &release_folder(folder.path(), "0.1.0"),
            &manifest_of("0.1.0"),
            &["example.wasm", "example-cloud.svg"],
        );

        let registry = built(folder.path()).expect("built");

        let version = &registry.plugins()["example"].versions()[0];
        assert_eq!(version.icon(), None);
        assert!(!registry.to_json().expect("json").contains("\"icon\""));
    }

    /// A release folder with no manifest is a mistake of the workflow that
    /// downloads the releases: it shows, and no catalog is built.
    #[test]
    fn a_release_with_no_manifest_is_refused() {
        let folder = TempDir::new();
        registry(folder.path(), &[("0.1.0", COMMIT_A)], &["0.1.0"]);
        fs::remove_file(
            release_folder(folder.path(), "0.1.0").join(MANIFEST_FILE),
        )
        .expect("removed");

        let error = built(folder.path()).expect_err("refused");

        assert!(
            matches!(&error, IndexError::File(FileError::Read { path, .. }) if path.ends_with(MANIFEST_FILE)),
            "{error}"
        );
    }

    /// The manifest of a release folder must be the one its `SHA256SUMS`
    /// lists, and must be read as a manifest.
    #[test]
    fn a_manifest_that_is_not_the_released_one_is_refused() {
        let folder = TempDir::new();
        registry(folder.path(), &[("0.1.0", COMMIT_A)], &["0.1.0"]);
        let release = release_folder(folder.path(), "0.1.0");
        fs::write(release.join(MANIFEST_FILE), manifest_of("0.2.0"))
            .expect("write");
        let other = built(folder.path()).expect_err("refused");
        write_sums(&release, "[plugin]", &["example.wasm"]);
        fs::write(release.join(MANIFEST_FILE), "[plugin]").expect("write");
        let broken = built(folder.path()).expect_err("refused");

        assert!(
            matches!(&other, IndexError::ManifestNotReleased { tag } if tag == "example-v0.1.0"),
            "{other}"
        );
        assert!(
            matches!(&broken, IndexError::Manifest { tag, .. } if tag == "example-v0.1.0"),
            "{broken}"
        );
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

    /// The review of PR #147: only a release of the old form is left out;
    /// any other line that is not read, such as two spaces or a contract
    /// with no such name, still refuses the build.
    #[test]
    fn a_broken_contracts_line_of_another_kind_is_refused() {
        for line in [
            "agents.agent  v1",
            "agent v1",
            "agents.other 0.1",
            "agents.agent 2.0",
        ] {
            let folder = TempDir::new();
            registry(folder.path(), &[("0.1.0", COMMIT_A)], &["0.1.0"]);
            fs::write(
                release_folder(folder.path(), "0.1.0").join(CONTRACTS_FILE),
                format!("{line}\n"),
            )
            .expect("write");

            let error = built(folder.path()).expect_err(line);

            assert!(
                matches!(
                    &error,
                    IndexError::ReleaseFiles {
                        tag,
                        error: ReleaseFilesError::BadContractLine(bad),
                    } if tag == "example-v0.1.0" && bad == line
                ),
                "{line}: {error}"
            );
        }
    }

    #[test]
    fn a_release_with_broken_sums_is_refused() {
        let folder = TempDir::new();
        registry(folder.path(), &[("0.1.0", COMMIT_A)], &["0.1.0"]);
        fs::write(
            release_folder(folder.path(), "0.1.0").join(SHA256SUMS_FILE),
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
