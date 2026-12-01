//! The crates that changed between two `Cargo.lock` files, for the person
//! who reviews a new version: added, removed and with another version. A
//! crate that does not come from crates.io, such as a git dependency, is
//! shown with its source, so a new commit of it is a change too.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use serde::Deserialize;

use crate::files::{FileError, read_text};

/// The sources of crates.io in `Cargo.lock`.
const CRATES_IO: [&str; 2] = [
    "registry+https://github.com/rust-lang/crates.io-index",
    "sparse+https://index.crates.io/",
];

/// One change of a crate between two `Cargo.lock` files. A version of a
/// crate from outside crates.io is written with its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockChange {
    /// A crate, or another version of it, is new.
    Added {
        /// The crate.
        name: String,
        /// The new versions.
        versions: Vec<String>,
    },
    /// A crate, or a version of it, is gone.
    Removed {
        /// The crate.
        name: String,
        /// The removed versions.
        versions: Vec<String>,
    },
    /// A crate moved from some versions to others.
    Changed {
        /// The crate.
        name: String,
        /// The versions that are gone.
        old: Vec<String>,
        /// The versions that are new.
        new: Vec<String>,
    },
}

impl fmt::Display for LockChange {
    /// Writes one Markdown line, such as ``- `serde` 1.0.1 → 1.0.2``.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LockChange::Added { name, versions } => {
                let versions = versions.join(", ");
                write!(formatter, "- `{name}` added: {versions}")
            },
            LockChange::Removed { name, versions } => {
                let versions = versions.join(", ");
                write!(formatter, "- `{name}` removed: {versions}")
            },
            LockChange::Changed { name, old, new } => {
                let old = old.join(", ");
                let new = new.join(", ");
                write!(formatter, "- `{name}` {old} → {new}")
            },
        }
    }
}

/// Why two `Cargo.lock` files can not be compared.
#[derive(Debug, thiserror::Error)]
pub enum LockDiffError {
    /// A file can not be read.
    #[error(transparent)]
    File(#[from] FileError),
    /// A file is not a `Cargo.lock`.
    #[error("{path} is not a Cargo.lock: {reason}")]
    Shape {
        /// The file.
        path: String,
        /// Why.
        reason: String,
    },
}

/// `Cargo.lock` as `toml` reads it: only its packages.
#[derive(Debug, Deserialize)]
struct RawLock {
    #[serde(default)]
    package: Vec<RawPackage>,
}

/// One `[[package]]` of `Cargo.lock`.
#[derive(Debug, Deserialize)]
struct RawPackage {
    name: String,
    version: String,
    source: Option<String>,
}

/// The changes of crates from the `Cargo.lock` at `old` to the one at
/// `new`, ordered by crate name.
pub fn lock_diff(
    old: &Path,
    new: &Path,
) -> Result<Vec<LockChange>, LockDiffError> {
    let old = crates_of(old)?;
    let new = crates_of(new)?;

    Ok(changes_between(&old, &new))
}

/// The Markdown lines of `changes`, one per crate, or a line that says
/// nothing changed.
pub fn lock_diff_markdown(changes: &[LockChange]) -> String {
    if changes.is_empty() {
        return "No crate changed in `Cargo.lock`.\n".to_string();
    }

    changes.iter().map(|change| format!("{change}\n")).collect()
}

/// The versions of each crate of the `Cargo.lock` at `path`, by name.
fn crates_of(
    path: &Path,
) -> Result<BTreeMap<String, BTreeSet<String>>, LockDiffError> {
    let text = read_text(path)?;
    let raw: RawLock =
        toml::from_str(&text).map_err(|error| LockDiffError::Shape {
            path: path.display().to_string(),
            reason: error.message().to_string(),
        })?;

    let mut crates: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for package in raw.package {
        let version = match package.source.as_deref() {
            Some(source) if !CRATES_IO.contains(&source) => {
                let version = &package.version;
                format!("{version} ({source})")
            },
            _ => package.version,
        };
        crates.entry(package.name).or_default().insert(version);
    }

    Ok(crates)
}

/// The changes from the crates `old` to the crates `new`, by name.
fn changes_between(
    old: &BTreeMap<String, BTreeSet<String>>,
    new: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<LockChange> {
    let empty = BTreeSet::new();
    let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();

    let mut changes = Vec::new();
    for name in names {
        let before = old.get(name).unwrap_or(&empty);
        let after = new.get(name).unwrap_or(&empty);
        let gone: Vec<String> = before.difference(after).cloned().collect();
        let came: Vec<String> = after.difference(before).cloned().collect();

        let name = name.clone();
        let change = match (gone.is_empty(), came.is_empty()) {
            (true, true) => continue,
            (true, false) => LockChange::Added {
                name,
                versions: came,
            },
            (false, true) => LockChange::Removed {
                name,
                versions: gone,
            },
            _ => LockChange::Changed {
                name,
                old: gone,
                new: came,
            },
        };
        changes.push(change);
    }

    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    const OLD: &str = r#"
version = 4

[[package]]
name = "example"
version = "0.1.0"
dependencies = ["serde", "gone"]

[[package]]
name = "serde"
version = "1.0.1"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "00"

[[package]]
name = "gone"
version = "0.3.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "same"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "sdk"
version = "0.1.0"
source = "git+https://github.com/otty-shell/otty?rev=aaaa#aaaa"
"#;

    fn diff(old: &str, new: &str) -> Vec<String> {
        let folder = TempDir::new();
        let old_path = folder.path().join("old.lock");
        let new_path = folder.path().join("new.lock");
        std::fs::write(&old_path, old).expect("write");
        std::fs::write(&new_path, new).expect("write");

        lock_diff(&old_path, &new_path)
            .expect("compared")
            .iter()
            .map(LockChange::to_string)
            .collect()
    }

    #[test]
    fn added_removed_and_changed_crates_are_listed_by_name() {
        let new = OLD
            .replace("1.0.1", "1.0.2")
            .replace("name = \"gone\"", "name = \"fresh\"")
            .replace("rev=aaaa#aaaa", "rev=bbbb#bbbb");

        let lines = diff(OLD, &new);

        assert_eq!(
            lines,
            [
                "- `fresh` added: 0.3.0",
                "- `gone` removed: 0.3.0",
                "- `sdk` 0.1.0 (git+https://github.com/otty-shell/otty?rev=aaaa#aaaa) → \
                 0.1.0 (git+https://github.com/otty-shell/otty?rev=bbbb#bbbb)",
                "- `serde` 1.0.1 → 1.0.2",
            ]
        );
    }

    #[test]
    fn a_second_version_of_a_crate_is_added() {
        let new = format!(
            "{OLD}\n[[package]]\nname = \"serde\"\nversion = \"0.9.0\"\nsource = \
             \"registry+https://github.com/rust-lang/crates.io-index\"\n"
        );

        let lines = diff(OLD, &new);

        assert_eq!(lines, ["- `serde` added: 0.9.0"]);
    }

    #[test]
    fn the_same_lock_has_no_changes() {
        let lines = diff(OLD, OLD);

        assert!(lines.is_empty());
        assert_eq!(
            lock_diff_markdown(&[]),
            "No crate changed in `Cargo.lock`.\n"
        );
    }

    #[test]
    fn a_file_that_is_not_a_lock_is_refused() {
        let folder = TempDir::new();
        let path = folder.path().join("Cargo.lock");
        std::fs::write(&path, "[[package]]\nname = 5\n").expect("write");

        let error = lock_diff(&path, &path).expect_err("refused");

        assert!(matches!(error, LockDiffError::Shape { .. }), "{error}");
    }
}
