//! The author file of one plugin, `plugins/<id>.toml`: its name, its
//! repository and every allowed version with the commit it is built from
//! (issue 03 of spec 2026-11-27-plugins-on-trust). The author writes no
//! hashes and no contracts: the registry's build reads them from the
//! files.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use otty_plugin_manifest::is_valid_id;
use otty_plugin_types::RepositoryUrl;
use semver::Version;
use serde::Deserialize;

use crate::files::{FileError, read_text};

/// The extension of an author file.
const ENTRY_EXTENSION: &str = "toml";

/// One plugin of the registry, as its author file `plugins/<id>.toml`
/// lists it. Every rule of one file holds: the id, the repository, each
/// commit and each version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    id: String,
    name: String,
    description: String,
    repository: RepositoryUrl,
    versions: Vec<EntryVersion>,
}

impl Entry {
    /// The plugin id: the name of the file without `.toml`.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The name the catalog shows.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The description the catalog shows.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The GitHub repository every version is built from.
    pub fn repository(&self) -> &RepositoryUrl {
        &self.repository
    }

    /// The versions in the order the file lists them.
    pub fn versions(&self) -> &[EntryVersion] {
        &self.versions
    }

    /// The version written as `text`, such as `0.2.1`.
    pub fn version(&self, text: &str) -> Result<&EntryVersion, EntryError> {
        self.versions
            .iter()
            .find(|entry| entry.version.to_string() == text)
            .ok_or_else(|| EntryError::UnknownVersion {
                id: self.id.clone(),
                version: text.to_string(),
            })
    }

    /// The newest listed version older than `version`: the code a reviewer
    /// compares `version` with. `None` for the first version.
    pub fn previous_of(&self, version: &Version) -> Option<&EntryVersion> {
        self.versions
            .iter()
            .filter(|listed| listed.version() < version)
            .max_by(|left, right| left.version().cmp(right.version()))
    }

    /// The author file at `path`, whose file name is the plugin id.
    pub fn read(path: &Path) -> Result<Self, EntryError> {
        let is_entry = path
            .extension()
            .is_some_and(|extension| extension == ENTRY_EXTENSION);
        let id = path.file_stem().and_then(|stem| stem.to_str());
        let Some(id) = id.filter(|_| is_entry) else {
            return Err(EntryError::NotEntryFile(path.display().to_string()));
        };

        Self::read_as(id, path)
    }

    /// The author file of the plugin `id` at `path`, whatever its name,
    /// such as the file on `main` saved for a check.
    pub fn read_as(id: &str, path: &Path) -> Result<Self, EntryError> {
        let text = read_text(path)?;

        Self::parse(id, &text)
    }

    /// The author file of the plugin `id` with the text `text`.
    ///
    /// ```
    /// use otty_plugin_registry::Entry;
    ///
    /// let entry = Entry::parse(
    ///     "anthropic",
    ///     r#"
    /// name = "Anthropic"
    /// description = "Claude Code and Anthropic accounts in OTTY."
    /// repository = "https://github.com/otty-shell/anthropic-plugin"
    ///
    /// [[versions]]
    /// version = "0.2.1"
    /// commit = "9f1c0000000000000000000000000000000000aa"
    /// "#,
    /// )
    /// .expect("a valid file");
    ///
    /// assert!(entry.repository().is_official());
    /// assert_eq!(entry.versions().len(), 1);
    /// ```
    pub fn parse(id: &str, text: &str) -> Result<Self, EntryError> {
        if !is_valid_id(id) {
            return Err(EntryError::BadId(id.to_string()));
        }
        let raw: RawEntry = toml::from_str(text)
            .map_err(|error| EntryError::Shape(error.message().to_string()))?;

        if raw.name.trim().is_empty() {
            return Err(EntryError::Empty("name"));
        }
        if raw.description.trim().is_empty() {
            return Err(EntryError::Empty("description"));
        }
        let repository = checked_repository(&raw.repository)?;
        if raw.versions.is_empty() {
            return Err(EntryError::NoVersions);
        }
        let mut versions = Vec::with_capacity(raw.versions.len());
        let mut seen = BTreeSet::new();
        for raw_version in raw.versions {
            let version = EntryVersion::of_raw(raw_version)?;
            if !seen.insert(version.version.clone()) {
                return Err(EntryError::DuplicateVersion(version.version));
            }
            versions.push(version);
        }

        Ok(Self {
            id: id.to_string(),
            name: raw.name,
            description: raw.description,
            repository,
            versions,
        })
    }
}

/// One allowed version of a plugin and the commit it is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryVersion {
    version: Version,
    commit: String,
    yanked: Option<String>,
    blocked: Option<String>,
}

impl EntryVersion {
    /// The plugin version, semver with no pre-release.
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The full 40-character commit in the plugin's repository.
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// Why the version has a bug and OTTY does not install it.
    pub fn yanked(&self) -> Option<&str> {
        self.yanked.as_deref()
    }

    /// Why the version is harmful and OTTY stops loading it.
    pub fn blocked(&self) -> Option<&str> {
        self.blocked.as_deref()
    }

    fn of_raw(raw: RawVersion) -> Result<Self, EntryError> {
        let version = Version::parse(&raw.version)
            .ok()
            .filter(|version| {
                version.pre.is_empty() && version.build.is_empty()
            })
            .ok_or_else(|| EntryError::BadVersion(raw.version.clone()))?;
        if !is_full_commit(&raw.commit) {
            return Err(EntryError::BadCommit {
                version,
                commit: raw.commit,
            });
        }
        let reasons = [raw.yanked.as_deref(), raw.blocked.as_deref()];
        if reasons
            .into_iter()
            .flatten()
            .any(|reason| reason.trim().is_empty())
        {
            return Err(EntryError::EmptyReason(version));
        }
        if raw.yanked.is_some() && raw.blocked.is_some() {
            return Err(EntryError::YankedAndBlocked(version));
        }

        Ok(Self {
            version,
            commit: raw.commit,
            yanked: raw.yanked,
            blocked: raw.blocked,
        })
    }
}

/// Why an author file is refused, in plain words for the pull request.
#[derive(Debug, thiserror::Error)]
pub enum EntryError {
    /// The file could not be read.
    #[error(transparent)]
    File(#[from] FileError),
    /// The path is not a `<id>.toml` file.
    #[error("{0} is not a plugins/<id>.toml file")]
    NotEntryFile(String),
    /// The file name is not a valid plugin id.
    #[error(
        "`{0}` is not a valid plugin id: use lowercase letters, digits and \
         dashes"
    )]
    BadId(String),
    /// The file is not TOML, or not the shape of an author file.
    #[error("the file can not be read: {0}")]
    Shape(String),
    /// A field that must say something is empty.
    #[error("`{0}` is empty")]
    Empty(&'static str),
    /// The repository is not `https://github.com/<owner>/<repo>`.
    #[error(
        "the repository `{0}` is not written as https://github.com/<owner>/<repo>"
    )]
    BadRepository(String),
    /// The file lists no version.
    #[error("the file lists no version")]
    NoVersions,
    /// A version is not semver, or has a pre-release or build part.
    #[error(
        "the version `{0}` is not a semver version with no pre-release, \
         such as 1.2.0"
    )]
    BadVersion(String),
    /// Two entries have one version.
    #[error("the version {0} is listed twice")]
    DuplicateVersion(Version),
    /// A commit is not 40 lowercase hex characters.
    #[error(
        "the commit `{commit}` of {version} is not a full commit of 40 \
         lowercase hex characters"
    )]
    BadCommit {
        /// The version.
        version: Version,
        /// The commit as written.
        commit: String,
    },
    /// `yanked` or `blocked` gives no reason.
    #[error("the version {0} is yanked or blocked with no reason")]
    EmptyReason(Version),
    /// A version is both yanked and blocked.
    #[error("the version {0} is both yanked and blocked")]
    YankedAndBlocked(Version),
    /// The plugin has no such version.
    #[error("the plugin `{id}` has no version {version}")]
    UnknownVersion {
        /// The plugin.
        id: String,
        /// The version as asked for.
        version: String,
    },
}

/// The author file as `toml` reads it. A field it does not know, such as a
/// mistyped `yankd`, is refused.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    name: String,
    description: String,
    repository: String,
    #[serde(default)]
    versions: Vec<RawVersion>,
}

/// One `[[versions]]` as `toml` reads it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawVersion {
    version: String,
    commit: String,
    yanked: Option<String>,
    blocked: Option<String>,
}

/// Every author file in the folder `folder`, ordered by id. Files that do
/// not end in `.toml` are left out.
pub fn read_entries(folder: &Path) -> Result<Vec<Entry>, EntryError> {
    let not_read = |source| FileError::Read {
        path: folder.to_path_buf(),
        source,
    };

    let mut paths = Vec::new();
    for item in fs::read_dir(folder).map_err(not_read)? {
        let path = item.map_err(not_read)?.path();
        let is_entry = path
            .extension()
            .is_some_and(|extension| extension == ENTRY_EXTENSION);
        if is_entry && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();

    paths.iter().map(|path| Entry::read(path)).collect()
}

/// The repository `text`, written exactly as
/// `https://github.com/<owner>/<repo>`.
fn checked_repository(text: &str) -> Result<RepositoryUrl, EntryError> {
    let bad = || EntryError::BadRepository(text.to_string());

    let repository = RepositoryUrl::parse(text).map_err(|_| bad())?;
    if repository.to_string() != text {
        return Err(bad());
    }

    Ok(repository)
}

/// Whether `commit` is a full commit: 40 lowercase hex characters.
fn is_full_commit(commit: &str) -> bool {
    commit.len() == 40
        && commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{COMMIT_A, TempDir, entry_text};

    fn parsed(id: &str, text: &str) -> Result<Entry, EntryError> {
        Entry::parse(id, text)
    }

    #[test]
    fn a_valid_file_gives_its_plugin() {
        let entry = parsed("example", &entry_text(&[("0.1.0", COMMIT_A)]))
            .expect("valid");

        assert_eq!(entry.id(), "example");
        assert_eq!(entry.name(), "Example");
        assert_eq!(entry.repository().owner(), "otty-shell");
        assert_eq!(entry.versions()[0].version(), &Version::new(0, 1, 0));
        assert_eq!(entry.versions()[0].commit(), COMMIT_A);
    }

    #[test]
    fn the_file_name_is_a_valid_plugin_id() {
        let text = entry_text(&[("0.1.0", COMMIT_A)]);

        let error = parsed("Example_Plugin", &text).expect_err("refused");

        assert!(
            matches!(error, EntryError::BadId(id) if id == "Example_Plugin")
        );
    }

    #[test]
    fn the_id_is_the_file_name() {
        let folder = TempDir::new();
        let path = folder.path().join("example.toml");
        std::fs::write(&path, entry_text(&[("0.1.0", COMMIT_A)]))
            .expect("write");

        let entry = Entry::read(&path).expect("valid");

        assert_eq!(entry.id(), "example");
    }

    #[test]
    fn the_repository_is_a_github_repository_written_plainly() {
        let good = entry_text(&[("0.1.0", COMMIT_A)]);
        for repository in [
            "https://gitlab.com/otty-shell/example",
            "https://github.com/otty-shell/example.git",
            "https://github.com/otty-shell/example/",
            "https://github.com/otty-shell",
        ] {
            let text = good.replace(
                "https://github.com/otty-shell/otty-plugin-example",
                repository,
            );

            let error = parsed("example", &text).expect_err(repository);

            assert!(
                matches!(&error, EntryError::BadRepository(text) if text == repository),
                "{error}"
            );
        }
    }

    #[test]
    fn a_commit_is_40_lowercase_hex_characters() {
        for commit in [
            "9f1c",
            "9F1C000000000000000000000000000000000000",
            "g000000000000000000000000000000000000000",
            "00000000000000000000000000000000000000000",
        ] {
            let error = parsed("example", &entry_text(&[("0.1.0", commit)]))
                .expect_err(commit);

            assert!(matches!(error, EntryError::BadCommit { .. }), "{error}");
        }
    }

    #[test]
    fn a_version_is_semver_with_no_pre_release() {
        for version in ["0.1", "v0.1.0", "0.1.0-beta.1", "0.1.0+build"] {
            let error = parsed("example", &entry_text(&[(version, COMMIT_A)]))
                .expect_err(version);

            assert!(
                matches!(&error, EntryError::BadVersion(text) if text == version),
                "{error}"
            );
        }
    }

    #[test]
    fn a_version_is_listed_once() {
        let text = entry_text(&[("0.1.0", COMMIT_A), ("0.1.0", COMMIT_A)]);

        let error = parsed("example", &text).expect_err("refused");

        assert!(
            matches!(&error, EntryError::DuplicateVersion(version) if *version == Version::new(0, 1, 0)),
            "{error}"
        );
    }

    #[test]
    fn a_version_is_not_both_yanked_and_blocked() {
        let text = format!(
            "{}yanked = \"a bug\"\nblocked = \"harmful\"\n",
            entry_text(&[("0.1.0", COMMIT_A)])
        );

        let error = parsed("example", &text).expect_err("refused");

        assert!(matches!(error, EntryError::YankedAndBlocked(_)), "{error}");
    }

    #[test]
    fn a_yanked_version_says_why() {
        let text =
            format!("{}yanked = \" \"\n", entry_text(&[("0.1.0", COMMIT_A)]));

        let error = parsed("example", &text).expect_err("refused");

        assert!(matches!(error, EntryError::EmptyReason(_)), "{error}");
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let text = format!(
            "{}yankd = \"a bug\"\n",
            entry_text(&[("0.1.0", COMMIT_A)])
        );

        let error = parsed("example", &text).expect_err("refused");

        assert!(matches!(error, EntryError::Shape(_)), "{error}");
    }

    #[test]
    fn a_file_with_no_version_is_refused() {
        let text = entry_text(&[]);

        let error = parsed("example", &text).expect_err("refused");

        assert!(matches!(error, EntryError::NoVersions), "{error}");
    }

    #[test]
    fn a_folder_gives_its_toml_files_by_id() {
        let folder = TempDir::new();
        let text = entry_text(&[("0.1.0", COMMIT_A)]);
        std::fs::write(folder.path().join("zeta.toml"), &text).expect("write");
        std::fs::write(folder.path().join("alpha.toml"), &text).expect("write");
        std::fs::write(folder.path().join("README.md"), "notes")
            .expect("write");

        let entries = read_entries(folder.path()).expect("valid");

        let ids: Vec<&str> = entries.iter().map(Entry::id).collect();
        assert_eq!(ids, ["alpha", "zeta"]);
    }

    #[test]
    fn the_previous_version_is_the_newest_older_one_in_any_order() {
        let entry = crate::testing::entry(&[
            ("0.3.0", crate::testing::COMMIT_C),
            ("0.1.0", COMMIT_A),
            ("0.2.0", crate::testing::COMMIT_B),
        ]);
        let version = |text: &str| Version::parse(text).expect("semver");

        let previous = entry.previous_of(&version("0.3.0"));
        let first = entry.previous_of(&version("0.1.0"));

        assert_eq!(
            previous.map(EntryVersion::commit),
            Some(crate::testing::COMMIT_B)
        );
        assert_eq!(first, None);
    }
}
