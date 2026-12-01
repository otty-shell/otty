//! A profile: one agent with one config folder and a name (spec Decision 1),
//! known by an id of its own.

use std::path::{Path, PathBuf};

use crate::agent::AgentId;
use crate::command::AgentCommand;
use crate::part_need::{PartNeed, PartNeedAction};

/// The id of a profile. It stays the same when the user renames the
/// profile or moves it to another config folder, as VS Code and Cursor
/// keep an id for each profile. The default profile of an agent has an id
/// made from the agent's id; a profile the user adds gets a new random id
/// from the app.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProfileId(String);

impl ProfileId {
    /// The id as text, as the app saves it.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A profile id from its text, such as the random id the app gave a
    /// profile the user added.
    ///
    /// ```
    /// use otty_agents::ProfileId;
    ///
    /// assert_eq!(ProfileId::new("6f0c1e2a").as_str(), "6f0c1e2a");
    /// ```
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The id of the default profile of `agent`. It is made from the
    /// agent's id, so it needs no saving; a random id of an added profile
    /// never has its `default:` start.
    ///
    /// ```
    /// use otty_agents::{AgentId, ProfileId};
    ///
    /// let id = ProfileId::default_of(&AgentId::new("coder"));
    ///
    /// assert_eq!(id.as_str(), "default:coder");
    /// ```
    pub fn default_of(agent: &AgentId) -> Self {
        let agent = agent.as_str();

        Self(format!("default:{agent}"))
    }
}

/// One agent together with one config folder and a name, known by its id.
///
/// Two profiles of the same agent are two config folders, such as "Coder"
/// in `~/.coder`, the agent's default one, and "Coder (Work)" in
/// `~/.coder-work`, which the user added. The name and the folder can
/// change; the id stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    id: ProfileId,
    agent: AgentId,
    name: String,
    config_dir: PathBuf,
    origin: Origin,
    is_in_default_config_dir: bool,
}

impl Profile {
    /// The id of this profile, which a new name or folder keeps.
    pub fn id(&self) -> &ProfileId {
        &self.id
    }

    /// The agent of this profile.
    pub fn agent(&self) -> &AgentId {
        &self.agent
    }

    /// The name shown to the user.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the agent keeps its login, settings and sessions.
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// Whether this is the agent's profile in its default config folder.
    pub fn is_default(&self) -> bool {
        self.origin == Origin::Default
    }

    /// Whether the config folder is the agent's own default folder, the
    /// one from [`Agent::default_config_dir`]. The agent then needs no
    /// variable to find it.
    ///
    /// [`Agent::default_config_dir`]: crate::Agent::default_config_dir
    pub fn is_in_default_config_dir(&self) -> bool {
        self.is_in_default_config_dir
    }

    /// Whether `other` is this profile, maybe under another name or in
    /// another folder: the one with the same id.
    pub fn is_same_profile(&self, other: &Profile) -> bool {
        self.id == other.id
    }

    /// Whether this is the profile of `agent` in `config_dir`. No two
    /// profiles of an agent share a folder: they would be one login.
    pub fn is_at(&self, agent: &AgentId, config_dir: &Path) -> bool {
        self.agent == *agent && self.config_dir == config_dir
    }

    /// The profile of an agent in its default config folder, with the id
    /// [`ProfileId::default_of`] the agent.
    ///
    /// The profile counts as being in the agent's default folder. The list
    /// of profiles ([`profiles`](crate::profiles)) checks this against the
    /// agent's real default folder.
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use otty_agents::{AgentId, Profile};
    ///
    /// let profile = Profile::default_for(
    ///     AgentId::new("coder"),
    ///     "Coder",
    ///     PathBuf::from("/home/user/.coder"),
    /// );
    ///
    /// assert!(profile.is_default());
    /// ```
    pub fn default_for(
        agent: AgentId,
        name: impl Into<String>,
        config_dir: PathBuf,
    ) -> Self {
        let id = ProfileId::default_of(&agent);

        Self::new(id, agent, name.into(), config_dir, Origin::Default)
    }

    /// A profile the user added, with the id `id` the app gave it.
    ///
    /// The profile counts as being outside the agent's default folder. The
    /// list of profiles ([`profiles`](crate::profiles)) checks this against
    /// the agent's real default folder.
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use otty_agents::{AgentId, Profile, ProfileId};
    ///
    /// let profile = Profile::added(
    ///     ProfileId::new("6f0c1e2a"),
    ///     AgentId::new("writer"),
    ///     "Work",
    ///     PathBuf::from("/home/user/.writer-work"),
    /// );
    ///
    /// assert!(!profile.is_default());
    /// ```
    pub fn added(
        id: ProfileId,
        agent: AgentId,
        name: impl Into<String>,
        config_dir: PathBuf,
    ) -> Self {
        Self::new(id, agent, name.into(), config_dir, Origin::Added)
    }

    /// The same profile, knowing the agent's default config folder, or
    /// that it has none: whether its own folder is that one decides
    /// whether the commands set the agent's config folder variable.
    pub(crate) fn with_agent_default_dir(
        mut self,
        default_dir: Option<&Path>,
    ) -> Self {
        self.is_in_default_config_dir = default_dir
            .is_some_and(|default_dir| self.config_dir == default_dir);
        self
    }

    /// Give the profile another name, such as the free name OTTY gives a
    /// default profile when another profile has its agent's name.
    pub(crate) fn rename(&mut self, name: String) {
        self.name = name;
    }

    fn new(
        id: ProfileId,
        agent: AgentId,
        name: String,
        config_dir: PathBuf,
        origin: Origin,
    ) -> Self {
        Self {
            id,
            agent,
            name,
            config_dir,
            origin,
            is_in_default_config_dir: origin == Origin::Default,
        }
    }
}

/// Where a profile comes from: the agent's default folder, or the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Default,
    Added,
}

/// Whether a profile can be used, and if not, why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileStatus {
    /// Installed, and the agent can be used with this config folder: it is
    /// logged in, or needs no login. Whose login it is, the profile does
    /// not tell: the provider part finds the account (spec
    /// 2026-11-23-accounts-apart-from-profiles, Decision 2).
    Connected,
    /// Installed, but the agent can not log in with this config folder,
    /// such as nobody is logged in or the login expired, as the agent part
    /// judges it. Its need says how to log in; `None` when the part could
    /// not tell (spec 2026-11-19-agent-plugins, issue 20).
    NotLoggedIn(Option<Box<PartNeed>>),
    /// The agent's program was not found.
    ProgramNotFound,
    /// The config folder does not exist. OTTY checks it itself, before it
    /// asks the agent: an empty folder exists.
    ConfigDirNotFound,
}

impl ProfileStatus {
    /// What the agent part says to do to log in, while nobody is logged
    /// in with the profile and the part told it.
    pub fn login_need(&self) -> Option<&PartNeed> {
        match self {
            ProfileStatus::NotLoggedIn(Some(need)) => Some(need),
            _ => None,
        }
    }

    /// The command that logs the profile in: the one the login need runs.
    /// A need that asks for something else, such as a key, gives none.
    pub fn login_command(&self) -> Option<&AgentCommand> {
        match self.login_need()?.action() {
            PartNeedAction::Run(command) => Some(command),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use otty_plugin_types::PluginPart;

    use super::*;

    fn not_logged_in(action: PartNeedAction) -> ProfileStatus {
        let part =
            PluginPart::new("example", "Example", "0.1.0", "", "example-agent");
        let need = PartNeed::new(part, "login", "Log in", "Log in.", action);

        ProfileStatus::NotLoggedIn(Some(Box::new(need)))
    }

    fn coder_profile(id: &str, name: &str, folder: &str) -> Profile {
        Profile::added(
            ProfileId::new(id),
            AgentId::new("coder"),
            name,
            PathBuf::from(folder),
        )
    }

    #[test]
    fn a_renamed_or_moved_profile_is_the_same_profile() {
        let profile = coder_profile("a1", "Work", "/home/user/.coder-work");
        let renamed = coder_profile("a1", "Job", "/home/user/.coder-work");
        let moved = coder_profile("a1", "Work", "/data/coder");

        assert!(profile.is_same_profile(&renamed));
        assert!(profile.is_same_profile(&moved));
    }

    #[test]
    fn another_id_is_another_profile() {
        let profile = coder_profile("a1", "Work", "/home/user/.coder-work");
        let other = coder_profile("b2", "Work", "/home/user/.coder-work");

        assert!(!profile.is_same_profile(&other));
    }

    #[test]
    fn the_default_profile_of_an_agent_has_an_id_made_from_the_agent() {
        let coder = Profile::default_for(
            AgentId::new("coder"),
            "Coder",
            PathBuf::from("/home/user/.coder"),
        );
        let renamed = Profile::default_for(
            AgentId::new("coder"),
            "Coder (Home)",
            PathBuf::from("/data/coder"),
        );

        assert_eq!(coder.id(), &ProfileId::default_of(&AgentId::new("coder")));
        assert!(coder.is_same_profile(&renamed));
    }

    #[test]
    fn a_profile_is_at_its_agent_and_folder() {
        let profile = coder_profile("a1", "Work", "/home/user/.coder-work");
        let folder = Path::new("/home/user/.coder-work");

        assert!(profile.is_at(&AgentId::new("coder"), folder));
        assert!(!profile.is_at(&AgentId::new("writer"), folder));
        assert!(
            !profile.is_at(&AgentId::new("coder"), Path::new("/home/user"))
        );
    }

    #[test]
    fn a_profile_nobody_is_logged_in_with_tells_its_login_command() {
        let login = AgentCommand::new("example-agent");
        let status = not_logged_in(PartNeedAction::Run(login.clone()));

        assert_eq!(status.login_need().map(PartNeed::id), Some("login"));
        assert_eq!(status.login_command(), Some(&login));
    }

    #[test]
    fn a_login_need_without_a_command_gives_no_login_command() {
        let page = PartNeedAction::OpenPage("https://example.com".into());
        let status = not_logged_in(page);

        assert!(status.login_need().is_some());
        assert_eq!(status.login_command(), None);
    }

    #[test]
    fn other_statuses_give_no_login_need() {
        for status in [
            ProfileStatus::Connected,
            ProfileStatus::NotLoggedIn(None),
            ProfileStatus::ProgramNotFound,
            ProfileStatus::ConfigDirNotFound,
        ] {
            assert_eq!(status.login_need(), None);
            assert_eq!(status.login_command(), None);
        }
    }
}
