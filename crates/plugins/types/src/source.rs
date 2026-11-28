//! Where a plugin came from, and how far it is trusted because of that.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::repository_url::RepositoryUrl;

/// Where a plugin came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// The GitHub releases of a repository; it updates from them.
    Release {
        /// The repository link.
        url: String,
    },
    /// A local folder its author builds it in; it changes only on Reload.
    Local {
        /// The folder.
        folder: PathBuf,
    },
}

impl Source {
    /// "Official", "Community" or "Local".
    pub fn trust(&self) -> Trust {
        match self {
            Source::Release { url } => {
                let official = RepositoryUrl::parse(url)
                    .is_ok_and(|url| url.is_official());
                if official {
                    Trust::Official
                } else {
                    Trust::Community
                }
            },
            Source::Local { .. } => Trust::Local,
        }
    }

    /// Where the plugin came from, in words, for "already installed from".
    ///
    /// ```
    /// use otty_plugin_types::Source;
    ///
    /// let source = Source::Release {
    ///     url: String::from("https://github.com/someone/example"),
    /// };
    ///
    /// assert_eq!(source.origin(), "https://github.com/someone/example");
    /// ```
    pub fn origin(&self) -> String {
        match self {
            Source::Release { url } => url.clone(),
            Source::Local { folder } => folder.display().to_string(),
        }
    }
}

/// How far a plugin is trusted, as Plugins mode marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Its repository is under the official organization: reviewed by the
    /// OTTY team.
    Official,
    /// Any other repository: reviewed by its author only.
    Community,
    /// Installed from a local folder.
    Local,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository_url::OFFICIAL_ORGANIZATION;

    #[test]
    fn trust_follows_the_source() {
        let release = |url: &str| Source::Release {
            url: url.to_string(),
        };
        let official = format!("https://github.com/{OFFICIAL_ORGANIZATION}/x");

        assert_eq!(release(&official).trust(), Trust::Official);
        assert_eq!(
            release("https://github.com/someone/x").trust(),
            Trust::Community
        );
        assert_eq!(
            Source::Local {
                folder: PathBuf::from(format!("/src/{OFFICIAL_ORGANIZATION}")),
            }
            .trust(),
            Trust::Local
        );
    }
}
