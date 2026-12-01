//! The open dialogs of Agents mode and the order they lie on top of each
//! other. Each dialog keeps its own state; this place only knows which are
//! open, which one is on top and which one waits for its work to end.

use crate::accounts::add_account_dialog::AddAccountDialog;
use crate::accounts::key_dialog::KeyDialog;
use crate::overlay::AgentsOverlay;
use crate::profiles::profile_dialog::ProfileDialog;
use crate::remove_dialog::Removal;
use crate::rename_dialog::RenameDialog;
use crate::sessions::new_session_dialog::NewSessionDialog;
use crate::sessions::stats_dialog::StatsDialog;
use crate::wait_status::WaitStatus;

/// The open dialogs of Agents mode.
#[derive(Debug, Default)]
pub(crate) struct Dialogs {
    profile: Option<ProfileDialog>,
    add_account: Option<AddAccountDialog>,
    key: Option<KeyDialog>,
    rename: Option<RenameDialog>,
    removal: Option<Removal>,
    is_keyring_open: bool,
    stats: Option<StatsDialog>,
    new_session: Option<NewSessionDialog>,
    is_found_report_open: bool,
    was_found_report_opened: bool,
}

impl Dialogs {
    /// The open profile dialog.
    pub(crate) fn profile(&self) -> Option<&ProfileDialog> {
        self.profile.as_ref()
    }

    /// The open Add account dialog.
    pub(crate) fn add_account(&self) -> Option<&AddAccountDialog> {
        self.add_account.as_ref()
    }

    /// The open dialog of a key a plugin part asks for.
    pub(crate) fn key(&self) -> Option<&KeyDialog> {
        self.key.as_ref()
    }

    /// The open Rename dialog of an account or a profile.
    pub(crate) fn rename(&self) -> Option<&RenameDialog> {
        self.rename.as_ref()
    }

    /// What the remove dialog asks the user to confirm the removal of.
    pub(crate) fn removal(&self) -> Option<&Removal> {
        self.removal.as_ref()
    }

    /// Whether the keyring dialog asks the user to allow the read of the
    /// system keyring.
    pub(crate) fn is_keyring_open(&self) -> bool {
        self.is_keyring_open
    }

    /// The open statistics dialog.
    pub(crate) fn stats(&self) -> Option<&StatsDialog> {
        self.stats.as_ref()
    }

    /// The open New session dialog.
    pub(crate) fn new_session(&self) -> Option<&NewSessionDialog> {
        self.new_session.as_ref()
    }

    /// Whether the Found by OTTY report is open.
    pub(crate) fn is_found_report_open(&self) -> bool {
        self.is_found_report_open
    }

    /// The open dialog on top: the profile dialog lies over the Add
    /// account dialog, that over the key dialog, that over the Rename
    /// dialog, that over the remove dialog, that over the keyring dialog,
    /// that over the statistics dialog, that over the New session dialog,
    /// that over the Found by OTTY report. `None` while none is open.
    pub(crate) fn top(&self) -> Option<AgentsOverlay> {
        let stack = [
            (self.profile.is_some(), AgentsOverlay::ProfileDialog),
            (self.add_account.is_some(), AgentsOverlay::AddAccountDialog),
            (self.key.is_some(), AgentsOverlay::KeyDialog),
            (self.rename.is_some(), AgentsOverlay::RenameDialog),
            (self.removal.is_some(), AgentsOverlay::RemoveDialog),
            (self.is_keyring_open, AgentsOverlay::KeyringDialog),
            (self.stats.is_some(), AgentsOverlay::StatsDialog),
            (self.new_session.is_some(), AgentsOverlay::NewSessionDialog),
            (self.is_found_report_open, AgentsOverlay::FoundReport),
        ];

        stack
            .into_iter()
            .find(|(is_open, _)| *is_open)
            .map(|(_, dialog)| dialog)
    }

    /// How the save goes of each open dialog that waits for the write of
    /// its change and whose change the write of the changes up to
    /// `written` held: the profile dialog, the Rename dialog and the key
    /// dialog. Empty while none does.
    pub(crate) fn saves_answered_by_mut(
        &mut self,
        written: u64,
    ) -> Vec<&mut WaitStatus> {
        let statuses = [
            self.profile.as_mut().map(ProfileDialog::save_status_mut),
            self.rename.as_mut().map(RenameDialog::save_status_mut),
            self.key.as_mut().map(KeyDialog::save_status_mut),
        ];

        statuses
            .into_iter()
            .flatten()
            .filter(|status| status.is_answered_by(written))
            .collect()
    }

    /// Open the profile dialog in place of the one that was open.
    pub(crate) fn open_profile(&mut self, dialog: ProfileDialog) {
        self.profile = Some(dialog);
    }

    /// The open profile dialog, to change it.
    pub(crate) fn profile_mut(&mut self) -> Option<&mut ProfileDialog> {
        self.profile.as_mut()
    }

    /// Close the profile dialog and return it.
    pub(crate) fn take_profile(&mut self) -> Option<ProfileDialog> {
        self.profile.take()
    }

    /// Open the Add account dialog.
    pub(crate) fn open_add_account(&mut self, dialog: AddAccountDialog) {
        self.add_account = Some(dialog);
    }

    /// The open Add account dialog, to change it.
    pub(crate) fn add_account_mut(&mut self) -> Option<&mut AddAccountDialog> {
        self.add_account.as_mut()
    }

    /// Close the Add account dialog and return it.
    pub(crate) fn take_add_account(&mut self) -> Option<AddAccountDialog> {
        self.add_account.take()
    }

    /// Open the dialog of a key a plugin part asks for.
    pub(crate) fn open_key(&mut self, dialog: KeyDialog) {
        self.key = Some(dialog);
    }

    /// The open dialog of a key a plugin part asks for, to change it.
    pub(crate) fn key_mut(&mut self) -> Option<&mut KeyDialog> {
        self.key.as_mut()
    }

    /// Close the dialog of a key a plugin part asks for and return it.
    pub(crate) fn take_key(&mut self) -> Option<KeyDialog> {
        self.key.take()
    }

    /// Open the Rename dialog in place of the one that was open.
    pub(crate) fn open_rename(&mut self, dialog: RenameDialog) {
        self.rename = Some(dialog);
    }

    /// The open Rename dialog, to change it.
    pub(crate) fn rename_mut(&mut self) -> Option<&mut RenameDialog> {
        self.rename.as_mut()
    }

    /// Close the Rename dialog and return it.
    pub(crate) fn take_rename(&mut self) -> Option<RenameDialog> {
        self.rename.take()
    }

    /// Ask to confirm `removal`.
    pub(crate) fn ask_removal(&mut self, removal: Removal) {
        self.removal = Some(removal);
    }

    /// Stop asking about a removal and return what it was about.
    pub(crate) fn take_removal(&mut self) -> Option<Removal> {
        self.removal.take()
    }

    /// Open or close the keyring dialog.
    pub(crate) fn set_keyring_open(&mut self, is_open: bool) {
        self.is_keyring_open = is_open;
    }

    /// Open the statistics dialog in place of the one that was open.
    pub(crate) fn open_stats(&mut self, dialog: StatsDialog) {
        self.stats = Some(dialog);
    }

    /// The open statistics dialog, to fill it.
    pub(crate) fn stats_mut(&mut self) -> Option<&mut StatsDialog> {
        self.stats.as_mut()
    }

    /// Close the statistics dialog; `false` when none was open.
    pub(crate) fn close_stats(&mut self) -> bool {
        self.stats.take().is_some()
    }

    /// Open the New session dialog in place of the one that was open.
    pub(crate) fn open_new_session(&mut self, dialog: NewSessionDialog) {
        self.new_session = Some(dialog);
    }

    /// The open New session dialog, to change it.
    pub(crate) fn new_session_mut(&mut self) -> Option<&mut NewSessionDialog> {
        self.new_session.as_mut()
    }

    /// Close the New session dialog; `false` when none was open.
    pub(crate) fn close_new_session(&mut self) -> bool {
        self.new_session.take().is_some()
    }

    /// Open the Found by OTTY report, unless it was opened before in this
    /// run.
    pub(crate) fn open_found_report(&mut self) {
        if self.was_found_report_opened {
            return;
        }

        self.reopen_found_report();
    }

    /// Open the Found by OTTY report again, at the user's wish, however
    /// often it was opened before.
    pub(crate) fn reopen_found_report(&mut self) {
        self.is_found_report_open = true;
        self.was_found_report_opened = true;
    }

    /// Close the Found by OTTY report; `false` when it was not open.
    pub(crate) fn close_found_report(&mut self) -> bool {
        std::mem::take(&mut self.is_found_report_open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::claude_work;

    #[test]
    fn the_dialog_on_top_is_the_highest_open_one() {
        let mut dialogs = Dialogs::default();
        let none = dialogs.top();

        dialogs.open_found_report();
        dialogs.set_keyring_open(true);
        dialogs.ask_removal(Removal::Profile(claude_work()));
        let removal = dialogs.top();
        let _ = dialogs.take_removal();
        let keyring = dialogs.top();
        dialogs.set_keyring_open(false);
        let report = dialogs.top();

        assert_eq!(none, None);
        assert_eq!(removal, Some(AgentsOverlay::RemoveDialog));
        assert_eq!(keyring, Some(AgentsOverlay::KeyringDialog));
        assert_eq!(report, Some(AgentsOverlay::FoundReport));
    }

    #[test]
    fn the_found_report_opens_by_itself_once_in_a_run() {
        let mut dialogs = Dialogs::default();

        dialogs.open_found_report();
        let closed = dialogs.close_found_report();
        dialogs.open_found_report();
        let opened_again = dialogs.is_found_report_open();
        dialogs.reopen_found_report();

        assert!(closed);
        assert!(!opened_again);
        assert!(dialogs.is_found_report_open());
    }
}
