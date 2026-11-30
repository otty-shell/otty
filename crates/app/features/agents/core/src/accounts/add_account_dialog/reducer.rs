use otty_agents::{LogInWith, OwnLogin, ProviderEntry, Registry};
use otty_app_domain::plugins::PluginsPlace;
use otty_app_i18n::{self as i18n, Key};

use super::event::AddAccountIntent;
use super::state::{AddAccountDialog, ReadyLogin};
use crate::event::AgentsOutcome;
use crate::failure_text::{own_folder_error_text, source_error_text};
use crate::file_errors::OwnFolderError;
use crate::state::{AgentsState, saved_profiles_unread};
use crate::types::PreparedOwnLogin;

/// Open the Add account dialog on the first provider part that is on,
/// and ask it for its login when it offers "Log in with".
pub(crate) fn open(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    let _ = state.close_menu();
    let first = state.registry().providers().first();

    let dialog = AddAccountDialog::new(first);
    state.open_add_account(dialog);
    prepare(state)
}

/// Reduce what the dialog was used for. Nothing happens while it is
/// closed.
pub(crate) fn reduce(
    state: &mut AgentsState,
    intent: AddAccountIntent,
) -> Vec<AgentsOutcome> {
    match intent {
        AddAccountIntent::ProviderListToggled => {
            if let Some(dialog) = state.add_account_mut() {
                dialog.toggle_list();
            }
            Vec::new()
        },
        AddAccountIntent::ProviderPicked(index) => pick(state, index),
        AddAccountIntent::Continued => start(state),
        AddAccountIntent::Cancelled => {
            let _ = state.take_add_account();
            Vec::new()
        },
        AddAccountIntent::PluginsOpened => {
            let _ = state.take_add_account();
            vec![AgentsOutcome::OpenPlugins(PluginsPlace::List)]
        },
    }
}

/// Take the login command the part gave for a new own login: it is kept
/// while that part is still picked, and its failure shows in the dialog.
/// A command the part's manifest does not allow is not kept: the dialog
/// says which plugin asked for what, with Copy report, and a notification
/// tells the user (issue 01 of spec 2026-11-25-agents-review).
pub(crate) fn prepared(
    state: &mut AgentsState,
    answer: PreparedOwnLogin,
) -> Vec<AgentsOutcome> {
    let Some(dialog) = state.add_account_mut() else {
        return Vec::new();
    };
    if !dialog.is_picked_part_of(&answer.login) || dialog.is_starting() {
        return Vec::new();
    }

    match answer.command {
        Ok(command) => {
            dialog.make_ready(ReadyLogin::new(answer.login, command));
            Vec::new()
        },
        Err(error) => {
            dialog.fail(source_error_text(&error));
            Vec::new()
        },
    }
}

/// Once the folder of the own login is made: close the dialog, save the
/// own login in the saved profiles and run its login command in a tab the
/// feature watches. A folder that could not be made stays in the dialog
/// with why.
pub(crate) fn folder_made(
    state: &mut AgentsState,
    login: OwnLogin,
    made: Result<(), OwnFolderError>,
) -> Vec<AgentsOutcome> {
    let Some(dialog) = state.add_account_mut() else {
        return Vec::new();
    };
    let is_this_login =
        dialog.ready().is_some_and(|ready| *ready.login() == login);
    if !dialog.is_starting() || !is_this_login {
        return Vec::new();
    }

    if let Err(error) = made {
        dialog.fail(own_folder_error_text(&error));
        return Vec::new();
    }

    let Some((login, command)) = state
        .take_add_account()
        .and_then(AddAccountDialog::into_ready)
        .map(ReadyLogin::into_parts)
    else {
        return Vec::new();
    };
    let title = log_in_label(state.registry(), &login);
    let folder = state.env().home().to_path_buf();

    let Some(save) =
        state.change_saved(|_, saved| saved.with_own_login(login.clone()))
    else {
        return vec![saved_profiles_unread()];
    };
    vec![
        save,
        AgentsOutcome::OpenLoginTab {
            login,
            title,
            folder,
            command,
        },
    ]
}

/// Whether Continue acts: the picked part gave its login command, no
/// folder is being made, and the saved profiles were read, so the own login can
/// be saved.
pub(crate) fn can_continue(state: &AgentsState) -> bool {
    let Some(dialog) = state.add_account() else {
        return false;
    };

    dialog.ready().is_some() && !dialog.is_starting() && state.saved().is_some()
}

/// "Log in with <agent>" of the part that made `login`, such as "Log in
/// with Codex": the label of its choice and the title of its tab. With
/// that part gone, the agent is named by its id.
pub(crate) fn log_in_label(registry: &Registry, login: &OwnLogin) -> String {
    let with = registry.maker_of(login).and_then(ProviderEntry::log_in);
    let name = with.map_or(login.agent().as_str(), LogInWith::name);

    log_in_with(name)
}

/// "Log in with <agent>" for the agent named `agent`, such as "Log in with
/// Codex".
pub(crate) fn log_in_with(agent: &str) -> String {
    i18n::filled(Key::TplAgentsLogInWith, &[("agent", agent)])
}

/// Pick the provider at `index` of the registry's providers, close the
/// list and ask the new part for its login.
fn pick(state: &mut AgentsState, index: usize) -> Vec<AgentsOutcome> {
    let entry = state.registry().providers().get(index).cloned();
    let Some(dialog) = state.add_account_mut() else {
        return Vec::new();
    };
    if dialog.is_starting() {
        return Vec::new();
    }

    *dialog = AddAccountDialog::new(entry.as_ref());
    prepare(state)
}

/// The ask of the picked part for a new own login, when it offers "Log in
/// with"; none for a part that does not.
fn prepare(state: &AgentsState) -> Vec<AgentsOutcome> {
    let entry = state
        .add_account()
        .and_then(|dialog| dialog.picked_entry(state.registry()));
    let Some((entry, log_in)) =
        entry.and_then(|entry| Some((entry, entry.log_in()?)))
    else {
        return Vec::new();
    };

    vec![AgentsOutcome::PrepareOwnLogin {
        plugin: entry.part().plugin().to_string(),
        provider: entry.id().clone(),
        agent: log_in.agent().clone(),
    }]
}

/// Continue: make the folder of the ready own login first.
fn start(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    if !can_continue(state) {
        return Vec::new();
    }
    let Some(dialog) = state.add_account_mut() else {
        return Vec::new();
    };
    let Some(ready) = dialog.ready() else {
        return Vec::new();
    };

    let login = ready.login().clone();
    dialog.start();
    vec![AgentsOutcome::MakeOwnLoginFolder(login)]
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use otty_agents::{
        AgentCommand, OwnLogin, ProviderId, Registry, SourceError, Unavailable,
    };
    use otty_app_domain::plugins::PluginsPlace;
    use otty_app_i18n::{self as i18n, Key};

    use super::*;
    use crate::event::{AgentsIntent, AgentsOutcome};
    use crate::reducer::reduce as reduce_all;
    use crate::saved_profiles::SavedProfiles;
    use crate::testing::{
        claude, claude_id, codex_id, connected, with_registry_and_profiles,
        with_saved_profiles,
    };
    use crate::types::PreparedOwnLogin;

    fn send(
        state: &mut AgentsState,
        intent: AddAccountIntent,
    ) -> Vec<AgentsOutcome> {
        reduce_all(state, AgentsIntent::AddAccount(intent))
    }

    /// Agents mode with Claude Code read and the saved profiles read.
    fn agents_mode() -> AgentsState {
        with_saved_profiles(
            &[(claude(), connected())],
            SavedProfiles::default(),
        )
    }

    /// The own login OTTY would make with the Anthropic part.
    fn anthropic_login() -> OwnLogin {
        OwnLogin::new(
            "6f0c1e2a",
            "anthropic",
            ProviderId::new("anthropic"),
            claude_id(),
        )
    }

    /// The own login OTTY would make with the OpenAI part.
    fn openai_login() -> OwnLogin {
        OwnLogin::new(
            "7a1d2b3c",
            "openai",
            ProviderId::new("openai"),
            codex_id(),
        )
    }

    /// `claude auth login --claudeai` in the folder of [`anthropic_login`].
    fn claude_login_command() -> AgentCommand {
        AgentCommand::new("claude")
            .with_arg("auth")
            .with_arg("login")
            .with_arg("--claudeai")
            .with_env(
                "CLAUDE_CONFIG_DIR",
                "/home/user/.local/share/otty/accounts/6f0c1e2a",
            )
    }

    fn prepared(login: OwnLogin, command: AgentCommand) -> AgentsIntent {
        AgentsIntent::OwnLoginPrepared(PreparedOwnLogin {
            login,
            command: Ok(command),
        })
    }

    /// Agents mode with the Add account dialog open and the Anthropic
    /// login ready.
    fn ready_to_log_in() -> AgentsState {
        let mut state = agents_mode();
        let _ = reduce_all(&mut state, AgentsIntent::OpenAddAccount);
        let _ = reduce_all(
            &mut state,
            prepared(anthropic_login(), claude_login_command()),
        );

        state
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 6: the
    /// dialog opens on the first provider part that is on and asks it at
    /// once for the login of a new own login.
    #[test]
    fn opening_the_dialog_asks_the_first_part_for_its_login() {
        let mut state = agents_mode();

        let opened = reduce_all(&mut state, AgentsIntent::OpenAddAccount);

        let dialog = state.add_account().expect("the dialog is open");
        assert_eq!(dialog.picked_index(state.registry()), Some(0));
        assert_eq!(
            opened,
            [AgentsOutcome::PrepareOwnLogin {
                plugin: String::from("anthropic"),
                provider: ProviderId::new("anthropic"),
                agent: claude_id(),
            }]
        );
    }

    /// Decision 6: a provider part that offers no "Log in with" is asked
    /// for nothing and can not continue.
    #[test]
    fn a_part_with_no_agent_login_is_asked_nothing_and_can_not_continue() {
        let mut state = agents_mode();
        let _ = reduce_all(&mut state, AgentsIntent::OpenAddAccount);

        let picked = send(&mut state, AddAccountIntent::ProviderPicked(2));
        let continued = send(&mut state, AddAccountIntent::Continued);

        assert!(picked.is_empty(), "{picked:?}");
        assert!(continued.is_empty(), "{continued:?}");
        assert!(!can_continue(&state));
    }

    /// Picking another part that offers it asks that part, and an answer
    /// for a part no longer picked is dropped.
    #[test]
    fn picking_another_part_asks_it_and_drops_an_old_answer() {
        let mut state = agents_mode();
        let _ = reduce_all(&mut state, AgentsIntent::OpenAddAccount);
        let _ = send(&mut state, AddAccountIntent::ProviderListToggled);

        let picked = send(&mut state, AddAccountIntent::ProviderPicked(1));
        let _ = reduce_all(
            &mut state,
            prepared(anthropic_login(), claude_login_command()),
        );

        let dialog = state.add_account().expect("the dialog is open");
        assert!(!dialog.is_list_open());
        assert_eq!(dialog.ready(), None);
        assert_eq!(
            picked,
            [AgentsOutcome::PrepareOwnLogin {
                plugin: String::from("openai"),
                provider: ProviderId::new("openai"),
                agent: codex_id(),
            }]
        );
        assert!(!can_continue(&state));
    }

    /// Decision 6: Continue makes the folder first; nothing is saved or
    /// opened before it is there.
    #[test]
    fn continue_makes_the_folder_of_the_own_login() {
        let mut state = ready_to_log_in();

        let continued = send(&mut state, AddAccountIntent::Continued);
        let again = send(&mut state, AddAccountIntent::Continued);

        assert_eq!(
            continued,
            [AgentsOutcome::MakeOwnLoginFolder(anthropic_login())]
        );
        assert!(again.is_empty(), "one folder at a time");
    }

    /// Decision 6: once the folder is there, the own login is saved in
    /// the saved profiles and its login command runs in a tab the feature
    /// watches, with the folder variable of the part.
    #[test]
    fn a_made_folder_saves_the_own_login_and_opens_its_login_tab() {
        let mut state = ready_to_log_in();
        let _ = send(&mut state, AddAccountIntent::Continued);

        let made = reduce_all(
            &mut state,
            AgentsIntent::OwnLoginFolderMade {
                login: anthropic_login(),
                made: Ok(()),
            },
        );
        let _ = reduce_all(
            &mut state,
            AgentsIntent::LoginTabOpened {
                tab_id: 7,
                login: anthropic_login(),
            },
        );

        let saved = SavedProfiles::default().with_own_login(anthropic_login());
        let title =
            i18n::filled(Key::TplAgentsLogInWith, &[("agent", "Claude Code")]);
        assert_eq!(
            made,
            [
                AgentsOutcome::SaveProfiles {
                    saved: saved.clone(),
                    create_dir: None,
                },
                AgentsOutcome::OpenLoginTab {
                    login: anthropic_login(),
                    title,
                    folder: PathBuf::from("/home/user"),
                    command: claude_login_command(),
                },
            ]
        );
        assert_eq!(state.add_account(), None);
        assert_eq!(state.saved(), Some(&saved));
        assert!(state.is_fix_tab(7));
    }

    /// A folder that could not be made stays in the dialog with why, and
    /// Continue may be pressed again.
    #[test]
    fn a_folder_that_could_not_be_made_stays_in_the_dialog() {
        let mut state = ready_to_log_in();
        let _ = send(&mut state, AddAccountIntent::Continued);
        let not_made = OwnFolderError::NotMade {
            folder: PathBuf::from("/plugins/anthropic/accounts/6f0c1e2a"),
            reason: String::from("disk full"),
        };

        let made = reduce_all(
            &mut state,
            AgentsIntent::OwnLoginFolderMade {
                login: anthropic_login(),
                made: Err(not_made.clone()),
            },
        );

        let dialog = state.add_account().expect("the dialog stays");
        let told = crate::failure_text::own_folder_error_text(&not_made);
        assert!(made.is_empty(), "{made:?}");
        assert_eq!(dialog.error(), Some(told.as_str()));
        assert!(can_continue(&state));
    }

    /// A part that could not give its command says why, and Continue
    /// stays off.
    #[test]
    fn a_part_that_gives_no_command_says_why() {
        let mut state = agents_mode();
        let _ = reduce_all(&mut state, AgentsIntent::OpenAddAccount);

        let _ = reduce_all(
            &mut state,
            AgentsIntent::OwnLoginPrepared(PreparedOwnLogin {
                login: anthropic_login(),
                command: Err(SourceError::NotAvailable(Unavailable::NoLogIn)),
            }),
        );

        let dialog = state.add_account().expect("the dialog is open");
        let why =
            source_error_text(&SourceError::NotAvailable(Unavailable::NoLogIn));
        assert_eq!(dialog.error(), Some(why.as_str()));
        assert!(!can_continue(&state));
    }

    /// With no provider part on, the dialog offers Plugins mode.
    #[test]
    fn with_no_provider_part_the_dialog_offers_plugins_mode() {
        let registry = Registry::new(
            crate::testing::registry().agents().to_vec(),
            Vec::new(),
        );
        let mut state = with_registry_and_profiles(
            Arc::new(registry),
            &[(claude(), connected())],
        );

        let opened = reduce_all(&mut state, AgentsIntent::OpenAddAccount);
        let plugins = send(&mut state, AddAccountIntent::PluginsOpened);

        assert!(opened.is_empty(), "{opened:?}");
        assert_eq!(plugins, [AgentsOutcome::OpenPlugins(PluginsPlace::List)]);
        assert_eq!(state.add_account(), None);
    }

    #[test]
    fn cancel_closes_the_dialog_and_saves_nothing() {
        let mut state = ready_to_log_in();

        let cancelled = send(&mut state, AddAccountIntent::Cancelled);

        assert!(cancelled.is_empty());
        assert_eq!(state.add_account(), None);
        assert_eq!(state.saved(), Some(&SavedProfiles::default()));
    }

    /// The answer of another dialog's part, such as one opened before, is
    /// not taken.
    #[test]
    fn the_answer_of_a_part_not_picked_is_not_taken() {
        let mut state = agents_mode();
        let _ = reduce_all(&mut state, AgentsIntent::OpenAddAccount);

        let _ = reduce_all(
            &mut state,
            prepared(openai_login(), AgentCommand::new("codex")),
        );

        assert_eq!(state.add_account().and_then(AddAccountDialog::ready), None);
    }
}
