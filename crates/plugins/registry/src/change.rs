//! The rules of a pull request that changes one author file: what may
//! change between the file on `main` and the new file (issue 03 of spec
//! 2026-11-27-plugins-on-trust, "A pull request"). A version, once
//! listed, is never removed and never points at other code.

use semver::Version;

use crate::entry::{Entry, EntryVersion};

/// Why a change of an author file is refused, in plain words for the pull
/// request.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChangeError {
    /// The repository changed.
    #[error("the repository can not change from {old} to {new}")]
    RepositoryChanged {
        /// The repository on `main`.
        old: String,
        /// The repository of the change.
        new: String,
    },
    /// A version was removed.
    #[error("the version {0} can not be removed")]
    VersionRemoved(Version),
    /// A version points at another commit.
    #[error("the commit of the version {0} can not change")]
    CommitChanged(Version),
    /// A version is no longer yanked or blocked.
    #[error("the version {version} can not stop being {mark}")]
    MarkRemoved {
        /// The version.
        version: Version,
        /// `yanked` or `blocked`.
        mark: &'static str,
    },
    /// A new version is not newer than every listed one.
    #[error(
        "the new version {version} must be greater than every listed \
         version, the newest is {newest}"
    )]
    NotNewest {
        /// The new version.
        version: Version,
        /// The newest version on `main`.
        newest: Version,
    },
}

/// Checks the change of the author file from `old`, `None` for a new
/// plugin, to `new`, and gives the new versions, oldest first. The name
/// and the description may change. The repository may not. Every old
/// version stays, with its commit; `yanked` or `blocked` may be added or
/// their reasons changed, and a yanked version may become blocked. Every
/// new version is greater than every old one.
///
/// ```
/// use otty_plugin_registry::{Entry, check_change};
///
/// let text = |versions: &str| {
///     format!(
///         "name = \"Example\"\ndescription = \"A plugin.\"\nrepository = \
///          \"https://github.com/someone/example\"\n{versions}"
///     )
/// };
/// let one = "[[versions]]\nversion = \"0.1.0\"\ncommit = \
///            \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n";
/// let two = "[[versions]]\nversion = \"0.2.0\"\ncommit = \
///            \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"\n";
/// let old = Entry::parse("example", &text(one)).expect("valid");
/// let new =
///     Entry::parse("example", &text(&format!("{two}{one}"))).expect("valid");
///
/// let added = check_change(Some(&old), &new).expect("allowed");
///
/// assert_eq!(added.len(), 1);
/// assert_eq!(added[0].version().to_string(), "0.2.0");
/// ```
pub fn check_change<'a>(
    old: Option<&Entry>,
    new: &'a Entry,
) -> Result<Vec<&'a EntryVersion>, ChangeError> {
    let Some(old) = old else {
        return Ok(oldest_first(new.versions().iter().collect()));
    };

    if old.repository() != new.repository() {
        return Err(ChangeError::RepositoryChanged {
            old: old.repository().to_string(),
            new: new.repository().to_string(),
        });
    }

    for old_version in old.versions() {
        let kept = new
            .versions()
            .iter()
            .find(|version| version.version() == old_version.version());
        let Some(kept) = kept else {
            return Err(ChangeError::VersionRemoved(
                old_version.version().clone(),
            ));
        };
        check_kept(old_version, kept)?;
    }

    let added: Vec<&EntryVersion> = new
        .versions()
        .iter()
        .filter(|version| {
            !old.versions()
                .iter()
                .any(|old_version| old_version.version() == version.version())
        })
        .collect();
    let newest = old.versions().iter().map(EntryVersion::version).max();
    if let Some(newest) = newest {
        for version in &added {
            if version.version() <= newest {
                return Err(ChangeError::NotNewest {
                    version: version.version().clone(),
                    newest: newest.clone(),
                });
            }
        }
    }

    Ok(oldest_first(added))
}

/// Checks that the old version `old` is kept as `kept`: the same commit,
/// still blocked if it was, and still yanked unless it is now blocked.
fn check_kept(
    old: &EntryVersion,
    kept: &EntryVersion,
) -> Result<(), ChangeError> {
    let mark_removed = |mark| ChangeError::MarkRemoved {
        version: old.version().clone(),
        mark,
    };

    if old.commit() != kept.commit() {
        return Err(ChangeError::CommitChanged(old.version().clone()));
    }
    if old.blocked().is_some() && kept.blocked().is_none() {
        return Err(mark_removed("blocked"));
    }
    if old.yanked().is_some()
        && kept.yanked().is_none()
        && kept.blocked().is_none()
    {
        return Err(mark_removed("yanked"));
    }

    Ok(())
}

/// `versions` ordered oldest first.
fn oldest_first(mut versions: Vec<&EntryVersion>) -> Vec<&EntryVersion> {
    versions.sort_by(|left, right| left.version().cmp(right.version()));

    versions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{COMMIT_A, COMMIT_B, COMMIT_C, entry, entry_text};

    fn versions_of(added: &[&EntryVersion]) -> Vec<String> {
        added
            .iter()
            .map(|version| {
                format!("{} {}", version.version(), version.commit())
            })
            .collect()
    }

    fn with_mark(versions: &[(&str, &str)], mark: &str) -> Entry {
        let text = format!("{}{mark}\n", entry_text(versions));

        Entry::parse("example", &text).expect("valid")
    }

    #[test]
    fn every_version_of_a_new_plugin_is_new() {
        let new = entry(&[("0.2.0", COMMIT_B), ("0.1.0", COMMIT_A)]);

        let added = check_change(None, &new).expect("allowed");

        assert_eq!(
            versions_of(&added),
            [format!("0.1.0 {COMMIT_A}"), format!("0.2.0 {COMMIT_B}")]
        );
    }

    #[test]
    fn a_newer_version_is_added() {
        let old = entry(&[("0.1.0", COMMIT_A)]);
        let new = entry(&[("0.2.0", COMMIT_B), ("0.1.0", COMMIT_A)]);

        let added = check_change(Some(&old), &new).expect("allowed");

        assert_eq!(versions_of(&added), [format!("0.2.0 {COMMIT_B}")]);
    }

    #[test]
    fn the_name_and_the_description_may_change() {
        let old = entry(&[("0.1.0", COMMIT_A)]);
        let text = entry_text(&[("0.1.0", COMMIT_A)])
            .replace("\"Example\"", "\"Better name\"")
            .replace("A made-up plugin.", "Better words.");
        let new = Entry::parse("example", &text).expect("valid");

        let added = check_change(Some(&old), &new).expect("allowed");

        assert!(added.is_empty());
    }

    #[test]
    fn the_repository_may_not_change() {
        let old = entry(&[("0.1.0", COMMIT_A)]);
        let text = entry_text(&[("0.1.0", COMMIT_A)])
            .replace("otty-shell/otty-plugin-example", "someone/example");
        let new = Entry::parse("example", &text).expect("valid");

        let error = check_change(Some(&old), &new).expect_err("refused");

        assert!(
            matches!(error, ChangeError::RepositoryChanged { .. }),
            "{error}"
        );
    }

    #[test]
    fn a_version_may_not_be_removed() {
        let old = entry(&[("0.2.0", COMMIT_B), ("0.1.0", COMMIT_A)]);
        let new = entry(&[("0.2.0", COMMIT_B)]);

        let error = check_change(Some(&old), &new).expect_err("refused");

        assert_eq!(error, ChangeError::VersionRemoved(Version::new(0, 1, 0)));
    }

    #[test]
    fn the_commit_of_a_version_may_not_change() {
        let old = entry(&[("0.1.0", COMMIT_A)]);
        let new = entry(&[("0.1.0", COMMIT_C)]);

        let error = check_change(Some(&old), &new).expect_err("refused");

        assert_eq!(error, ChangeError::CommitChanged(Version::new(0, 1, 0)));
    }

    #[test]
    fn a_version_may_be_yanked_or_blocked_and_its_reason_changed() {
        let plain = entry(&[("0.1.0", COMMIT_A)]);
        let yanked = with_mark(&[("0.1.0", COMMIT_A)], "yanked = \"a bug\"");
        let reworded =
            with_mark(&[("0.1.0", COMMIT_A)], "yanked = \"a worse bug\"");
        let blocked =
            with_mark(&[("0.1.0", COMMIT_A)], "blocked = \"harmful\"");

        assert_eq!(check_change(Some(&plain), &yanked), Ok(Vec::new()));
        assert_eq!(check_change(Some(&yanked), &reworded), Ok(Vec::new()));
        assert_eq!(check_change(Some(&plain), &blocked), Ok(Vec::new()));
        assert_eq!(check_change(Some(&yanked), &blocked), Ok(Vec::new()));
    }

    #[test]
    fn a_version_may_not_stop_being_yanked_or_blocked() {
        let plain = entry(&[("0.1.0", COMMIT_A)]);
        let yanked = with_mark(&[("0.1.0", COMMIT_A)], "yanked = \"a bug\"");
        let blocked =
            with_mark(&[("0.1.0", COMMIT_A)], "blocked = \"harmful\"");

        let unyanked = check_change(Some(&yanked), &plain);
        let unblocked = check_change(Some(&blocked), &plain);
        let softened = check_change(Some(&blocked), &yanked);

        let removed = |mark| {
            Err(ChangeError::MarkRemoved {
                version: Version::new(0, 1, 0),
                mark,
            })
        };
        assert_eq!(unyanked, removed("yanked"));
        assert_eq!(unblocked, removed("blocked"));
        assert_eq!(softened, removed("blocked"));
    }

    #[test]
    fn a_new_version_is_greater_than_every_old_one() {
        let old = entry(&[("0.2.0", COMMIT_B)]);
        let new = entry(&[("0.2.0", COMMIT_B), ("0.1.5", COMMIT_C)]);

        let error = check_change(Some(&old), &new).expect_err("refused");

        assert_eq!(
            error,
            ChangeError::NotNewest {
                version: Version::new(0, 1, 5),
                newest: Version::new(0, 2, 0),
            }
        );
    }
}
