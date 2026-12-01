//! What the app read from the environment for the agents.

use std::path::{Path, PathBuf};

/// The part of the environment the agents look at: the home folder, which
/// the folder proposed for a new profile is in.
///
/// The crate reads no environment itself: the app reads it once and passes
/// it in, so tests never see the real home folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentEnv {
    home: PathBuf,
}

impl AgentEnv {
    /// The user's home folder.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The environment with the home folder `home`.
    ///
    /// ```
    /// use std::path::{Path, PathBuf};
    ///
    /// use otty_agents::AgentEnv;
    ///
    /// let env = AgentEnv::new(PathBuf::from("/home/user"));
    ///
    /// assert_eq!(env.home(), Path::new("/home/user"));
    /// ```
    pub fn new(home: PathBuf) -> Self {
        Self { home }
    }
}
