use otty_agents::{Account, KeyAsk};

use super::key_place_field::{KeyPlaceChoice, KeyPlaceField};
use crate::save_status::SaveStatus;

/// The open dialog of a key a plugin part asks for, given for an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyDialog {
    account: Account,
    plugin: String,
    ask: KeyAsk,
    key: KeyPlaceField,
    save: SaveStatus,
}

impl KeyDialog {
    /// The account the key is given for.
    pub(crate) fn account(&self) -> &Account {
        &self.account
    }

    /// The name of the plugin that asks.
    pub(crate) fn plugin(&self) -> &str {
        &self.plugin
    }

    /// The key the part asks for.
    pub(crate) fn ask(&self) -> &KeyAsk {
        &self.ask
    }

    /// Where the key is kept, as typed.
    pub(crate) fn key(&self) -> &KeyPlaceField {
        &self.key
    }

    /// How the save the dialog waits for goes.
    pub(crate) fn save_status(&self) -> &SaveStatus {
        &self.save
    }

    /// The dialog of the key `ask` the plugin named `plugin` asks for,
    /// given for `account`, with `key` in its field.
    pub(crate) fn new(
        account: Account,
        plugin: String,
        ask: KeyAsk,
        key: KeyPlaceField,
    ) -> Self {
        Self {
            account,
            plugin,
            ask,
            key,
            save: SaveStatus::default(),
        }
    }

    /// Keep the key in a file or in a variable, as `choice` says; an
    /// earlier failure no longer shows.
    pub(crate) fn pick_key_choice(&mut self, choice: KeyPlaceChoice) {
        self.key.pick(choice);
        self.save.forget_failure();
    }

    /// Take `text` as the path of the key file or the name of the
    /// variable; an earlier failure no longer shows.
    pub(crate) fn type_key(&mut self, text: String) {
        self.key.set_text(text);
        self.save.forget_failure();
    }

    /// How the save the dialog waits for goes, to change it.
    pub(crate) fn save_status_mut(&mut self) -> &mut SaveStatus {
        &mut self.save
    }
}
