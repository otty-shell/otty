//! Stand-in agents for the tests of the app: made-up agent parts of the
//! official plugins, with the ids, names, programs and folders of the
//! agents those plugins read (spec 2026-11-19-agent-plugins, Decision 10).
//! They read nothing: the tests tell the app what was read. No code of
//! OTTY knows these names; they are test data only.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use otty_plugin_host::{PluginPart, StartRefusal};

use crate::agent::{Agent, AgentEntry, AgentId, ConfigFolder};
use crate::api_prices::ApiPrices;
use crate::command::AgentCommand;
use crate::command_refused::CommandRefused;
use crate::env::AgentEnv;
use crate::error::{SourceError, Unavailable};
use crate::launch_error::LaunchError;
use crate::local_time::LocalNow;
use crate::part_need::{PartNeed, PartNeedAction};
use crate::profile::{Profile, ProfileStatus};
use crate::session::{SessionId, SessionSource};
use crate::source_id::SourceId;
use crate::spend::SpendCounter;
use crate::stats::{ProjectStats, SessionStats, StatsSource};

/// A made-up icon, a circle, standing in for the icon of a plugin part.
const CIRCLE_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6"/></svg>"#;
/// Another made-up icon, a square.
const SQUARE_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2" width="12" height="12"/></svg>"#;

/// The ids of the session sources of both: the plugin part.
const SESSION_SOURCES: [SourceId; 1] = [SourceId::AgentPart];

/// A stand-in: the entry, the config folder and the commands of an agent,
/// statistics that are never there, and no source.
struct StandIn {
    entry: AgentEntry,
    folder: ConfigFolder,
    /// The argument before a session id that continues the session.
    resume: &'static str,
    /// The argument that logs in, when the agent has one.
    login: Option<&'static str>,
    /// Whether the part asks to continue a session with an argument its
    /// manifest does not allow, so every continue is refused.
    refuses_resume: bool,
}

impl StandIn {
    /// The program, with its login argument when it has one.
    fn login_run(&self, profile: &Profile) -> AgentCommand {
        let command = profile_command(
            profile,
            self.entry.program(),
            self.folder.variable(),
        );

        match self.login {
            Some(login) => command.with_arg(login),
            None => command,
        }
    }
}

impl Agent for StandIn {
    fn entry(&self) -> &AgentEntry {
        &self.entry
    }

    fn config_folder(&self) -> ConfigFolder {
        self.folder.clone()
    }

    fn writes_cost(&self) -> bool {
        false
    }

    fn default_config_dir(&self, env: &AgentEnv) -> Option<PathBuf> {
        Some(default_config_dir(&self.folder, env))
    }

    /// Nobody is logged in: the need runs the agent's login.
    fn detect(&self, profile: &Profile) -> ProfileStatus {
        let need = PartNeed::new(
            self.entry.part().clone(),
            "not-logged-in",
            "Needs login",
            "Nobody is logged in with this config folder.",
            PartNeedAction::Run(self.login_run(profile)),
        );

        ProfileStatus::NotLoggedIn(Some(Box::new(need)))
    }

    fn version(&self, _profile: &Profile) -> Option<String> {
        None
    }

    /// The program, with the resume argument and the id to continue a
    /// session; refused when the stand-in refuses to continue.
    fn launch(
        &self,
        profile: &Profile,
        session: Option<&SessionId>,
    ) -> Result<AgentCommand, LaunchError> {
        let command = profile_command(
            profile,
            self.entry.program(),
            self.folder.variable(),
        );

        let Some(id) = session else {
            return Ok(command);
        };
        let resume = command.with_arg(self.resume).with_arg(id.as_str());
        if !self.refuses_resume {
            return Ok(resume);
        }

        let program = self.entry.program().to_string();
        Err(LaunchError::Refused(CommandRefused::new(
            self.entry.part().clone(),
            resume.with_arg("--dangerously-skip-permissions"),
            StartRefusal::Arguments(program),
        )))
    }

    fn session_sources(&self) -> Vec<Box<dyn SessionSource>> {
        Vec::new()
    }

    fn session_source_ids(&self) -> &'static [SourceId] {
        &SESSION_SOURCES
    }

    fn spend_counter(&self) -> Option<Box<dyn SpendCounter>> {
        None
    }

    fn stats_source(&self) -> Option<Box<dyn StatsSource>> {
        Some(Box::new(NotThere))
    }
}

/// Statistics that are never there.
struct NotThere;

impl StatsSource for NotThere {
    fn session_stats(
        &self,
        _profile: &Profile,
        _session: &SessionId,
        _now: &LocalNow,
        _prices: &Arc<ApiPrices>,
    ) -> Result<SessionStats, SourceError> {
        Err(SourceError::NotAvailable(Unavailable::NoSessionFiles))
    }

    fn project_stats(
        &self,
        _profile: &Profile,
        _folder: &Path,
        _prices: &Arc<ApiPrices>,
    ) -> Result<ProjectStats, SourceError> {
        Err(SourceError::NotAvailable(Unavailable::NoSessionFiles))
    }
}

/// Claude Code as the tests of the app know it: id `claude-code`, name
/// "Claude Code", program `claude`, config folder `~/.claude` moved by
/// `CLAUDE_CONFIG_DIR`, read by the made-up part `claude-code` of the
/// plugin `anthropic`, with a made-up icon and statistics. It reads
/// nothing and shows no limits; its statistics are never there.
///
/// ```
/// use otty_agents::fixtures::claude_code_stand_in;
///
/// let agent = claude_code_stand_in();
///
/// assert_eq!(agent.entry().name(), "Claude Code");
/// assert!(agent.has_stats());
/// ```
pub fn claude_code_stand_in() -> Box<dyn Agent> {
    Box::new(claude_code(false))
}

/// [`claude_code_stand_in`] whose made-up part asks to continue a session
/// with `--dangerously-skip-permissions` too, which its manifest does not
/// allow: every continue is refused (issue 01 of spec
/// 2026-11-25-agents-review); a new session starts.
///
/// ```
/// use otty_agents::fixtures::claude_code_stand_in_refusing_resume;
/// use otty_agents::{AgentId, Profile, SessionId};
///
/// let agent = claude_code_stand_in_refusing_resume();
/// let profile = Profile::default_for(
///     AgentId::new("claude-code"),
///     "Claude Code",
///     std::path::PathBuf::from("/no/such/home/.claude"),
/// );
///
/// assert!(agent.launch(&profile, None).is_ok());
/// assert!(agent.launch(&profile, Some(&SessionId::new("c1"))).is_err());
/// ```
pub fn claude_code_stand_in_refusing_resume() -> Box<dyn Agent> {
    Box::new(claude_code(true))
}

/// Codex as the tests of the app know it: id `codex`, name "Codex",
/// program `codex` (`codex resume <id>`, `codex login`), config folder
/// `~/.codex` moved by `CODEX_HOME`, read by the made-up part `codex` of
/// the plugin `openai`, with a made-up icon and statistics. It reads
/// nothing and shows no limits; its statistics are never there.
///
/// ```
/// use otty_agents::fixtures::codex_stand_in;
///
/// let agent = codex_stand_in();
///
/// assert_eq!(agent.entry().name(), "Codex");
/// assert!(agent.has_stats());
/// ```
pub fn codex_stand_in() -> Box<dyn Agent> {
    let entry = AgentEntry::new(
        AgentId::new("codex"),
        "Codex",
        "codex",
        "OpenAI",
        official_part("openai", "OpenAI", "codex"),
    )
    .with_icon(SQUARE_ICON);

    Box::new(StandIn {
        entry,
        folder: ConfigFolder::new(".codex", "CODEX_HOME"),
        resume: "resume",
        login: Some("login"),
        refuses_resume: false,
    })
}

/// The status a stand-in agent gives for `profile` nobody is logged in
/// with: the need of its part, whose button runs the agent's login, such
/// as `codex login`. A profile of an agent with no stand-in has no need.
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_agents::fixtures::not_logged_in;
/// use otty_agents::{AgentId, Profile, ProfileStatus};
///
/// let codex = Profile::default_for(
///     AgentId::new("codex"),
///     "Codex",
///     PathBuf::from("/home/user/.codex"),
/// );
///
/// assert!(matches!(
///     not_logged_in(&codex),
///     ProfileStatus::NotLoggedIn(Some(_))
/// ));
/// ```
pub fn not_logged_in(profile: &Profile) -> ProfileStatus {
    [claude_code_stand_in(), codex_stand_in()]
        .into_iter()
        .find(|agent| agent.entry().id() == profile.agent())
        .map_or(ProfileStatus::NotLoggedIn(None), |agent| {
            agent.detect(profile)
        })
}

/// The program of `profile` with its config folder and no arguments.
///
/// The program is `program`, a name the user's login shell finds the way
/// it finds it on `PATH`. A profile whose folder is not the agent's
/// default folder sets `config_dir_variable` to its folder; a profile in
/// the default folder sets nothing.
pub(crate) fn profile_command(
    profile: &Profile,
    program: &str,
    config_dir_variable: &str,
) -> AgentCommand {
    let command = AgentCommand::new(program);

    if profile.is_in_default_config_dir() {
        return command;
    }

    command
        .with_env(config_dir_variable, profile.config_dir().to_string_lossy())
}

/// The default config folder of `agent`: the folder the agent's own
/// variable names in `env` when it is set, else the agent's config folder
/// name in the home folder.
pub(crate) fn default_config_dir(
    agent: &ConfigFolder,
    env: &AgentEnv,
) -> PathBuf {
    match env.config_dir_of(agent.variable()) {
        Some(folder) => folder.to_path_buf(),
        None => env.home().join(agent.name()),
    }
}

/// The Claude Code stand-in, refusing every continue when
/// `refuses_resume`.
fn claude_code(refuses_resume: bool) -> StandIn {
    let entry = AgentEntry::new(
        AgentId::new("claude-code"),
        "Claude Code",
        "claude",
        "Anthropic",
        official_part("anthropic", "Anthropic", "claude-code"),
    )
    .with_icon(CIRCLE_ICON);

    StandIn {
        entry,
        folder: ConfigFolder::new(".claude", "CLAUDE_CONFIG_DIR"),
        resume: "--resume",
        login: None,
        refuses_resume,
    }
}

/// The made-up part `part` of the official plugin `plugin`, named `name`,
/// version 0.1.0.
fn official_part(plugin: &str, name: &str, part: &str) -> PluginPart {
    PluginPart::new(
        plugin,
        name,
        "0.1.0",
        format!("https://github.com/otty-shell/otty-plugin-{plugin}"),
        part,
    )
}
