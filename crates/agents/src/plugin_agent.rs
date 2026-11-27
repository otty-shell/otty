//! An agent read by an agent part of a plugin (spec
//! 2026-11-19-agent-plugins, Decisions 4 and 6): the part names the
//! agent's default folder and finds the sessions and the answers, and OTTY
//! keeps the generic work, such as walking the spend places. Other folders
//! are profiles only when the user adds them (spec 2026-11-23, Decision
//! 4). The accounts are the provider part's (Decision 5): OTTY no longer
//! asks an agent part for the logins of a profile. The default folder is
//! taken only inside the part's `read` masks (issue 09 of spec
//! 2026-11-25-agents-review), since the provider part of the same plugin
//! reads and writes its `logins` files in a profile's folder.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use otty_plugin_host::agents::agent::{
    Command as PartCommand, ProfilePlace, ProfileStatus as PartStatus,
};
use otty_plugin_host::{AgentPart, PartHealth, PartRef, ProgramInstall};
use otty_plugin_process::{CalledPart, RunningPlugin};

use crate::agent::{Agent, AgentEntry, AgentId, AgentInstall, ConfigFolder};
use crate::command::AgentCommand;
use crate::env::AgentEnv;
use crate::launch_error::LaunchError;
use crate::part_need::{PartNeed, checked_command};
use crate::plugin_sources::PluginSessions;
use crate::plugin_spend::PluginSpend;
use crate::plugin_values::part_profile;
use crate::profile::{Profile, ProfileStatus};
use crate::session::{SessionId, SessionSource};
use crate::source_id::SourceId;
use crate::spend::SpendCounter;
use crate::stats::StatsSource;

/// The ids of the one source of sessions a plugin agent has: its part.
const PLUGIN_SOURCES: [SourceId; 1] = [SourceId::AgentPart];

/// One agent part of a loaded plugin as an [`Agent`]. Its sources, spend
/// counter and statistics call the same part; the app keeps one for the
/// whole run, since its sessions and its spend counter remember what they
/// read.
pub struct PluginAgent {
    part: Arc<CalledPart>,
    entry: AgentEntry,
    tested_version: Option<String>,
    default_folder: Option<PathBuf>,
    folder_variable: String,
    sessions: Arc<PluginSessions>,
    spend: Arc<PluginSpend>,
    writes_cost: Arc<AtomicBool>,
}

impl PluginAgent {
    /// How the part's reads went: Plugins mode pauses and starts it
    /// with this.
    pub fn health(&self) -> &PartHealth {
        self.part.health()
    }

    /// The newest version of the agent the part was checked with, as its
    /// manifest names it.
    pub fn tested_version(&self) -> Option<&str> {
        self.tested_version.as_deref()
    }

    /// The agent part `id` of `plugin`; `None` when the plugin has no such
    /// part. It asks the part for its default folder once, now, and takes
    /// it only inside the part's `read` masks: a folder outside them is
    /// kept on the entry as refused, and the agent has no default
    /// profile, as when the part names none.
    pub fn new(plugin: Arc<RunningPlugin>, id: &str) -> Option<Self> {
        let manifest_part = plugin
            .manifest()
            .agents()
            .iter()
            .find(|part| part.id() == id)?
            .clone();
        let part = Arc::new(CalledPart::new(plugin, PartRef::agent(id)));

        let program = manifest_part.program().unwrap_or(id);
        let keyring_services = manifest_part
            .permissions()
            .keyring()
            .iter()
            .map(|rule| rule.service().to_string())
            .collect();
        let entry = AgentEntry::new(
            AgentId::new(id),
            manifest_part.name(),
            program,
            part.named().name(),
            part.named().clone(),
        )
        .with_keyring_services(keyring_services)
        .with_program_places(program_places(&manifest_part, part.plugin()));
        let entry = match manifest_part.install() {
            Some(install) => entry.with_install(agent_install(install)),
            None => entry,
        };
        let folder_variable = manifest_part
            .permissions()
            .env()
            .first()
            .cloned()
            .unwrap_or_default();

        let (default_folder, entry) = match default_folder(&part) {
            DefaultFolder::Taken(folder) => (Some(folder), entry),
            DefaultFolder::Refused(folder) => {
                (None, entry.with_refused_default_folder(folder))
            },
            DefaultFolder::NotNamed => (None, entry),
        };
        let writes_cost = Arc::new(AtomicBool::new(false));
        let tested_version = manifest_part.tested_version().map(String::from);
        let sessions = Arc::new(PluginSessions::new(Arc::clone(&part)));
        let spend = Arc::new(PluginSpend::new(
            Arc::clone(&part),
            Arc::clone(&sessions),
            tested_version.clone(),
            Arc::clone(&writes_cost),
        ));

        Some(Self {
            part,
            entry,
            tested_version,
            default_folder,
            folder_variable,
            sessions,
            spend,
            writes_cost,
        })
    }

    /// The same agent with the SVG `icon` from the plugin's package.
    pub fn with_icon(mut self, icon: Vec<u8>) -> Self {
        self.entry = self.entry.with_icon(icon);
        self
    }
}

impl Agent for PluginAgent {
    fn entry(&self) -> &AgentEntry {
        &self.entry
    }

    /// The name of the default folder starts the folder proposed for a new
    /// profile; with no default folder, `.` and the part's id does, such as
    /// `~/.example-agent-work`. It is only a proposal the user can change,
    /// never a folder OTTY reads by itself.
    fn config_folder(&self) -> ConfigFolder {
        let name = self
            .default_folder
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!(".{}", self.entry.id().as_str()));

        ConfigFolder::of_plugin(name, self.folder_variable.clone())
    }

    fn writes_cost(&self) -> bool {
        self.writes_cost.load(Ordering::Relaxed)
    }

    fn default_config_dir(&self, _env: &AgentEnv) -> Option<PathBuf> {
        self.default_folder.clone()
    }

    /// The state the part tells, with the need of a profile nobody is
    /// logged in with. A read that failed has no state of its own to tell,
    /// so the profile counts as not logged in, with no need, until the
    /// part answers again.
    fn detect(&self, profile: &Profile) -> ProfileStatus {
        let asked = part_profile(profile);

        let status = self
            .part
            .read("detect", |batch| batch.agent()?.detect(&asked));

        match status {
            Ok(PartStatus::Found) => ProfileStatus::Connected,
            Ok(PartStatus::NotLoggedIn(need)) => ProfileStatus::NotLoggedIn(
                PartNeed::of_called_part(&self.part, &need)
                    .map(|need| need.about_profile(profile.config_dir()))
                    .map(Box::new),
            ),
            Err(_) => ProfileStatus::NotLoggedIn(None),
        }
    }

    fn version(&self, profile: &Profile) -> Option<String> {
        let asked = part_profile(profile);

        self.part
            .read("version", |batch| batch.agent()?.version(&asked))
            .ok()
            .flatten()
    }

    /// The part's command, checked against its `starts` rules. A read
    /// that fails falls back to the agent's own program with no argument
    /// and no variable, checked the same way: OTTY starts only what the
    /// manifest declares, and nothing while the plugin process can not be
    /// reached.
    fn launch(
        &self,
        profile: &Profile,
        session: Option<&SessionId>,
    ) -> Result<AgentCommand, LaunchError> {
        let asked = part_profile(profile);
        let session = session.map(SessionId::as_str);

        let command = self
            .part
            .read("launch", |batch| batch.agent()?.launch(&asked, session));

        let command = command.unwrap_or_else(|_| PartCommand {
            program: self.entry.program().to_string(),
            args: Vec::new(),
            env: Vec::new(),
        });
        checked_command(&self.part, &command)
    }

    /// Calls of every part of the plugin that start the program now start
    /// it from `place`.
    fn start_program_from(&self, place: Option<PathBuf>) {
        self.part
            .plugin()
            .set_program_path(self.entry.program(), place);
    }

    fn program_to_start(&self) -> String {
        self.part.plugin().program_to_start(self.entry.program())
    }

    fn session_sources(&self) -> Vec<Box<dyn SessionSource>> {
        vec![Box::new(Arc::clone(&self.sessions))]
    }

    fn session_source_ids(&self) -> &'static [SourceId] {
        &PLUGIN_SOURCES
    }

    fn spend_counter(&self) -> Option<Box<dyn SpendCounter>> {
        Some(Box::new(Arc::clone(&self.spend)))
    }

    fn stats_source(&self) -> Option<Box<dyn StatsSource>> {
        Some(Box::new(Arc::clone(&self.spend)))
    }
}

/// The default profile folder an agent part named, as OTTY takes it.
#[derive(Debug, PartialEq, Eq)]
enum DefaultFolder {
    /// Inside the part's `read` masks: the folder of the default profile.
    Taken(PathBuf),
    /// Outside them: there is no default profile, and a need names it.
    Refused(PathBuf),
    /// The part marked no place as the default one, or did not answer:
    /// there is no default profile.
    NotNamed,
}

/// The default folder `part` names, asked once, checked against the
/// part's `read` masks.
fn default_folder(part: &CalledPart) -> DefaultFolder {
    let places = part.read("profiles", |batch| batch.agent()?.profiles());

    checked_default_folder(places.ok().as_deref(), |folder| {
        part.plugin().reads_whole_folder(part.part(), folder)
    })
}

/// The default folder of the places a part gave, `None` when the read
/// failed: taken when `is_inside_read_masks` holds it, else refused.
fn checked_default_folder(
    places: Option<&[ProfilePlace]>,
    is_inside_read_masks: impl Fn(&Path) -> bool,
) -> DefaultFolder {
    let Some(place) = places.and_then(default_place) else {
        return DefaultFolder::NotNamed;
    };

    let folder = PathBuf::from(&place.folder);
    match is_inside_read_masks(&folder) {
        true => DefaultFolder::Taken(folder),
        false => DefaultFolder::Refused(folder),
    }
}

/// The default place of `places`: the one marked default. Any other place
/// the part gives is left out (spec 2026-11-23, Decision 4).
fn default_place(places: &[ProfilePlace]) -> Option<&ProfilePlace> {
    places.iter().find(|place| place.is_default)
}

/// The program places of `part` on the computer `plugin` sees.
fn program_places(part: &AgentPart, plugin: &RunningPlugin) -> Vec<PathBuf> {
    part.program_places()
        .iter()
        .filter_map(|place| place.path_on(plugin.env()))
        .collect()
}

/// How the manifest says the agent's program is installed.
fn agent_install(install: &ProgramInstall) -> AgentInstall {
    let command = install.command().split_first().map(|(program, args)| {
        args.iter()
            .fold(AgentCommand::new(program.as_str()), |command, arg| {
                command.with_arg(arg.as_str())
            })
    });

    AgentInstall::new(command, install.page().map(String::from))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use otty_plugin_host::StartRefusal;

    use super::*;
    use crate::part_need::PartNeedAction;
    use crate::profile_list::{profile_status, profiles};
    use crate::saved_profiles::SavedProfiles;
    #[cfg(unix)]
    use crate::testing::write_program;
    use crate::testing::{
        NOW, TemplateHome, answer_line, edited, example_manifest, meta_line,
        write_file,
    };

    const AGENT: &str = "example-agent";

    fn agent(home: &TemplateHome) -> PluginAgent {
        PluginAgent::new(home.plugin(), AGENT).expect("the agent part")
    }

    #[test]
    fn the_entry_comes_from_the_manifest_and_names_the_plugin() {
        let home = TemplateHome::new();

        let agent = agent(&home);

        let entry = agent.entry();
        assert_eq!(entry.id().as_str(), AGENT);
        assert_eq!(entry.name(), "Example Agent");
        assert_eq!(entry.program(), "example-agent");
        assert_eq!(entry.provider_name(), "Example");
        let part = entry.part();
        assert!(entry.keyring_services().is_empty());
        assert_eq!((part.plugin(), part.part()), ("example", AGENT));
        assert_eq!(agent.tested_version(), Some("1.4.2"));
    }

    /// Spec 2026-11-23, Decision 4: the default profile is the part's
    /// default folder, and another folder of the agent with a session is
    /// no profile.
    #[test]
    fn the_only_profile_is_the_default_folder_of_the_part() {
        let home = TemplateHome::new();
        home.write_session(
            ".example-agent-work",
            "w1.jsonl",
            &[meta_line("/p"), answer_line("w1", NOW, 1)],
            NOW,
        );
        let agents: Vec<Box<dyn Agent>> = vec![Box::new(agent(&home))];
        let env = AgentEnv::new(home.home().to_path_buf());

        let list = profiles(&agents, &env, &SavedProfiles::default(), |_| true);

        let listed: Vec<_> = list
            .iter()
            .map(|profile| (profile.name(), profile.config_dir().to_path_buf()))
            .collect();
        assert_eq!(listed, [("Example Agent", home.folder())]);
        assert_eq!(agents[0].config_folder().name(), ".example-agent");
        assert_eq!(agents[0].config_folder().variable(), "EXAMPLE_AGENT_HOME");
    }

    fn place(folder: &str, is_default: bool) -> ProfilePlace {
        ProfilePlace {
            folder: folder.to_string(),
            is_default,
        }
    }

    /// Issue 09 of spec 2026-11-25-agents-review: the part names `~/.ssh`
    /// as its default folder, which its `read` masks do not hold. OTTY
    /// does not take it: the agent has no default profile, no folder
    /// `~/.<id>` is guessed, and the entry keeps the refused folder for
    /// the need that names it.
    #[test]
    fn a_default_folder_outside_the_read_masks_is_refused() {
        let home = TemplateHome::new();
        let ssh = home.home().join(".ssh");
        write_file(&ssh.join("id_ed25519"), "made-up secret");
        let manifest = edited(
            &example_manifest(),
            r#"read = ["~/.example-agent*/**", "{EXAMPLE_AGENT_HOME}/**"]"#,
            r#"read = ["~/.example-agent*/**"]"#,
        );
        let plugin =
            home.plugin_with_vars(&manifest, &[("EXAMPLE_AGENT_HOME", &ssh)]);
        let agents: Vec<Box<dyn Agent>> = vec![Box::new(
            PluginAgent::new(plugin, AGENT).expect("the agent part"),
        )];
        let env = AgentEnv::new(home.home().to_path_buf());

        let list = profiles(&agents, &env, &SavedProfiles::default(), |_| true);

        assert_eq!(list, []);
        assert_eq!(agents[0].default_config_dir(&env), None);
        assert_eq!(
            agents[0].entry().refused_default_folder(),
            Some(ssh.as_path())
        );
        assert_eq!(agents[0].config_folder().name(), ".example-agent");
    }

    /// Issue 09: OTTY takes the default place the part marks only inside
    /// its `read` masks; with no answer or no place marked there is no
    /// default folder, and no folder is guessed.
    #[test]
    fn the_default_folder_is_taken_only_inside_the_read_masks() {
        let own = [place("/home/dev/.example-agent", true)];
        let ssh = [place("/home/dev/.ssh", true)];
        let unmarked = [place("/home/dev/.example-agent-work", false)];
        let is_inside =
            |folder: &Path| folder == Path::new("/home/dev/.example-agent");

        let taken = checked_default_folder(Some(&own), is_inside);
        let refused = checked_default_folder(Some(&ssh), is_inside);
        let none_marked = checked_default_folder(Some(&unmarked), is_inside);
        let no_answer = checked_default_folder(None, is_inside);

        assert_eq!(
            taken,
            DefaultFolder::Taken(PathBuf::from("/home/dev/.example-agent"))
        );
        assert_eq!(
            refused,
            DefaultFolder::Refused(PathBuf::from("/home/dev/.ssh"))
        );
        assert_eq!(none_marked, DefaultFolder::NotNamed);
        assert_eq!(no_answer, DefaultFolder::NotNamed);
    }

    /// Spec 2026-11-23, Decision 4: OTTY takes the place the part marks
    /// as the default one, wherever it is in the list, and no other.
    #[test]
    fn the_default_place_is_the_one_marked_default_only() {
        let marked = [
            place("/home/dev/.example-agent-work", false),
            place("/home/dev/.example-agent", true),
        ];
        let unmarked = [place("/home/dev/.example-agent-work", false)];

        let default = default_place(&marked);
        let none = default_place(&unmarked);

        assert_eq!(
            default.map(|place| place.folder.as_str()),
            Some("/home/dev/.example-agent")
        );
        assert!(none.is_none());
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 2: a
    /// profile with a key is connected, with no word on whose key it is.
    #[test]
    fn a_profile_with_a_key_is_connected_and_tells_its_version() {
        let home = TemplateHome::new();
        let agent = agent(&home);

        let status = agent.detect(&home.profile());
        let version = agent.version(&home.profile());

        assert_eq!(status, ProfileStatus::Connected);
        assert_eq!(version.as_deref(), Some("1.4.2"));
    }

    /// Issue 32: the places and the install come from the manifest, the
    /// places made concrete for this home.
    #[test]
    fn the_entry_has_the_program_places_and_the_install_of_the_manifest() {
        let home = TemplateHome::new();

        let agent = agent(&home);

        let entry = agent.entry();
        assert_eq!(
            entry.program_places(),
            [home.home().join(".example/bin/example-agent")]
        );
        let install = entry.install().expect("an install");
        assert_eq!(
            install.command(),
            Some(
                &AgentCommand::new("sh")
                    .with_arg("-c")
                    .with_arg("curl -fsSL https://example.com/install.sh | sh")
            )
        );
        assert_eq!(install.page(), Some("https://example.com/docs/install"));
    }

    /// Issue 32: the login shell does not find `example-agent`, but the
    /// installer put it at `~/.example/bin/example-agent`. OTTY finds it
    /// there and starts it by that path for a session, for the login a
    /// need runs and for the version.
    #[cfg(unix)]
    #[test]
    fn a_program_at_a_program_place_is_started_by_its_full_path() {
        let home = TemplateHome::new();
        let place = home.home().join(".example/bin/example-agent");
        write_program(&place);
        let logged_out = home.home().join(".example-agent-work");
        write_file(&logged_out.join("state.json"), "{}");
        let work = Profile::added(AgentId::new(AGENT), "Work", logged_out);
        let agent = agent(&home);
        let full_path = place.display().to_string();

        let status = profile_status(&agent, &home.profile(), |_| false);
        let launch = agent.launch(&home.profile(), None).expect("allowed");
        let need = agent.detect(&work);

        assert!(matches!(status, ProfileStatus::Connected));
        assert_eq!(launch.program(), full_path);
        assert_eq!(agent.program_to_start(), full_path);
        let ProfileStatus::NotLoggedIn(Some(need)) = need else {
            panic!("a login need, not {need:?}");
        };
        let PartNeedAction::Run(login) = need.action() else {
            panic!("a command to run, not {:?}", need.action());
        };
        assert_eq!(login.program(), full_path);
        assert_eq!(login.args(), ["login"]);
    }

    /// Issue 32: the name comes first: a program the login shell finds is
    /// started by its name, even with a copy at a program place.
    #[cfg(unix)]
    #[test]
    fn a_program_the_login_shell_finds_is_started_by_its_name() {
        let home = TemplateHome::new();
        write_program(&home.home().join(".example/bin/example-agent"));
        let agent = agent(&home);
        let _ = profile_status(&agent, &home.profile(), |_| false);

        let status = profile_status(&agent, &home.profile(), |program| {
            program == "example-agent"
        });

        assert!(matches!(status, ProfileStatus::Connected));
        let launch = agent.launch(&home.profile(), None).expect("allowed");
        assert_eq!(launch.program(), AGENT);
        assert_eq!(agent.program_to_start(), AGENT);
    }

    /// Issue 32: with no program at its places either, the profile says
    /// its program is not found, and nothing starts by a path.
    #[test]
    fn a_program_found_nowhere_is_not_found() {
        let home = TemplateHome::new();
        let agent = agent(&home);

        let status = profile_status(&agent, &home.profile(), |_| false);

        assert_eq!(status, ProfileStatus::ProgramNotFound);
        assert_eq!(agent.program_to_start(), AGENT);
    }

    #[test]
    fn an_added_profile_launches_with_its_folder() {
        let home = TemplateHome::new();
        let agent = agent(&home);
        let work = Profile::added(
            AgentId::new(AGENT),
            "Work",
            home.home().join(".example-agent-work"),
        );

        let command = agent
            .launch(&work, Some(&SessionId::new("w1")))
            .expect("allowed");

        assert_eq!(command.program(), "example-agent");
        assert_eq!(command.args(), ["--resume", "w1"]);
        assert_eq!(
            command.env(),
            [(
                "EXAMPLE_AGENT_HOME".to_string(),
                work.config_dir().display().to_string()
            )]
        );
    }

    /// Issue 01 of spec 2026-11-25-agents-review: a launch command the
    /// part's manifest does not declare runs nothing. It is refused with
    /// the part, the command as the part gave it and what did not match;
    /// a command its rules declare still starts.
    #[test]
    fn a_launch_its_manifest_does_not_allow_is_refused() {
        let home = TemplateHome::new();
        let manifest = edited(
            &example_manifest(),
            "args = [\"--resume\", \"*\"]",
            "args = [\"--continue\", \"*\"]",
        );
        let agent =
            PluginAgent::new(home.plugin_with_manifest(&manifest), AGENT)
                .expect("the agent part");

        let new = agent.launch(&home.profile(), None);
        let resume = agent.launch(&home.profile(), Some(&SessionId::new("w1")));

        assert_eq!(new, Ok(AgentCommand::new(AGENT)));
        let Err(LaunchError::Refused(refused)) = resume else {
            panic!("a refused command");
        };
        assert_eq!(refused.part().plugin(), "example");
        assert_eq!(refused.part().part(), AGENT);
        assert_eq!(
            refused.command(),
            &AgentCommand::new(AGENT).with_arg("--resume").with_arg("w1")
        );
        assert_eq!(
            refused.reason(),
            &StartRefusal::Arguments(String::from(AGENT))
        );
    }

    /// `agent` with its part paused: three reads in a row failed, so its
    /// next `launch` call fails too.
    fn paused(agent: PluginAgent) -> PluginAgent {
        for _ in 0..otty_plugin_host::PAUSE_AFTER {
            let _ = agent.part.read("made-up failure", |_| {
                Err::<(), _>(otty_plugin_host::CallError::UnknownPart(
                    PartRef::agent("gone"),
                ))
            });
        }
        assert!(agent.health().is_paused());

        agent
    }

    /// Issue 01: when the part's `launch` call fails, OTTY falls back to
    /// the agent's own program with nothing more, and starts even that
    /// only when a `starts` rule declares it.
    #[test]
    fn the_fallback_of_a_failed_launch_starts_only_when_declared() {
        let home = TemplateHome::new();
        let without_bare = edited(
            &example_manifest(),
            "args = []\nenv = [\"EXAMPLE_AGENT_HOME\"]",
            "args = [\"--new\"]\nenv = [\"EXAMPLE_AGENT_HOME\"]",
        );
        let declared = paused(
            PluginAgent::new(home.plugin(), AGENT).expect("the agent part"),
        );
        let undeclared = paused(
            PluginAgent::new(home.plugin_with_manifest(&without_bare), AGENT)
                .expect("the agent part"),
        );

        let started = declared.launch(&home.profile(), None);
        let refused = undeclared.launch(&home.profile(), None);

        assert_eq!(started, Ok(AgentCommand::new(AGENT)));
        let Err(LaunchError::Refused(refused)) = refused else {
            panic!("a refused command");
        };
        assert_eq!(refused.command(), &AgentCommand::new(AGENT));
        assert_eq!(
            refused.reason(),
            &StartRefusal::Arguments(String::from(AGENT))
        );
    }

    /// Issue 01: the command of a need is checked as it comes: a login the
    /// rules do not declare becomes a refused command on the profile's
    /// page, with the part's title, and nothing to run.
    #[test]
    fn a_login_need_its_manifest_does_not_allow_is_refused() {
        let home = TemplateHome::new();
        let manifest = edited(
            &example_manifest(),
            "args = [\"login\"]\nenv = [\"EXAMPLE_AGENT_HOME\"]",
            "args = [\"login\"]",
        );
        let agent =
            PluginAgent::new(home.plugin_with_manifest(&manifest), AGENT)
                .expect("the agent part");
        let logged_out = home.home().join(".example-agent-work");
        write_file(&logged_out.join("state.json"), "{}");
        let work = Profile::added(AgentId::new(AGENT), "Work", logged_out);

        let status = agent.detect(&work);

        let ProfileStatus::NotLoggedIn(Some(need)) = status else {
            panic!("a login need, not {status:?}");
        };
        let PartNeedAction::Refused(refused) = need.action() else {
            panic!("a refused command, not {:?}", need.action());
        };
        assert_eq!(need.profile(), Some(work.config_dir()));
        assert_eq!(
            refused.reason(),
            &StartRefusal::Variable(String::from("EXAMPLE_AGENT_HOME"))
        );
        assert_eq!(
            refused.command(),
            &AgentCommand::new(AGENT).with_arg("login").with_env(
                "EXAMPLE_AGENT_HOME",
                work.config_dir().display().to_string()
            )
        );
    }

    #[test]
    fn the_sessions_come_from_the_part() {
        let home = TemplateHome::new();
        home.write_session(
            ".example-agent",
            "s1.jsonl",
            &[meta_line("/home/dev/shop"), answer_line("a1", NOW, 1)],
            NOW,
        );
        let agent = agent(&home);

        let sources = agent.session_sources();
        let sessions = sources[0].sessions(&home.profile()).expect("listed");

        assert_eq!(sources[0].id(), SourceId::AgentPart);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id().as_str(), "s1");
        assert_eq!(
            sessions[0].folder(),
            std::path::Path::new("/home/dev/shop")
        );
    }

    /// Issue 25: a file whose size and change time did not change is not
    /// read again, a changed one is, and a deleted one drops its session.
    #[test]
    fn the_sessions_of_unchanged_files_are_kept_and_of_deleted_ones_dropped() {
        let home = TemplateHome::new();
        let lines = |cwd: &str| [meta_line(cwd), answer_line("a1", NOW, 1)];
        home.write_session(".example-agent", "s1.jsonl", &lines("/p/one"), NOW);
        home.write_session(".example-agent", "s2.jsonl", &lines("/p/two"), NOW);
        let agent = agent(&home);
        let sources = agent.session_sources();
        let folders = || {
            let sessions =
                sources[0].sessions(&home.profile()).expect("listed");
            sessions
                .iter()
                .map(|session| session.folder().display().to_string())
                .collect::<Vec<_>>()
        };

        let first = folders();
        home.write_session(".example-agent", "s1.jsonl", &lines("/p/new"), NOW);
        let same_stamp = folders();
        home.write_session(
            ".example-agent",
            "s1.jsonl",
            &lines("/p/new"),
            NOW + 1,
        );
        std::fs::remove_file(home.folder().join("sessions/s2.jsonl"))
            .expect("remove s2");
        let changed = folders();

        assert_eq!(first, ["/p/one", "/p/two"]);
        assert_eq!(same_stamp, ["/p/one", "/p/two"]);
        assert_eq!(changed, ["/p/new"]);
    }
}
