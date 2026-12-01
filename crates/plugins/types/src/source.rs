//! Where a plugin came from, and how far it is trusted because of that.

use std::path::PathBuf;

use crate::repository_url::RepositoryUrl;

/// Where a plugin came from: the registry or a local folder (ADR 0002,
/// point 2). There is no install from a link that is not in the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The catalog of the registry, under the plugin's id; it updates from
    /// there. OTTY's CI built its files from the reviewed commit of
    /// `repository`.
    Registry {
        /// The plugin's GitHub repository, as the catalog lists it.
        repository: String,
    },
    /// A local folder its author builds it in; it changes only on Reload.
    Local {
        /// The folder.
        folder: PathBuf,
    },
}

impl Source {
    /// "Official", "Community" or "Local". A plugin of the registry whose
    /// repository is under the official organization is "Official", as the
    /// catalog marks it.
    pub fn trust(&self) -> Trust {
        match self {
            Source::Registry { repository } => {
                let official = RepositoryUrl::parse(repository)
                    .is_some_and(|url| url.is_official());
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
    /// let source = Source::Registry {
    ///     repository: String::from("https://github.com/someone/example"),
    /// };
    ///
    /// assert_eq!(source.origin(), "https://github.com/someone/example");
    /// ```
    pub fn origin(&self) -> String {
        match self {
            Source::Registry { repository } => repository.clone(),
            Source::Local { folder } => folder.display().to_string(),
        }
    }
}

/// How far a plugin is trusted, as Plugins mode marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Its repository is under the official organization: made by the
    /// OTTY team.
    Official,
    /// Any other repository of the registry: made by someone else, and
    /// reviewed by the OTTY team before it entered the registry.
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
        let registry = |repository: &str| Source::Registry {
            repository: repository.to_string(),
        };
        let official = format!("https://github.com/{OFFICIAL_ORGANIZATION}/x");

        assert_eq!(registry(&official).trust(), Trust::Official);
        assert_eq!(
            registry("https://github.com/someone/x").trust(),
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
