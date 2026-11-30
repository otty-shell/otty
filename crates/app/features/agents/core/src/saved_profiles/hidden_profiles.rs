//! The profiles the user hid, in the saved profiles (spec 2026-11-19,
//! Decision 7): OTTY does not read them.

use std::path::{Path, PathBuf};

use otty_agents::{AgentId, Profile};

/// A hidden profile, kept by its agent and its config folder: a default
/// profile has no entry of its own, and a new name keeps it hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenProfile {
    agent: AgentId,
    config_dir: PathBuf,
}

impl HiddenProfile {
    /// The agent of the hidden profile.
    pub fn agent(&self) -> &AgentId {
        &self.agent
    }

    /// The config folder of the hidden profile.
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// The hidden profile of `agent` in `config_dir`, as the store keeps
    /// it.
    pub fn new(agent: AgentId, config_dir: PathBuf) -> Self {
        Self { agent, config_dir }
    }

    /// The hidden entry of `profile`.
    pub(super) fn of(profile: &Profile) -> Self {
        Self {
            agent: profile.agent().clone(),
            config_dir: profile.config_dir().to_path_buf(),
        }
    }

    /// Whether this is the entry of `profile`.
    pub(super) fn is_of(&self, profile: &Profile) -> bool {
        *profile.agent() == self.agent
            && profile.config_dir() == self.config_dir
    }
}
