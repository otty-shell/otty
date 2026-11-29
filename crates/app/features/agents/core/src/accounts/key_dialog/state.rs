use otty_agents::{Account, KeyAsk};

use super::key_place_field::{KeyPlaceChoice, KeyPlaceField};

/// The open dialog of a key a plugin part asks for, given for an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyDialog {
    account: Account,
    plugin: String,
    ask: KeyAsk,
    key: KeyPlaceField,
    error: Option<String>,
    is_saving: bool,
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

    /// Why the key was not saved, ready to show.
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether the dialog waits for its save.
    pub(crate) fn is_saving(&self) -> bool {
        self.is_saving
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
            error: None,
            is_saving: false,
        }
    }

    /// Keep the key in a file or in a variable, as `choice` says; an
    /// earlier failure no longer shows.
    pub(crate) fn pick_key_choice(&mut self, choice: KeyPlaceChoice) {
        self.key.pick(choice);
        self.error = None;
    }

    /// Take `text` as the path of the key file or the name of the
    /// variable; an earlier failure no longer shows.
    pub(crate) fn type_key(&mut self, text: String) {
        self.key.set_text(text);
        self.error = None;
    }

    /// Wait for the save of the key; an earlier failure no longer shows.
    pub(crate) fn start_saving(&mut self) {
        self.is_saving = true;
        self.error = None;
    }

    /// Show `text` as why the save failed, and let the dialog save again.
    pub(crate) fn fail(&mut self, text: String) {
        self.error = Some(text);
        self.is_saving = false;
    }
}
