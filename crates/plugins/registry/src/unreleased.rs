//! The versions the build job of the registry builds: every listed
//! version that has no release yet. A blocked version is never built,
//! since its code is harmful and the build runs it.

use std::fmt;
use std::path::Path;

use otty_plugin_types::RepositoryUrl;
use semver::Version;

use crate::entry::{EntryError, read_entries};
use crate::files::{FileError, read_text};
use crate::registry::release_tag;

/// A version with no release yet, and what its build needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreleased {
    id: String,
    version: Version,
    commit: String,
    repository: RepositoryUrl,
}

impl Unreleased {
    /// The plugin id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The version.
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The commit the version is built from.
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// The repository the commit is in.
    pub fn repository(&self) -> &RepositoryUrl {
        &self.repository
    }
}

impl fmt::Display for Unreleased {
    /// Writes `<id> <version> <commit> <repository>`.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            id,
            version,
            commit,
            repository,
        } = self;

        write!(formatter, "{id} {version} {commit} {repository}")
    }
}

/// Why the versions with no release can not be listed.
#[derive(Debug, thiserror::Error)]
pub enum UnreleasedError {
    /// An author file can not be read or breaks a rule.
    #[error(transparent)]
    Entry(#[from] EntryError),
    /// The file of release tags can not be read.
    #[error(transparent)]
    File(#[from] FileError),
}

/// Every version of the author files in the folder `plugins` whose tag
/// `<id>-v<version>` is not a line of the file `releases`, ordered by id
/// and then version. Blocked versions are left out.
pub fn unreleased(
    plugins: &Path,
    releases: &Path,
) -> Result<Vec<Unreleased>, UnreleasedError> {
    let entries = read_entries(plugins)?;
    let tags = read_text(releases)?;
    let tags: Vec<&str> = tags.lines().map(str::trim).collect();

    let mut found = Vec::new();
    for entry in &entries {
        let mut versions: Vec<_> = entry
            .versions()
            .iter()
            .filter(|version| version.blocked().is_none())
            .filter(|version| {
                let tag = release_tag(entry.id(), version.version());
                !tags.contains(&tag.as_str())
            })
            .collect();
        versions.sort_by(|left, right| left.version().cmp(right.version()));

        for version in versions {
            found.push(Unreleased {
                id: entry.id().to_string(),
                version: version.version().clone(),
                commit: version.commit().to_string(),
                repository: entry.repository().clone(),
            });
        }
    }

    Ok(found)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testing::{COMMIT_A, COMMIT_B, COMMIT_C, TempDir, entry_text};

    fn listed(
        versions: &[(&str, &str)],
        mark: &str,
        tags: &str,
    ) -> Vec<String> {
        let folder = TempDir::new();
        let plugins = folder.path().join("plugins");
        fs::create_dir_all(&plugins).expect("create");
        let text = format!("{}{mark}\n", entry_text(versions));
        fs::write(plugins.join("example.toml"), text).expect("write");
        let releases = folder.path().join("releases.txt");
        fs::write(&releases, tags).expect("write");

        unreleased(&plugins, &releases)
            .expect("listed")
            .iter()
            .map(Unreleased::to_string)
            .collect()
    }

    #[test]
    fn versions_with_no_release_are_listed_oldest_first() {
        let found = listed(
            &[
                ("0.3.0", COMMIT_C),
                ("0.2.0", COMMIT_B),
                ("0.1.0", COMMIT_A),
            ],
            "",
            "example-v0.1.0\nother-v0.2.0\n",
        );

        let repository = "https://github.com/otty-shell/otty-plugin-example";
        assert_eq!(
            found,
            [
                format!("example 0.2.0 {COMMIT_B} {repository}"),
                format!("example 0.3.0 {COMMIT_C} {repository}"),
            ]
        );
    }

    #[test]
    fn a_blocked_version_is_never_built() {
        let found = listed(&[("0.1.0", COMMIT_A)], "blocked = \"harmful\"", "");

        assert!(found.is_empty(), "{found:?}");
    }
}
