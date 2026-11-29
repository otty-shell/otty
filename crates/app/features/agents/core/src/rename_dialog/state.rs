use otty_agents::{Account, Profile};

/// What the Rename dialog names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RenameTarget {
    /// An account, known by an id, an organization or an email.
    Account(Account),
    /// A profile.
    Profile(Profile),
}

/// The open Rename dialog: what it names, the name typed, and how its save
/// went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenameDialog {
    target: RenameTarget,
    name: String,
    error: Option<String>,
    is_saving: bool,
}

impl RenameDialog {
    /// What the dialog names.
    pub(crate) fn target(&self) -> &RenameTarget {
        &self.target
    }

    /// The name typed in the field.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Why the name was not saved, ready to show.
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether the dialog waits for its save.
    pub(crate) fn is_saving(&self) -> bool {
        self.is_saving
    }

    /// Whether Save acts: no save is on its way, and a profile has a name.
    /// An account may be left with no name of its own.
    pub(crate) fn can_save(&self) -> bool {
        let has_name = match &self.target {
            RenameTarget::Account(_) => true,
            RenameTarget::Profile(_) => !self.name.trim().is_empty(),
        };

        !self.is_saving && has_name
    }

    /// The dialog of `target`, with `name` in the field.
    pub(crate) fn new(target: RenameTarget, name: String) -> Self {
        Self {
            target,
            name,
            error: None,
            is_saving: false,
        }
    }

    /// Take `name` as the name typed; an earlier failure no longer
    /// shows.
    pub(crate) fn type_name(&mut self, name: String) {
        self.name = name;
        self.error = None;
    }

    /// Wait for the save of the name; an earlier failure no longer shows.
    pub(crate) fn start_saving(&mut self) {
        self.is_saving = true;
        self.error = None;
    }

    /// Show `text` as why the save failed, and let Save act again.
    pub(crate) fn fail(&mut self, text: String) {
        self.error = Some(text);
        self.is_saving = false;
    }
}
