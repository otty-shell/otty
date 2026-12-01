use std::path::{Path, PathBuf};

use otty_agents::{AgentId, Profile, ProfileId, proposed_config_dir};
use otty_app_i18n::{self as i18n, Key};

use super::event::{FolderChoice, ProfileDialogIntent};
use super::state::ProfileDialog;
use crate::agents_setup::AgentsSetup;
use crate::event::AgentsOutcome;
use crate::state::AgentsState;

/// Open the dialog that adds a profile, with the first agent OTTY knows.
/// The profile gets the new id `id`, which the binary made.
pub(crate) fn open_add(
    state: &mut AgentsState,
    id: ProfileId,
) -> Vec<AgentsOutcome> {
    let Some(agent) = state.agents().first() else {
        return Vec::new();
    };
    let agent = agent.entry().id().clone();

    state
        .dialogs_mut()
        .open_profile(ProfileDialog::add(agent, id));
    Vec::new()
}

/// Open the dialog that edits `profile`: a default profile too.
pub(crate) fn open_edit(
    state: &mut AgentsState,
    profile: &Profile,
) -> Vec<AgentsOutcome> {
    state
        .dialogs_mut()
        .open_profile(ProfileDialog::edit(profile));
    Vec::new()
}

/// Close the dialog after the write of the changes up to `written` held
/// its change and select its profile, by its id. Nothing happens while no
/// dialog waits for such a save.
pub(crate) fn close_after_save(state: &mut AgentsState, written: u64) {
    let is_saving = state
        .dialogs()
        .profile()
        .is_some_and(|dialog| dialog.save_status().is_answered_by(written));
    if !is_saving {
        return;
    }
    let Some(dialog) = state.dialogs_mut().take_profile() else {
        return;
    };

    state.select_profile_id(dialog.id().clone());
}

/// Reduce what the user does in the open profile dialog. The checks of the
/// name and the folder run as the user types; Add or Save does nothing
/// while one fails.
pub(crate) fn reduce(
    state: &mut AgentsState,
    intent: ProfileDialogIntent,
) -> Vec<AgentsOutcome> {
    let home = state.env().home().to_path_buf();
    let Some(dialog) = state.dialogs_mut().profile_mut() else {
        return Vec::new();
    };

    match intent {
        ProfileDialogIntent::AgentListToggled => {
            dialog.toggle_agent_list();
            Vec::new()
        },
        ProfileDialogIntent::AgentPicked(agent) => {
            dialog.close_agent_list();
            pick_agent(state, agent);
            Vec::new()
        },
        ProfileDialogIntent::NameChanged(name) => {
            set_name(state, name);
            Vec::new()
        },
        ProfileDialogIntent::FolderChoicePicked(choice) => {
            dialog.pick_folder_choice(choice);
            Vec::new()
        },
        ProfileDialogIntent::Folder(intent) => {
            dialog.change_folder(intent, &home)
        },
        ProfileDialogIntent::Submitted => submit(state),
        ProfileDialogIntent::Cancelled => {
            let _ = state.dialogs_mut().take_profile();
            Vec::new()
        },
    }
}

/// Take the typed name, and propose the new folder from it.
fn set_name(state: &mut AgentsState, name: String) {
    let Some(agent) = state.dialogs().profile().map(ProfileDialog::agent)
    else {
        return;
    };

    let proposal = proposal(state, agent, &name);
    if let Some(dialog) = state.dialogs_mut().profile_mut() {
        dialog.set_name(name, proposal);
    }
}

/// Pick another agent for the new profile and propose its new folder.
fn pick_agent(state: &mut AgentsState, agent: AgentId) {
    let is_adding = state
        .dialogs()
        .profile()
        .is_some_and(|dialog| dialog.editing().is_none());
    if !is_adding || state.agent(&agent).is_none() {
        return;
    }

    let name = state
        .dialogs()
        .profile()
        .map(|dialog| dialog.name().to_string())
        .unwrap_or_default();
    let proposal = proposal(state, &agent, &name);
    if let Some(dialog) = state.dialogs_mut().profile_mut() {
        dialog.pick_agent(agent, proposal);
    }
}

/// Press Add or Save: the new content of the agents setup is saved, with the
/// new folder created first when asked. Nothing happens while a check
/// fails, and nothing is written over agents setup that could not be
/// read.
fn submit(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    let home = state.env().home();
    let Some(dialog) = state.dialogs().profile() else {
        return Vec::new();
    };
    let checks =
        dialog.checks(home, &state.profiles().all(), state.plugins_folder());
    let Ok(config_dir) = checks.folder().map(Path::to_path_buf) else {
        return Vec::new();
    };
    if !checks.can_submit() {
        return Vec::new();
    }

    // Saved profiles that could not be read show in the dialog, before
    // the agent of an edited profile is checked.
    let is_unread = state.saved().is_none();
    let is_agent_unknown = dialog
        .editing()
        .is_some_and(|editing| state.agent(editing.agent()).is_none());
    if !is_unread && is_agent_unknown {
        return Vec::new();
    }

    let create_dir = (dialog.editing().is_none()
        && dialog.folder_choice() == FolderChoice::Create)
        .then(|| config_dir.clone());
    let change = |state: &AgentsState, saved| {
        with_dialog_profile(state, saved, config_dir)
    };
    let Some(save) = state.change_saved_creating(create_dir, change) else {
        if let Some(dialog) = state.dialogs_mut().profile_mut() {
            dialog
                .save_status_mut()
                .fail(i18n::t(Key::AgentsSetupUnread).to_string());
        }
        return Vec::new();
    };
    let edit = state.saving().last_edit();
    if let Some(dialog) = state.dialogs_mut().profile_mut() {
        dialog.save_status_mut().start_save(edit);
    }
    save
}

/// `saved` with the profile of the open dialog of `state`, its config
/// folder at `config_dir`: a new profile, or the edited one.
fn with_dialog_profile(
    state: &AgentsState,
    saved: AgentsSetup,
    config_dir: PathBuf,
) -> AgentsSetup {
    let Some(dialog) = state.dialogs().profile() else {
        return saved;
    };

    let name = dialog.name().trim().to_string();
    match dialog.editing() {
        None => {
            let id = dialog.id().clone();
            let agent = dialog.agent().clone();
            saved.with_added(Profile::added(id, agent, name, config_dir))
        },
        Some(editing) => {
            let agent_name = state.agent_name(editing.agent());
            saved.with_profile_edited(agent_name, editing, name, config_dir)
        },
    }
}

/// The folder proposed for a new profile of `agent` named `name`.
fn proposal(
    state: &AgentsState,
    agent: &AgentId,
    name: &str,
) -> Option<PathBuf> {
    let agent = state.agent(agent)?;

    proposed_config_dir(agent.config_folder(), state.env(), name)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use otty_agents::{DefaultProfileChanges, ProfileStatus};
    use otty_app_i18n::{self as i18n, Key};

    use super::*;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::folder_field::FolderFieldIntent;
    use crate::profiles::profile_dialog::{FolderChoice, ProfileDialog};
    use crate::remove_dialog::RemoveDialogIntent;
    use crate::testing::{
        claude, claude_id, claude_work, codex, codex_id, codex_work, connected,
        folder_looked_up, folder_query, new_profile_id,
        reduce as reduce_agents, with_agents_setup,
    };
    use crate::types::{FolderAsker, FolderQuery};

    /// Agents mode with the default Claude Code and Codex profiles and an
    /// empty agents setup.
    fn two_defaults() -> AgentsState {
        with_agents_setup(
            &[(claude(), connected()), (codex(), connected())],
            AgentsSetup::default(),
        )
    }

    fn send(
        state: &mut AgentsState,
        intent: ProfileDialogIntent,
    ) -> Vec<AgentsOutcome> {
        reduce_agents(state, AgentsIntent::ProfileDialog(intent))
    }

    fn type_name(state: &mut AgentsState, name: &str) {
        let _ = send(state, ProfileDialogIntent::NameChanged(name.into()));
    }

    fn type_path(state: &mut AgentsState, path: &str) {
        let _ = send(state, typed(path));
    }

    /// `path` typed in the config folder field.
    fn typed(path: &str) -> ProfileDialogIntent {
        ProfileDialogIntent::Folder(FolderFieldIntent::Changed(path.into()))
    }

    fn save(
        saved: AgentsSetup,
        create_dir: Option<&str>,
    ) -> Vec<AgentsOutcome> {
        vec![AgentsOutcome::SaveProfiles {
            saved,
            create_dirs: create_dir.map(PathBuf::from).into_iter().collect(),
        }]
    }

    /// The Claude Code profile the dialog adds, with the new id the tests
    /// give it.
    fn claude_added(name: &str, folder: &str) -> Profile {
        Profile::added(
            new_profile_id(),
            claude_id(),
            name,
            PathBuf::from(folder),
        )
    }

    fn opened_add(state: &mut AgentsState) -> Vec<AgentsOutcome> {
        reduce_agents(state, AgentsIntent::OpenAddProfile)
    }

    /// Owner, issue 26: no folder is looked for on disk; the dialog opens
    /// with a new folder.
    #[test]
    fn adding_opens_the_dialog_with_a_new_folder_and_reads_nothing() {
        let mut state = two_defaults();

        let outcomes = opened_add(&mut state);

        assert!(outcomes.is_empty());
        let dialog = state.dialogs().profile().expect("the dialog is open");
        assert_eq!(dialog.agent(), &claude_id());
        assert_eq!(dialog.editing(), None);
        assert_eq!(dialog.folder_choice(), FolderChoice::Create);
    }

    #[test]
    fn adding_with_a_typed_path_saves_the_full_path() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        type_name(&mut state, "Claude Code (Data)");
        let _ = send(
            &mut state,
            ProfileDialogIntent::FolderChoicePicked(FolderChoice::Typed),
        );
        type_path(&mut state, " ~/data/claude ");

        let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

        assert_eq!(
            outcomes,
            save(
                AgentsSetup::default().with_added(claude_added(
                    "Claude Code (Data)",
                    "/home/user/data/claude"
                )),
                None
            )
        );
    }

    #[test]
    fn adding_with_a_new_folder_proposes_it_from_the_name_and_creates_it() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        type_name(&mut state, "Semrush");
        let proposed = state
            .dialogs()
            .profile()
            .map(|dialog| dialog.path_text().to_string());

        let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

        assert_eq!(proposed.as_deref(), Some("/home/user/.claude-semrush"));
        assert_eq!(
            outcomes,
            save(
                AgentsSetup::default().with_added(claude_added(
                    "Semrush",
                    "/home/user/.claude-semrush"
                )),
                Some("/home/user/.claude-semrush")
            )
        );
    }

    #[test]
    fn a_typed_path_of_the_new_folder_is_kept_when_the_name_changes() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        type_name(&mut state, "Semrush");
        type_path(&mut state, "/data/claude-semrush");

        type_name(&mut state, "Semrush Team");

        assert_eq!(
            state.dialogs().profile().map(ProfileDialog::path_text),
            Some("/data/claude-semrush")
        );
    }

    #[test]
    fn a_name_with_no_proposal_starts_the_new_folder_empty() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        type_name(&mut state, "Работа");

        let blocked = send(&mut state, ProfileDialogIntent::Submitted);
        let path = state
            .dialogs()
            .profile()
            .map(|dialog| dialog.path_text().to_string());
        type_path(&mut state, "~/.claude-rabota");
        let added = send(&mut state, ProfileDialogIntent::Submitted);

        assert_eq!(path.as_deref(), Some(""));
        assert!(blocked.is_empty());
        assert_eq!(
            added,
            save(
                AgentsSetup::default().with_added(claude_added(
                    "Работа",
                    "/home/user/.claude-rabota"
                )),
                Some("/home/user/.claude-rabota")
            )
        );
    }

    #[test]
    fn the_checks_block_add() {
        let cases: [(&str, &str); 4] = [
            ("  ", "/home/user/.claude-x"),
            ("Codex", "/home/user/.claude-x"),
            ("Claude Code (X)", "/home/user/.claude"),
            ("Claude Code (X)", "work/.claude-x"),
        ];

        for (name, path) in cases {
            let mut state = two_defaults();
            let _ = opened_add(&mut state);
            let _ = send(
                &mut state,
                ProfileDialogIntent::FolderChoicePicked(FolderChoice::Typed),
            );
            type_name(&mut state, name);
            type_path(&mut state, path);

            let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

            assert!(outcomes.is_empty(), "{name} in {path}");
            assert!(
                state
                    .dialogs()
                    .profile()
                    .is_some_and(|dialog| !dialog.save_status().is_waiting())
            );
        }
    }

    #[test]
    fn picking_another_agent_proposes_its_folder() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        type_name(&mut state, "Work");

        let outcomes =
            send(&mut state, ProfileDialogIntent::AgentPicked(codex_id()));

        assert!(outcomes.is_empty());
        let dialog = state.dialogs().profile().expect("the dialog is open");
        assert_eq!(dialog.agent(), &codex_id());
        assert_eq!(dialog.path_text(), "/home/user/.codex-work");
    }

    #[test]
    fn the_agent_list_opens_and_closes_and_a_pick_closes_it() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        let is_open = |state: &AgentsState| {
            state
                .dialogs()
                .profile()
                .is_some_and(ProfileDialog::is_agent_list_open)
        };
        let closed_at_first = !is_open(&state);

        let _ = send(&mut state, ProfileDialogIntent::AgentListToggled);
        let opened = is_open(&state);
        let _ = send(&mut state, ProfileDialogIntent::AgentListToggled);
        let closed_again = !is_open(&state);
        let _ = send(&mut state, ProfileDialogIntent::AgentListToggled);
        let _ = send(&mut state, ProfileDialogIntent::AgentPicked(codex_id()));

        assert!(closed_at_first);
        assert!(opened);
        assert!(closed_again);
        assert!(!is_open(&state), "a pick closes the list");
        assert_eq!(
            state.dialogs().profile().map(ProfileDialog::agent),
            Some(&codex_id())
        );
    }

    #[test]
    fn a_saved_profile_closes_the_dialog_is_selected_and_read() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        type_name(&mut state, "Semrush");
        let _ = send(&mut state, ProfileDialogIntent::Submitted);

        let outcomes =
            reduce_agents(&mut state, AgentsIntent::ProfilesSaved(Ok(())));
        let _ = reduce_agents(
            &mut state,
            crate::testing::profiles_loaded(&[
                (claude(), connected()),
                (
                    claude_added("Semrush", "/home/user/.claude-semrush"),
                    ProfileStatus::NotLoggedIn(None),
                ),
            ]),
        );

        assert_eq!(outcomes, vec![AgentsOutcome::LoadProfiles]);
        assert!(state.dialogs().profile().is_none());
        assert_eq!(
            state.selected_profile().map(|shown| shown.profile().name()),
            Some("Semrush")
        );
    }

    #[test]
    fn a_failed_save_keeps_the_dialog_open_with_the_error() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        type_name(&mut state, "Semrush");
        let _ = send(&mut state, ProfileDialogIntent::Submitted);

        let outcomes = reduce_agents(
            &mut state,
            AgentsIntent::ProfilesSaved(Err(crate::testing::disk_full())),
        );

        // The profiles are read again, so what shows is what was saved.
        assert_eq!(outcomes, vec![AgentsOutcome::LoadProfiles]);
        let dialog = state.dialogs().profile().expect("the dialog stays open");
        assert_eq!(
            dialog.save_status().error(),
            Some(crate::testing::disk_full_text().as_str())
        );
        assert!(!dialog.save_status().is_waiting());
    }

    #[test]
    fn cancel_closes_the_dialog() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);

        let outcomes = send(&mut state, ProfileDialogIntent::Cancelled);

        assert!(outcomes.is_empty());
        assert!(state.dialogs().profile().is_none());
    }

    #[test]
    fn a_change_is_not_saved_over_an_agents_setup_that_could_not_be_read() {
        let mut state = two_defaults();
        let _ = reduce_agents(&mut state, AgentsIntent::Refresh);
        let _ = reduce_agents(
            &mut state,
            AgentsIntent::ProfilesLoaded(crate::types::LoadedProfiles {
                profiles: Vec::new(),
                accounts: otty_agents::FoundAccounts::default(),
                hidden_profiles: Vec::new(),
                saved: None,
                problem: Some(crate::AgentsSetupError::new(String::from(
                    "database is locked",
                ))),
                time_zone: None,
                read_at: std::time::SystemTime::UNIX_EPOCH,
            }),
        );
        let _ = opened_add(&mut state);
        type_name(&mut state, "Semrush");

        let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

        assert!(outcomes.is_empty());
        assert_eq!(
            state
                .dialogs()
                .profile()
                .and_then(|dialog| dialog.save_status().error()),
            Some(i18n::t(Key::AgentsSetupUnread))
        );
    }

    #[test]
    fn editing_a_default_profile_saves_only_its_changes() {
        let mut state = two_defaults();
        let _ = reduce_agents(&mut state, AgentsIntent::EditProfile(claude()));
        let opened = state.dialogs().profile().map(|dialog| {
            (dialog.name().to_string(), dialog.path_text().to_string())
        });
        type_name(&mut state, "Claude Code (Home)");
        type_path(&mut state, "/data/claude");

        let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

        assert_eq!(
            opened,
            Some((
                String::from("Claude Code"),
                String::from("/home/user/.claude")
            ))
        );
        assert_eq!(
            outcomes,
            save(
                AgentsSetup::default().with_default_changes(
                    DefaultProfileChanges::new(claude_id())
                        .with_name("Claude Code (Home)")
                        .with_config_dir(PathBuf::from("/data/claude"))
                ),
                None
            )
        );
    }

    #[test]
    fn editing_a_default_profile_without_changes_saves_no_change() {
        let mut state = two_defaults();
        let _ = reduce_agents(&mut state, AgentsIntent::EditProfile(codex()));

        let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

        assert_eq!(
            outcomes,
            save(
                AgentsSetup::default().with_default_changes(
                    DefaultProfileChanges::new(codex_id())
                ),
                None
            )
        );
    }

    /// Issue 07 of spec 2026-11-27-agents-review-followups: the profile a
    /// dialog adds shows in the agents setup at once, before its save
    /// answers, so another change right after it keeps the profile. That
    /// change is written once the save answers.
    #[test]
    fn an_added_profile_shows_at_once_so_the_next_change_keeps_it() {
        let mut state = with_agents_setup(
            &[(claude(), connected()), (codex_work(), connected())],
            AgentsSetup::default().with_added(codex_work()),
        );
        let _ = opened_add(&mut state);
        type_name(&mut state, "Semrush");
        let _ = send(&mut state, ProfileDialogIntent::Submitted);

        let _ = reduce_agents(
            &mut state,
            AgentsIntent::RemoveProfile(codex_work()),
        );
        let next = reduce_agents(
            &mut state,
            AgentsIntent::RemoveDialog(RemoveDialogIntent::Confirmed),
        );
        let answered =
            reduce_agents(&mut state, AgentsIntent::ProfilesSaved(Ok(())));

        assert!(next.is_empty(), "the save is on its way: {next:?}");
        assert_eq!(
            answered,
            save(
                AgentsSetup::default().with_added(claude_added(
                    "Semrush",
                    "/home/user/.claude-semrush"
                )),
                None
            )
        );
    }

    /// The owner, 2026-12-01: two profiles on one folder would be one
    /// login, so a profile moved to the folder of another is refused.
    #[test]
    fn two_profiles_on_one_folder_are_refused() {
        let saved = AgentsSetup::default()
            .with_added(claude_work())
            .with_added(codex_work());
        let mut state = with_agents_setup(
            &[
                (claude(), connected()),
                (claude_work(), connected()),
                (codex_work(), connected()),
            ],
            saved,
        );
        let _ =
            reduce_agents(&mut state, AgentsIntent::EditProfile(claude_work()));
        type_path(&mut state, "/home/user/.claude");

        let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

        assert!(outcomes.is_empty());
        assert!(
            state
                .dialogs()
                .profile()
                .is_some_and(|dialog| !dialog.save_status().is_waiting())
        );
    }

    #[test]
    fn editing_an_added_profile_replaces_its_entry() {
        let saved = AgentsSetup::default().with_added(claude_work());
        let mut state =
            with_agents_setup(&[(claude_work(), connected())], saved.clone());
        let _ =
            reduce_agents(&mut state, AgentsIntent::EditProfile(claude_work()));
        type_name(&mut state, "Claude Code (Office)");

        let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

        assert_eq!(
            outcomes,
            save(
                AgentsSetup::default().with_added(Profile::added(
                    claude_work().id().clone(),
                    claude_id(),
                    "Claude Code (Office)",
                    PathBuf::from("/home/user/.claude-work")
                )),
                None
            )
        );
    }

    // The folder suggestions of the typed config folder (issue 38).

    fn profile_query(folder: &str, list_in: &str, prefix: &str) -> FolderQuery {
        folder_query(FolderAsker::ProfileDialog, folder, list_in, prefix)
    }

    /// The add dialog with the typed path picked.
    fn adding_a_typed_folder() -> AgentsState {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);
        let _ = send(
            &mut state,
            ProfileDialogIntent::FolderChoicePicked(FolderChoice::Typed),
        );
        state
    }

    fn suggestions(state: &AgentsState) -> Vec<String> {
        state
            .dialogs()
            .profile()
            .map(|dialog| dialog.suggestions(Path::new("/home/user")))
            .unwrap_or_default()
    }

    /// The add dialog with `~/.c` typed and the answer that lists the
    /// hidden config folders of the home folder.
    fn with_config_folders_suggested() -> AgentsState {
        let mut state = adding_a_typed_folder();
        type_path(&mut state, "~/.c");
        let _ = reduce_agents(
            &mut state,
            folder_looked_up(
                profile_query("/home/user/.c", "/home/user", ".c"),
                false,
                &["/home/user/.claude-work", "/home/user/.codex-work"],
            ),
        );
        state
    }

    /// Owner, issue 38: config folders are hidden, so `~/.c` asks for the
    /// hidden folders of the home folder, for the profile dialog.
    #[test]
    fn typing_the_config_folder_looks_it_up() {
        let mut state = adding_a_typed_folder();

        let outcomes = send(&mut state, typed("~/.c"));

        assert_eq!(
            outcomes,
            vec![AgentsOutcome::LookUpFolder(profile_query(
                "/home/user/.c",
                "/home/user",
                ".c",
            ))]
        );
    }

    /// The path of a new folder OTTY creates gets no suggestions.
    #[test]
    fn typing_the_path_of_a_new_folder_looks_nothing_up() {
        let mut state = two_defaults();
        let _ = opened_add(&mut state);

        let outcomes = send(&mut state, typed("~/.c"));

        assert!(outcomes.is_empty());
    }

    #[test]
    fn the_folders_of_the_answer_are_suggested() {
        let state = with_config_folders_suggested();

        assert_eq!(
            suggestions(&state),
            vec![
                String::from("~/.claude-work/"),
                String::from("~/.codex-work/")
            ]
        );
    }

    /// The edit dialog has the typed path only, with its suggestions.
    #[test]
    fn the_edit_dialog_suggests_folders_too() {
        let mut state = two_defaults();
        let _ = reduce_agents(&mut state, AgentsIntent::EditProfile(codex()));

        let outcomes = send(&mut state, typed("/data/"));

        assert_eq!(
            outcomes,
            vec![AgentsOutcome::LookUpFolder(profile_query(
                "/data", "/data", "",
            ))]
        );
    }

    /// A pick puts the folder with a slash in the field and lists the next
    /// level; the saved folder has no slash at the end.
    #[test]
    fn a_picked_folder_fills_the_field_and_lists_the_next_level() {
        let mut state = with_config_folders_suggested();
        type_name(&mut state, "Claude Code (Data)");

        let outcomes = send(
            &mut state,
            ProfileDialogIntent::Folder(FolderFieldIntent::SuggestionPicked(0)),
        );
        let saved = send(&mut state, ProfileDialogIntent::Submitted);

        assert_eq!(
            state.dialogs().profile().map(ProfileDialog::path_text),
            Some("~/.claude-work/")
        );
        assert_eq!(
            outcomes,
            vec![AgentsOutcome::LookUpFolder(profile_query(
                "/home/user/.claude-work",
                "/home/user/.claude-work",
                "",
            ))]
        );
        assert_eq!(
            saved,
            save(
                AgentsSetup::default().with_added(claude_added(
                    "Claude Code (Data)",
                    "/home/user/.claude-work"
                )),
                None
            )
        );
    }

    /// An answer the New session dialog asked for does not reach the
    /// profile dialog, and the other way round.
    #[test]
    fn an_answer_for_the_other_dialog_is_dropped() {
        let mut state = adding_a_typed_folder();
        type_path(&mut state, "~/.c");
        let for_new_session = FolderQuery {
            asker: FolderAsker::NewSessionDialog,
            ..profile_query("/home/user/.c", "/home/user", ".c")
        };

        let _ = reduce_agents(
            &mut state,
            folder_looked_up(
                for_new_session,
                false,
                &["/home/user/.claude-work"],
            ),
        );

        assert!(suggestions(&state).is_empty());
    }

    /// The config folder of a new profile may not exist yet: the answer
    /// that it is no folder is no error and does not block Add.
    #[test]
    fn a_missing_folder_is_no_error_of_the_profile_dialog() {
        let mut state = adding_a_typed_folder();
        type_name(&mut state, "Claude Code (New)");
        type_path(&mut state, "~/.claude-new");
        let _ = reduce_agents(
            &mut state,
            folder_looked_up(
                profile_query(
                    "/home/user/.claude-new",
                    "/home/user",
                    ".claude-new",
                ),
                false,
                &[],
            ),
        );

        let outcomes = send(&mut state, ProfileDialogIntent::Submitted);

        assert_eq!(
            outcomes,
            save(
                AgentsSetup::default().with_added(claude_added(
                    "Claude Code (New)",
                    "/home/user/.claude-new"
                )),
                None
            )
        );
    }

    /// Picking the new folder closes the suggestions of the typed path.
    #[test]
    fn picking_the_new_folder_shows_no_suggestion() {
        let mut state = with_config_folders_suggested();

        let _ = send(
            &mut state,
            ProfileDialogIntent::FolderChoicePicked(FolderChoice::Create),
        );
        let _ = send(
            &mut state,
            ProfileDialogIntent::FolderChoicePicked(FolderChoice::Typed),
        );

        assert!(suggestions(&state).is_empty());
    }
}
