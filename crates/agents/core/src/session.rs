//! Sessions: conversations with an agent that it can continue.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The id an agent gives a session; the agent continues a session by it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(String);

impl SessionId {
    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A session id from its text.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

/// One conversation with an agent, as its session list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSession {
    id: SessionId,
    folder: PathBuf,
    title: String,
    changed_at: SystemTime,
}

impl AgentSession {
    /// The id the agent continues the session by.
    pub fn id(&self) -> &SessionId {
        &self.id
    }

    /// The project folder the session ran in.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The title shown to the user.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// When the session last changed.
    pub fn changed_at(&self) -> SystemTime {
        self.changed_at
    }

    /// A session.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use std::time::SystemTime;
    ///
    /// use otty_agents::{AgentSession, SessionId};
    ///
    /// let session = AgentSession::new(
    ///     SessionId::new("a1"),
    ///     PathBuf::from("/home/user/otty"),
    ///     "Fix the tabs",
    ///     SystemTime::UNIX_EPOCH,
    /// );
    ///
    /// assert_eq!(session.title(), "Fix the tabs");
    /// ```
    pub fn new(
        id: SessionId,
        folder: PathBuf,
        title: impl Into<String>,
        changed_at: SystemTime,
    ) -> Self {
        Self {
            id,
            folder,
            title: title.into(),
            changed_at,
        }
    }
}
