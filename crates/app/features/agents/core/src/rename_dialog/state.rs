use otty_agents::{Account, Profile};

use crate::wait_status::WaitStatus;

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
    save: WaitStatus,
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

    /// How the save the dialog waits for goes.
    pub(crate) fn save_status(&self) -> &WaitStatus {
        &self.save
    }

    /// Whether Save acts: no save is on its way, and a profile has a name.
    /// An account may be left with no name of its own.
    pub(crate) fn can_save(&self) -> bool {
        let has_name = match &self.target {
            RenameTarget::Account(_) => true,
            RenameTarget::Profile(_) => !self.name.trim().is_empty(),
        };

        !self.save.is_waiting() && has_name
    }

    /// The dialog of `target`, with `name` in the field.
    pub(crate) fn new(target: RenameTarget, name: String) -> Self {
        Self {
            target,
            name,
            save: WaitStatus::default(),
        }
    }

    /// Take `name` as the name typed; an earlier failure no longer
    /// shows.
    pub(crate) fn type_name(&mut self, name: String) {
        self.name = name;
        self.save.forget_failure();
    }

    /// How the save the dialog waits for goes, to change it.
    pub(crate) fn save_status_mut(&mut self) -> &mut WaitStatus {
        &mut self.save
    }
}
