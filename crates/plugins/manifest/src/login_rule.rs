//! The `logins` of a provider part (spec
//! 2026-11-23-accounts-apart-from-profiles, Decisions 5 and 6): the agent
//! parts of its plugin whose profiles it finds its accounts in, and which
//! of them Add account offers to log in with.

use crate::environment::is_variable_name;
use crate::manifest::raw::RawLogins;
use crate::manifest::{AgentPart, ManifestError};
use crate::part::PartRef;

/// An agent part of the same plugin whose profiles a provider part reads
/// its accounts in. OTTY gives the provider part the folders of those
/// profiles, wherever they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginRule {
    agent: String,
    agent_name: String,
    folder_env: Option<String>,
    offers_log_in: bool,
}

impl LoginRule {
    /// The id of the agent part whose profiles the part reads.
    pub fn agent(&self) -> &str {
        &self.agent
    }

    /// The name of that agent part, such as `Codex`.
    pub fn agent_name(&self) -> &str {
        &self.agent_name
    }

    /// The variable that points the agent at a profile folder, such as
    /// `CODEX_HOME`.
    pub fn folder_env(&self) -> Option<&str> {
        self.folder_env.as_deref()
    }

    /// Whether Add account offers "Log in with" this agent part (spec
    /// 2026-11-23-accounts-apart-from-profiles, Decision 6): OTTY makes a
    /// folder of its own and runs the agent's login there. The part reads
    /// that folder as it reads a profile folder of this entry.
    pub fn offers_log_in(&self) -> bool {
        self.offers_log_in
    }

    /// The `logins` entries `raw` of the provider part `part`, checked
    /// against the agent parts `agents` of its plugin: each names one of
    /// them, and at most one offers `log_in`.
    pub(crate) fn all_of_raw(
        raw: &[RawLogins],
        agents: &[AgentPart],
        part: &PartRef,
    ) -> Result<Vec<Self>, ManifestError> {
        let logins: Vec<Self> = raw
            .iter()
            .map(|login| Self::of_raw(login, agents, part))
            .collect::<Result<_, _>>()?;

        let offering = logins.iter().filter(|rule| rule.offers_log_in());
        if offering.count() > 1 {
            return Err(ManifestError::BadPart {
                part: part.clone(),
                reason: "has more than one `logins` entry with `log_in`"
                    .to_string(),
            });
        }

        Ok(logins)
    }

    fn of_raw(
        raw: &RawLogins,
        agents: &[AgentPart],
        part: &PartRef,
    ) -> Result<Self, ManifestError> {
        let Some(agent) = agents.iter().find(|agent| agent.id() == raw.agent)
        else {
            return Err(ManifestError::BadPart {
                part: part.clone(),
                reason: format!(
                    "reads the logins of `{}`, which is not an agent part of \
                     this plugin",
                    raw.agent
                ),
            });
        };
        if let Some(name) = &raw.folder_env
            && !is_variable_name(name)
        {
            return Err(ManifestError::BadPart {
                part: part.clone(),
                reason: format!("names `{name}`, which is not a variable name"),
            });
        }

        Ok(Self {
            agent: agent.id().to_string(),
            agent_name: agent.name().to_string(),
            folder_env: raw.folder_env.clone(),
            offers_log_in: raw.log_in,
        })
    }
}
