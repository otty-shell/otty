//! The list of profiles the mode shows: the default profile of each known
//! agent with the user's changes, then the profiles the user added, and
//! the state of each. OTTY looks for no other folder of an agent (spec
//! 2026-11-23, Decision 4).

use std::path::{Path, PathBuf};

use crate::agent::{Agent, AgentId, agent_of};
use crate::profile::{Profile, ProfileStatus};
use crate::profile_check::free_profile_name;
use crate::program_place::ProgramPlace;

/// What the user changed in the default profile of one agent. A part that
/// is `None` keeps the default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultProfileChanges {
    agent: AgentId,
    name: Option<String>,
    config_dir: Option<PathBuf>,
}

impl DefaultProfileChanges {
    /// The agent whose default profile is changed.
    pub fn agent(&self) -> &AgentId {
        &self.agent
    }

    /// The name the user gave the profile.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The config folder the user moved the profile to.
    pub fn config_dir(&self) -> Option<&Path> {
        self.config_dir.as_deref()
    }

    /// No changes yet to the default profile of `agent`.
    ///
    /// ```
    /// use otty_agents::{AgentId, DefaultProfileChanges};
    ///
    /// let changes = DefaultProfileChanges::new(AgentId::new("coder"))
    ///     .with_name("Coder (Home)");
    ///
    /// assert_eq!(changes.name(), Some("Coder (Home)"));
    /// assert_eq!(changes.config_dir(), None);
    /// ```
    pub fn new(agent: AgentId) -> Self {
        Self {
            agent,
            name: None,
            config_dir: None,
        }
    }

    /// The same changes with a new name.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The same changes with a new config folder.
    pub fn with_config_dir(mut self, config_dir: PathBuf) -> Self {
        self.config_dir = Some(config_dir);
        self
    }
}

/// The profiles to show: for each agent of `agents` its default profile
/// with the user's changes from `default_changes`, then the profiles the
/// user added, `added`, in the order they were added (spec 2026-11-23,
/// Decision 4). No other folder of an agent is a profile until the user
/// adds it. The profiles the user hid are in the list too: the app sets
/// them apart, so that it can list them on request.
///
/// The default profile's folder is the agent's default config folder,
/// unless the user moved it. A default profile is left out when its
/// folder does not exist and its program is not found either: then the
/// agent is not installed. `is_program_found` says whether the program of
/// an agent, given by its id, was found, by its name or at one of the
/// agent's program places, as the app found it with
/// [`find_program`](crate::find_program). An added profile of an agent not
/// in `agents` is left out.
///
/// Each profile knows whether its folder is the agent's default folder, so
/// its commands set the agent's config folder variable only when it is
/// not.
///
/// No two profiles have one name, in any letter case. A default profile
/// the user did not name is named after its agent, or, when another
/// profile has that name, after its agent with the first free number,
/// such as "Codex 2". Two names the user gave stay as they are, even the
/// same: the user renames one.
///
/// ```
/// use std::path::Path;
///
/// use otty_agents::fixtures::codex_stand_in;
/// use otty_agents::profiles;
///
/// let agents = [codex_stand_in(Path::new("/no/such/home"))];
///
/// let list = profiles(&agents, &[], &[], |agent| agent.as_str() == "codex");
///
/// assert_eq!(list.len(), 1);
/// assert_eq!(list[0].name(), "Codex");
/// ```
pub fn profiles(
    agents: &[Box<dyn Agent>],
    default_changes: &[DefaultProfileChanges],
    added: &[Profile],
    is_program_found: impl Fn(&AgentId) -> bool,
) -> Vec<Profile> {
    let mut list = Vec::new();

    for agent in agents {
        let changes = default_changes
            .iter()
            .find(|changes| changes.agent() == agent.entry().id());
        let Some(profile) = default_profile(agent.as_ref(), changes) else {
            continue;
        };

        let is_installed = profile.config_dir().is_dir()
            || is_program_found(agent.entry().id());
        if is_installed {
            list.push(profile);
        }
    }

    for profile in added {
        if let Some(agent) = agent_of(agents, profile.agent()) {
            let default_dir = agent.default_config_dir();
            list.push(
                profile
                    .clone()
                    .with_agent_default_dir(default_dir.as_deref()),
            );
        }
    }

    give_default_profiles_free_names(&mut list, default_changes);
    list
}

/// The state of `profile` of `agent`, whose program is at `program`, as
/// [`find_program`](crate::find_program) found it. The app tells the agent where its program
/// is with [`Agent::start_program_from`] before it asks, so what the agent
/// asks of the user, such as a login, starts the program from there (issue
/// 32). A program found nowhere is "program not found". Then OTTY checks
/// that the config folder is there: only a folder that is not there is
/// "folder not found", and the agent is not asked about it. An empty
/// folder is there: the agent checks the rest and says what it needs, such
/// as a login, or that it needs nothing (issue 12 of spec
/// 2026-11-23-accounts-apart-from-profiles).
///
/// ```
/// use std::path::{Path, PathBuf};
///
/// use otty_agents::fixtures::codex_stand_in;
/// use otty_agents::{
///     AgentId, Profile, ProfileStatus, ProgramPlace, profile_status,
/// };
///
/// let profile = Profile::default_for(
///     AgentId::new("codex"),
///     "Codex",
///     PathBuf::from("/no/such/home/.codex"),
/// );
///
/// let status = profile_status(
///     codex_stand_in(Path::new("/no/such/home")).as_ref(),
///     &profile,
///     &ProgramPlace::Nowhere,
/// );
///
/// assert_eq!(status, ProfileStatus::ProgramNotFound);
/// ```
pub fn profile_status(
    agent: &dyn Agent,
    profile: &Profile,
    program: &ProgramPlace,
) -> ProfileStatus {
    if !program.is_found() {
        return ProfileStatus::ProgramNotFound;
    }
    if !profile.config_dir().is_dir() {
        return ProfileStatus::ConfigDirNotFound;
    }

    agent.detect(profile)
}

/// The default profile of `agent` with the user's `changes`, if any;
/// `None` when the agent has no default folder, so no default profile.
fn default_profile(
    agent: &dyn Agent,
    changes: Option<&DefaultProfileChanges>,
) -> Option<Profile> {
    let entry = agent.entry();
    let default_dir = agent.default_config_dir()?;

    let Some(changes) = changes else {
        return Some(Profile::default_for(
            entry.id().clone(),
            entry.name(),
            default_dir,
        ));
    };

    let name = changes.name().unwrap_or(entry.name());
    let config_dir = changes.config_dir().unwrap_or(&default_dir);
    let profile = Profile::default_for(
        entry.id().clone(),
        name,
        config_dir.to_path_buf(),
    )
    .with_agent_default_dir(Some(&default_dir));
    Some(profile)
}

/// Make the name of each default profile of `list` that is named after its
/// agent, as the user did not name it in `default_changes`, free of the
/// names of the other profiles. The names the user gave stay, and of two
/// default profiles named after agents with one name the earlier one keeps
/// it.
fn give_default_profiles_free_names(
    list: &mut [Profile],
    default_changes: &[DefaultProfileChanges],
) {
    let is_named_by_user = |profile: &Profile| {
        !profile.is_default()
            || default_changes.iter().any(|changes| {
                changes.agent() == profile.agent() && changes.name().is_some()
            })
    };

    for index in 0..list.len() {
        if is_named_by_user(&list[index]) {
            continue;
        }

        let taken: Vec<&str> = list
            .iter()
            .enumerate()
            .filter(|&(other, profile)| {
                other < index || (other > index && is_named_by_user(profile))
            })
            .map(|(_, profile)| profile.name())
            .collect();
        let name = free_profile_name(list[index].name(), &taken);

        list[index].rename(name);
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::agent::AgentEntry;
    use crate::command::AgentCommand;
    use crate::profile::ProfileId;
    use crate::testing::{
        MockAgent, TempDir, made_up_part, mock_entry, test_agents, write_file,
    };

    fn codex_id() -> AgentId {
        AgentId::new("codex")
    }

    fn copy_id() -> AgentId {
        AgentId::new("codex-copy")
    }

    fn make_dir(path: &Path) -> PathBuf {
        std::fs::create_dir_all(path).expect("create test folder");
        path.to_path_buf()
    }

    fn no_program(_agent: &AgentId) -> bool {
        false
    }

    #[test]
    fn a_default_profile_is_in_the_default_folder_in_the_home_folder() {
        let temp = TempDir::new();
        let codex_dir = make_dir(&temp.path().join(".codex"));
        let agents = test_agents(temp.path());

        let list = profiles(&agents, &[], &[], no_program);

        assert_eq!(
            list,
            [Profile::default_for(codex_id(), "Codex", codex_dir)]
        );
        assert_eq!(
            agents[0].launch(&list[0], None).expect("allowed"),
            AgentCommand::new("codex")
        );
    }

    #[test]
    fn a_default_profile_with_no_folder_is_shown_when_its_program_is_found() {
        let temp = TempDir::new();
        let agents = test_agents(temp.path());

        let list = profiles(&agents, &[], &[], |agent| *agent == codex_id());

        assert_eq!(
            list,
            [Profile::default_for(
                codex_id(),
                "Codex",
                temp.path().join(".codex")
            )]
        );
    }

    #[test]
    fn the_users_changes_apply_to_the_default_profile() {
        let temp = TempDir::new();
        make_dir(&temp.path().join(".codex"));
        let moved_dir = make_dir(&temp.path().join("data/codex"));
        let agents = test_agents(temp.path());
        let changes = [DefaultProfileChanges::new(codex_id())
            .with_name("Codex (Home)")
            .with_config_dir(moved_dir.clone())];

        let list = profiles(&agents, &changes, &[], no_program);

        let expected =
            Profile::default_for(codex_id(), "Codex (Home)", moved_dir.clone())
                .with_agent_default_dir(Some(&temp.path().join(".codex")));
        assert_eq!(list, [expected]);
        assert_eq!(
            agents[0].launch(&list[0], None).expect("allowed"),
            AgentCommand::new("codex")
                .with_env("CODEX_HOME", moved_dir.to_string_lossy())
        );
    }

    #[test]
    fn a_changed_default_profile_of_an_agent_not_installed_is_left_out() {
        let temp = TempDir::new();
        let agents = test_agents(temp.path());
        let changes = [
            DefaultProfileChanges::new(codex_id()).with_name("Codex (Home)")
        ];

        let list = profiles(&agents, &changes, &[], no_program);

        assert!(list.is_empty());
    }

    #[test]
    fn added_profiles_come_after_the_default_ones_in_their_order() {
        let temp = TempDir::new();
        let codex_dir = make_dir(&temp.path().join(".codex"));
        let agents = test_agents(temp.path());
        let codex_work = Profile::added(
            ProfileId::new("codex-work"),
            codex_id(),
            "Codex (Work)",
            temp.path().join(".codex-work"),
        );
        let codex_home = Profile::added(
            ProfileId::new("codex-home"),
            codex_id(),
            "Codex (Home)",
            temp.path().join(".codex-home"),
        );
        let future = Profile::added(
            ProfileId::new("future"),
            AgentId::new("future-agent"),
            "Future",
            temp.path().join(".future"),
        );
        let added = [codex_work.clone(), future, codex_home.clone()];

        let list = profiles(&agents, &[], &added, no_program);

        assert_eq!(
            list,
            [
                Profile::default_for(codex_id(), "Codex", codex_dir),
                codex_work,
                codex_home,
            ]
        );
    }

    /// The owner's rule of 2026-12-01: no two profiles have one name, in
    /// any letter case. The default profile is named after its agent by
    /// OTTY, so it makes way for the name the user gave.
    #[test]
    fn a_default_profile_takes_a_number_when_a_profile_has_its_name() {
        let temp = TempDir::new();
        let codex_dir = make_dir(&temp.path().join(".codex"));
        let agents = test_agents(temp.path());
        let work = Profile::added(
            ProfileId::new("codex-work"),
            codex_id(),
            "codex",
            temp.path().join(".codex-work"),
        );

        let list =
            profiles(&agents, &[], std::slice::from_ref(&work), no_program);

        assert_eq!(
            list,
            [Profile::default_for(codex_id(), "Codex 2", codex_dir), work]
        );
    }

    /// Two plugins may name their agents alike: the default profile of
    /// the later agent takes the first number no profile has.
    #[test]
    fn of_two_agents_with_one_name_the_later_default_profile_takes_a_number() {
        let temp = TempDir::new();
        let codex_dir = make_dir(&temp.path().join(".codex"));
        let copy_dir = make_dir(&temp.path().join(".codex-copy"));
        let mut copy = MockAgent::new();
        copy.expect_entry().return_const(AgentEntry::new(
            copy_id(),
            "Codex",
            "codex-copy",
            "Made-up Labs",
            made_up_part("codex-copy"),
        ));
        copy.expect_default_config_dir()
            .return_const(Some(copy_dir.clone()));
        let mut agents = test_agents(temp.path());
        agents.push(Box::new(copy));
        let taken = Profile::added(
            ProfileId::new("codex-work"),
            codex_id(),
            "Codex 2",
            temp.path().join(".codex-work"),
        );

        let list =
            profiles(&agents, &[], std::slice::from_ref(&taken), no_program);

        assert_eq!(
            list,
            [
                Profile::default_for(codex_id(), "Codex", codex_dir),
                Profile::default_for(copy_id(), "Codex 3", copy_dir),
                taken,
            ]
        );
    }

    /// Two equal names the user gave, kept from before the rule, stay as
    /// they are: the user renames one of them.
    #[test]
    fn equal_names_the_user_gave_stay_as_they_are() {
        let temp = TempDir::new();
        let codex_dir = make_dir(&temp.path().join(".codex"));
        let agents = test_agents(temp.path());
        let changes =
            [DefaultProfileChanges::new(codex_id()).with_name("Work")];
        let work = Profile::added(
            ProfileId::new("codex-work"),
            codex_id(),
            "work",
            temp.path().join(".codex-work"),
        );

        let list = profiles(
            &agents,
            &changes,
            std::slice::from_ref(&work),
            no_program,
        );

        assert_eq!(
            list,
            [Profile::default_for(codex_id(), "Work", codex_dir), work]
        );
    }

    #[test]
    fn an_added_profile_in_the_agents_default_folder_sets_no_variable() {
        let temp = TempDir::new();
        let moved_dir = make_dir(&temp.path().join("data/codex"));
        let agents = test_agents(temp.path());
        let changes = [
            DefaultProfileChanges::new(codex_id()).with_config_dir(moved_dir)
        ];
        let added = [Profile::added(
            ProfileId::new("codex-old"),
            codex_id(),
            "Codex (Old)",
            temp.path().join(".codex"),
        )];

        let list = profiles(&agents, &changes, &added, no_program);

        let commands: Vec<_> = list
            .iter()
            .map(|profile| agents[0].launch(profile, None).expect("allowed"))
            .collect();
        assert_eq!(
            commands,
            [
                AgentCommand::new("codex").with_env(
                    "CODEX_HOME",
                    temp.path().join("data/codex").to_string_lossy()
                ),
                AgentCommand::new("codex"),
            ]
        );
    }

    /// A Codex session file and a Codex login in `config_dir`, made up.
    fn codex_session_and_login(config_dir: &Path) {
        write_file(
            &config_dir.join(
                "sessions/2026/11/19/rollout-2026-11-19T10-00-00-made-up.jsonl",
            ),
            r#"{"type":"session_meta","payload":{"id":"made-up","cwd":"/work"}}"#,
        );
        write_file(&config_dir.join("auth.json"), "{}");
    }

    /// Spec 2026-11-23, Decision 4: OTTY does not look for other folders
    /// of the agent in the home folder, even ones with a login and a
    /// session.
    #[test]
    fn an_extra_folder_of_the_agent_is_not_a_profile() {
        let temp = TempDir::new();
        let codex_dir = make_dir(&temp.path().join(".codex"));
        codex_session_and_login(&temp.path().join(".codex-work"));
        codex_session_and_login(&temp.path().join(".codex_old"));
        let agents = test_agents(temp.path());

        let list = profiles(&agents, &[], &[], no_program);

        assert_eq!(
            list,
            [Profile::default_for(codex_id(), "Codex", codex_dir)]
        );
    }

    /// Spec 2026-11-23, Decision 4: another folder of the agent is a
    /// profile once the user adds it.
    #[test]
    fn an_extra_folder_the_user_added_is_a_profile() {
        let temp = TempDir::new();
        let codex_dir = make_dir(&temp.path().join(".codex"));
        let work = temp.path().join(".codex-work");
        codex_session_and_login(&work);
        let agents = test_agents(temp.path());
        let added = Profile::added(
            ProfileId::new("codex-work"),
            codex_id(),
            "Codex (Work)",
            work.clone(),
        );
        let list =
            profiles(&agents, &[], std::slice::from_ref(&added), no_program);

        assert_eq!(
            list,
            [Profile::default_for(codex_id(), "Codex", codex_dir), added]
        );
        assert_eq!(
            agents[0].launch(&list[1], None).expect("allowed"),
            AgentCommand::new("codex")
                .with_env("CODEX_HOME", work.to_string_lossy())
        );
    }

    /// Issue 09 of spec 2026-11-25-agents-review: an agent whose part
    /// named no folder OTTY takes has no default profile, also when the
    /// user once changed it, and a profile the user added sets the
    /// agent's variable.
    #[test]
    fn an_agent_with_no_default_folder_has_only_the_added_profiles() {
        let temp = TempDir::new();
        make_dir(&temp.path().join(".mock"));
        let work = make_dir(&temp.path().join(".mock-work"));
        let mut agent = mock();
        agent.expect_default_config_dir().return_const(None);
        let agents: Vec<Box<dyn Agent>> = vec![Box::new(agent)];
        let added = mock_profile_in(&work);
        let changes = [DefaultProfileChanges::new(AgentId::new("mock"))
            .with_name("Renamed")];

        let list = profiles(
            &agents,
            &changes,
            std::slice::from_ref(&added),
            finds_mock,
        );

        assert_eq!(list, [added]);
        assert!(!list[0].is_in_default_config_dir());
    }

    /// A made-up agent whose program is `mock-agent`.
    fn mock() -> MockAgent {
        let mut agent = MockAgent::new();
        agent
            .expect_entry()
            .return_const(mock_entry("mock", "mock-agent"));
        agent
    }

    /// An added profile of the made-up agent in the folder `folder`.
    fn mock_profile_in(folder: &Path) -> Profile {
        Profile::added(
            ProfileId::new("mock"),
            AgentId::new("mock"),
            "Mock",
            folder.to_path_buf(),
        )
    }

    /// An added profile of the made-up agent in a folder that is not
    /// there.
    fn mock_profile() -> Profile {
        mock_profile_in(Path::new("/no/such/mock"))
    }

    fn finds_mock(agent: &AgentId) -> bool {
        agent.as_str() == "mock"
    }

    /// The made-up agent's program, found by its name.
    const BY_NAME: ProgramPlace = ProgramPlace::ByName;

    #[test]
    fn a_profile_whose_program_is_not_found_says_so_before_any_check() {
        let mut agent = mock();
        agent.expect_detect().never();

        let status =
            profile_status(&agent, &mock_profile(), &ProgramPlace::Nowhere);

        assert_eq!(status, ProfileStatus::ProgramNotFound);
    }

    #[test]
    fn a_profile_whose_program_is_found_has_the_state_its_agent_checks() {
        let temp = TempDir::new();
        let mut agent = mock();
        agent
            .expect_detect()
            .return_const(ProfileStatus::NotLoggedIn(None));

        let status =
            profile_status(&agent, &mock_profile_in(temp.path()), &BY_NAME);

        assert_eq!(status, ProfileStatus::NotLoggedIn(None));
    }

    /// Issue 12 of spec 2026-11-23-accounts-apart-from-profiles: OTTY
    /// itself tells a folder that is not there, and does not ask the
    /// agent.
    #[test]
    fn a_folder_that_is_not_there_is_not_found_and_the_agent_is_not_asked() {
        let mut agent = mock();
        agent.expect_detect().never();

        let status = profile_status(&agent, &mock_profile(), &BY_NAME);

        assert_eq!(status, ProfileStatus::ConfigDirNotFound);
    }

    /// Issue 12: an empty folder is there. The agent says what it needs,
    /// such as a login, or that it needs nothing.
    #[test]
    fn an_empty_folder_is_there_and_its_agent_says_what_it_needs() {
        let temp = TempDir::new();
        let mut agent = mock();
        agent
            .expect_detect()
            .times(1)
            .return_const(ProfileStatus::Connected);

        let status =
            profile_status(&agent, &mock_profile_in(temp.path()), &BY_NAME);

        assert_eq!(status, ProfileStatus::Connected);
    }

    /// Issue 12: a file in place of the folder is no folder.
    #[test]
    fn a_file_in_place_of_the_folder_is_not_found() {
        let temp = TempDir::new();
        let file = temp.path().join("not-a-folder");
        write_file(&file, "text");
        let mut agent = mock();
        agent.expect_detect().never();

        let status = profile_status(&agent, &mock_profile_in(&file), &BY_NAME);

        assert_eq!(status, ProfileStatus::ConfigDirNotFound);
    }
}
