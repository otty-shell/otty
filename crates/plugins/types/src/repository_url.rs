//! The link of a plugin's GitHub repository and the one constant naming
//! the official organization (spec 2026-11-19-agent-plugins, Decisions 9
//! and 10).

use std::fmt;

use crate::install_error::InstallError;

/// The GitHub organization of the OTTY team. A plugin whose repository is
/// under it is "Official". The organization may be renamed, so this is
/// the only place that names it.
pub const OFFICIAL_ORGANIZATION: &str = "otty-shell";

/// A GitHub repository, `https://github.com/<owner>/<repo>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryUrl {
    owner: String,
    repo: String,
}

impl RepositoryUrl {
    /// The user or organization that owns the repository.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// The repository's name.
    pub fn repo(&self) -> &str {
        &self.repo
    }

    /// The repository of a link the user pasted, with or without `.git` or
    /// a trailing slash. Only GitHub links are accepted.
    ///
    /// ```
    /// use otty_plugin_types::RepositoryUrl;
    ///
    /// let url = RepositoryUrl::parse(
    ///     "https://github.com/otty-shell/otty-plugin-opencode.git/",
    /// )
    /// .expect("a GitHub link");
    ///
    /// assert_eq!(url.owner(), "otty-shell");
    /// assert_eq!(url.repo(), "otty-plugin-opencode");
    /// assert!(url.is_official());
    /// assert!(RepositoryUrl::parse("https://gitlab.com/a/b").is_err());
    /// ```
    pub fn parse(text: &str) -> Result<Self, InstallError> {
        let bad_url = || InstallError::BadUrl(text.to_string());

        let path = text
            .trim()
            .strip_prefix("https://github.com/")
            .ok_or_else(bad_url)?;
        let path = path.strip_suffix('/').unwrap_or(path);
        let path = path.strip_suffix(".git").unwrap_or(path);

        let Some((owner, repo)) = path.split_once('/') else {
            return Err(bad_url());
        };
        if !is_github_name(owner) || !is_github_name(repo) {
            return Err(bad_url());
        }

        Ok(Self {
            owner: owner.to_string(),
            repo: repo.to_string(),
        })
    }

    /// Whether the repository is under [`OFFICIAL_ORGANIZATION`]. GitHub
    /// names ignore case.
    pub fn is_official(&self) -> bool {
        self.owner.eq_ignore_ascii_case(OFFICIAL_ORGANIZATION)
    }
}

impl fmt::Display for RepositoryUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { owner, repo } = self;

        write!(formatter, "https://github.com/{owner}/{repo}")
    }
}

/// Whether `name` can be a GitHub owner or repository name.
fn is_github_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '-' | '_' | '.')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_read_with_or_without_git_and_a_slash() {
        for text in [
            "https://github.com/someone/otty-plugin-x",
            "https://github.com/someone/otty-plugin-x/",
            "https://github.com/someone/otty-plugin-x.git",
            " https://github.com/someone/otty-plugin-x.git/ ",
        ] {
            let url = RepositoryUrl::parse(text).expect("a GitHub link");

            assert_eq!(url.owner(), "someone");
            assert_eq!(url.repo(), "otty-plugin-x");
            assert_eq!(
                url.to_string(),
                "https://github.com/someone/otty-plugin-x"
            );
        }
    }

    #[test]
    fn other_links_are_refused() {
        for text in [
            "https://gitlab.com/someone/plugin",
            "http://github.com/someone/plugin",
            "https://github.com/someone",
            "https://github.com/someone/plugin/releases",
            "https://github.com/../plugin",
            "github.com/someone/plugin",
        ] {
            let error = RepositoryUrl::parse(text).expect_err(text);

            assert_eq!(error, InstallError::BadUrl(text.to_string()));
        }
    }

    #[test]
    fn official_follows_the_one_constant() {
        let official = format!("https://github.com/{OFFICIAL_ORGANIZATION}/p");
        let upper = format!(
            "https://github.com/{}/p",
            OFFICIAL_ORGANIZATION.to_uppercase()
        );

        assert!(RepositoryUrl::parse(&official).expect("url").is_official());
        assert!(RepositoryUrl::parse(&upper).expect("url").is_official());
        assert!(
            !RepositoryUrl::parse("https://github.com/someone/p")
                .expect("url")
                .is_official()
        );
    }
}
