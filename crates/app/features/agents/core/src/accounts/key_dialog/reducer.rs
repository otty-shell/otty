use otty_agents::{Account, KeyAsk};

use super::event::KeyDialogIntent;
use super::key_place_field::KeyPlaceField;
use super::state::KeyDialog;
use crate::event::AgentsOutcome;
use crate::menu_actions;
use crate::saving::agents_setup_unread;
use crate::state::AgentsState;

/// Open the dialog of the key `ask` the plugin named `plugin` asks for,
/// given for `account`, with the place given before under its slot.
pub(crate) fn open(
    state: &mut AgentsState,
    account: Account,
    plugin: String,
    ask: KeyAsk,
) -> Vec<AgentsOutcome> {
    let given = state.given_keys_of(&account);
    let saved = given
        .iter()
        .find(|given| given.slot() == ask.slot())
        .map(|given| given.key());

    let dialog =
        KeyDialog::new(account, plugin, ask, KeyPlaceField::new(saved));
    state.dialogs_mut().open_key(dialog);
    Vec::new()
}

/// Reduce what the dialog was used for. Nothing happens while it is
/// closed.
pub(crate) fn reduce(
    state: &mut AgentsState,
    intent: KeyDialogIntent,
) -> Vec<AgentsOutcome> {
    match intent {
        KeyDialogIntent::Submitted => submit(state),
        KeyDialogIntent::Cancelled => {
            let _ = state.dialogs_mut().take_key();
            Vec::new()
        },
        KeyDialogIntent::PageOpened => state
            .dialogs()
            .key()
            .and_then(|dialog| dialog.ask().page())
            .map(menu_actions::open_plugin_page)
            .unwrap_or_default(),
        KeyDialogIntent::KeyChoicePicked(choice) => {
            if let Some(dialog) = state.dialogs_mut().key_mut() {
                dialog.pick_key_choice(choice);
            }
            Vec::new()
        },
        KeyDialogIntent::KeyChanged(text) => {
            if let Some(dialog) = state.dialogs_mut().key_mut() {
                dialog.type_key(text);
            }
            Vec::new()
        },
    }
}

/// Close the dialog after the write of the changes up to `written` held
/// its change. Nothing happens while no dialog waits for such a save.
pub(crate) fn close_after_save(state: &mut AgentsState, written: u64) {
    if state
        .dialogs()
        .key()
        .is_some_and(|dialog| dialog.save_status().is_answered_by(written))
    {
        let _ = state.dialogs_mut().take_key();
    }
}

/// Whether the dialog of `state` can save: no save is on its way and the
/// place of the key is typed and well formed.
pub(crate) fn can_submit(state: &AgentsState) -> bool {
    let Some(dialog) = state.dialogs().key() else {
        return false;
    };

    let home = state.env().home();
    !dialog.save_status().is_waiting()
        && matches!(dialog.key().key_place(home), Ok(Some(_)))
}

/// Save the typed place as the key given for the account under the
/// part's slot: the new content of the agents setup shows at once and is
/// written, and the account is read again with it, so its earlier read
/// and its need go.
fn submit(state: &mut AgentsState) -> Vec<AgentsOutcome> {
    if !can_submit(state) {
        return Vec::new();
    }
    let Some(dialog) = state.dialogs().key() else {
        return Vec::new();
    };
    let Ok(Some(key)) = dialog.key().key_place(state.env().home()) else {
        return Vec::new();
    };
    let account = dialog.account().clone();
    let slot = dialog.ask().slot().to_string();

    let Some(save) = state.change_saved(|_, saved| {
        saved.with_given_key_of(&account, &slot, Some(key))
    }) else {
        return vec![agents_setup_unread()];
    };
    let edit = state.saving().last_edit();
    if let Some(dialog) = state.dialogs_mut().key_mut() {
        dialog.save_status_mut().start_save(edit);
    }
    state.accounts_mut().forget_read(&account);
    save
}

#[cfg(test)]
mod tests {
    use otty_agents::{GivenKey, KeyRef};

    use super::*;
    use crate::accounts::key_dialog::key_place_field::KeyPlaceChoice;
    use crate::agents_setup::AgentsSetup;
    use crate::event::AgentsIntent;
    use crate::need::NeedAction;
    use crate::testing::{
        bill_key_needed, claude, connected, key_ask, now, organization,
        profiles_with_accounts_loaded, reduce as reduce_all, with_accounts,
    };
    use crate::types::LoadedBill;

    fn send(
        state: &mut AgentsState,
        intent: KeyDialogIntent,
    ) -> Vec<AgentsOutcome> {
        reduce_all(state, AgentsIntent::KeyDialog(intent))
    }

    fn saved_of(outcomes: &[AgentsOutcome]) -> Option<&AgentsSetup> {
        outcomes.iter().find_map(|outcome| match outcome {
            AgentsOutcome::SaveProfiles { saved, .. } => Some(saved),
            _ => None,
        })
    }

    /// The state of an organization whose bill needs the admin key, with
    /// the key dialog of its need open.
    fn asking_for_the_admin_key() -> AgentsState {
        let profiles = [(claude(), connected(), vec![organization()])];
        let mut state = with_accounts(&profiles, AgentsSetup::default());
        let _ = reduce_all(
            &mut state,
            AgentsIntent::BillLoaded(LoadedBill {
                organization: organization(),
                given: Vec::new(),
                bill: Err(bill_key_needed()),
                read_at: now(),
            }),
        );
        let _ = reduce_all(
            &mut state,
            AgentsIntent::FixNeed(NeedAction::AskKey {
                account: Box::new(organization()),
                plugin: String::from("Anthropic"),
                ask: key_ask(),
            }),
        );

        state
    }

    /// Issue 20: the key given in the field a part's `ask-key` opened is
    /// kept by its place under the part's slot, and the next read of the
    /// bill gets it with that slot.
    #[test]
    fn a_key_given_for_a_slot_reaches_the_next_bill_read() {
        let profiles = [(claude(), connected(), vec![organization()])];
        let mut state = asking_for_the_admin_key();
        let variable = KeyRef::EnvVar(String::from("ANTHROPIC_ORG_KEY"));
        let _ = send(
            &mut state,
            KeyDialogIntent::KeyChoicePicked(KeyPlaceChoice::Variable),
        );
        let _ = send(
            &mut state,
            KeyDialogIntent::KeyChanged(String::from("ANTHROPIC_ORG_KEY")),
        );

        let submitted = send(&mut state, KeyDialogIntent::Submitted);
        let saved = saved_of(&submitted).expect("the key is saved").clone();
        let reload =
            reduce_all(&mut state, AgentsIntent::ProfilesSaved(Ok(())));
        let reloaded = reduce_all(
            &mut state,
            profiles_with_accounts_loaded(&profiles, saved.clone()),
        );

        let given = vec![GivenKey::new("admin", variable)];
        assert_eq!(saved.given_keys_of(&organization()), given.as_slice());
        assert_eq!(state.dialogs().key(), None);
        assert_eq!(reload, [AgentsOutcome::LoadProfiles]);
        assert!(reloaded.contains(&AgentsOutcome::LoadBill {
            organization: organization(),
            given,
        }));
    }

    /// The dialog opens on the place given before under the slot.
    #[test]
    fn the_dialog_shows_the_place_given_before_under_the_slot() {
        let variable = KeyRef::EnvVar(String::from("ANTHROPIC_ORG_KEY"));
        let saved = AgentsSetup::default().with_given_key_of(
            &organization(),
            "admin",
            Some(variable),
        );
        let mut state = with_accounts(
            &[(claude(), connected(), vec![organization()])],
            saved,
        );

        let _ = reduce_all(
            &mut state,
            AgentsIntent::FixNeed(NeedAction::AskKey {
                account: Box::new(organization()),
                plugin: String::from("Anthropic"),
                ask: key_ask(),
            }),
        );

        let dialog = state.dialogs().key().expect("the dialog is open");
        assert_eq!(dialog.key().choice(), KeyPlaceChoice::Variable);
        assert_eq!(dialog.key().text(), "ANTHROPIC_ORG_KEY");
    }

    #[test]
    fn nothing_is_saved_until_a_full_path_or_a_variable_name_is_typed() {
        let mut state = asking_for_the_admin_key();

        let empty = send(&mut state, KeyDialogIntent::Submitted);
        let _ =
            send(&mut state, KeyDialogIntent::KeyChanged(String::from("key")));
        let not_full = send(&mut state, KeyDialogIntent::Submitted);

        assert!(empty.is_empty());
        assert!(not_full.is_empty());
        assert!(!can_submit(&state));
    }

    #[test]
    fn a_failed_save_stays_in_the_dialog() {
        let mut state = asking_for_the_admin_key();
        let _ = send(
            &mut state,
            KeyDialogIntent::KeyChanged(String::from("~/.config/org-key")),
        );
        let _ = send(&mut state, KeyDialogIntent::Submitted);

        let _ = reduce_all(
            &mut state,
            AgentsIntent::ProfilesSaved(Err(crate::testing::disk_full())),
        );

        let dialog = state.dialogs().key().expect("the dialog stays");
        assert!(!dialog.save_status().is_waiting());
        assert!(
            dialog
                .save_status()
                .error()
                .is_some_and(|error| error.contains("disk full"))
        );
    }

    /// Cancel closes the dialog and saves nothing; the page button opens
    /// the page of the key.
    #[test]
    fn cancel_saves_nothing_and_the_page_opens() {
        let mut state = asking_for_the_admin_key();

        let page = send(&mut state, KeyDialogIntent::PageOpened);
        let cancelled = send(&mut state, KeyDialogIntent::Cancelled);

        assert_eq!(
            page,
            [AgentsOutcome::OpenPage(crate::testing::web_page(
                "https://example.com/keys"
            ))]
        );
        assert!(cancelled.is_empty());
        assert_eq!(state.dialogs().key(), None);
    }
}
