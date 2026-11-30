//! What Agents mode read, as the state keeps it: the profiles, the
//! accounts apart from them, what the saved profiles held, the list prices of
//! the money at API prices and the user's time zone (spec Decisions 5, 9,
//! 10 and 16). A read of the profiles brings the profiles, the accounts
//! and the saved profiles at once, and new list prices or keys change what the
//! profiles and the accounts want read, so the changes that touch more
//! than one of them live here.
//!
//! A change of the saved profiles the user makes shows at once and is then
//! written ([`AgentsState::change_saved`]); nothing is written over a file
//! that could not be read. Once the save answers, the dialog that waited
//! for it closes, or shows why it failed, and the profiles are read again
//! ([`save_answered`]).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use jiff::tz::TimeZone;
use otty_agents::{Account, ApiPrices, GivenKey, OwnLogin, Profile};
use otty_app_i18n::{self as i18n, Key};

use super::AgentsState;
use crate::accounts::{self, Accounts, key_dialog};
use crate::event::AgentsOutcome;
use crate::failure_text::save_error_text;
use crate::file_errors::SaveError;
use crate::freshness::Which;
use crate::prices::ListPrices;
use crate::profiles::{Profiles, profile_dialog};
use crate::rename_dialog;
use crate::saved_profiles::SavedProfiles;
use crate::types::{LoadedPrices, LoadedProfiles};

impl AgentsState {
    /// The profiles and what was read of them.
    pub(crate) fn profiles(&self) -> &Profiles {
        &self.profiles
    }

    /// The accounts the provider parts found and what was read of them.
    pub(crate) fn accounts(&self) -> &Accounts {
        &self.accounts
    }

    /// What the saved profiles held at the last read; `None` when it could not
    /// be read.
    pub(crate) fn saved(&self) -> Option<&SavedProfiles> {
        self.saved.as_ref()
    }

    /// The list prices the money of every profile is counted at, as their
    /// latest read left them.
    pub(crate) fn prices(&self) -> &ListPrices {
        &self.prices
    }

    /// The list prices the agent parts price the tokens at, with the
    /// registry that names a provider to them (spec
    /// 2026-11-23-accounts-apart-from-profiles, Decision 3). The same
    /// value until the prices or the registry change.
    pub(crate) fn api_prices(&self) -> &Arc<ApiPrices> {
        &self.api_prices
    }

    /// The user's time zone, as the latest read of the profiles that
    /// could read it told; `None` before that, and the times are then
    /// written in UTC.
    pub(crate) fn time_zone(&self) -> Option<&TimeZone> {
        self.time_zone.as_ref()
    }

    /// Whether the user hid `account`, as the saved profiles hold it.
    pub(crate) fn is_account_hidden(&self, account: &Account) -> bool {
        accounts::is_hidden(self.saved(), account)
    }

    /// Whether the user hid `profile`, as the saved profiles hold it.
    pub(crate) fn is_profile_hidden(&self, profile: &Profile) -> bool {
        self.saved()
            .is_some_and(|saved| saved.is_profile_hidden(profile))
    }

    /// The keys the user gave for `account` after needs of plugin parts
    /// asked for them; none while the saved profiles are not read.
    pub(crate) fn given_keys_of(&self, account: &Account) -> &[GivenKey] {
        accounts::given_keys_of(self.saved(), account)
    }

    /// OTTY's own logins `account` was found in, as the saved profiles keep
    /// them: made by the part that found the account. None before
    /// the saved profiles are read.
    pub(crate) fn own_logins_of<'a>(
        &'a self,
        account: &'a Account,
    ) -> impl Iterator<Item = &'a OwnLogin> {
        let logins = self.saved().map_or(&[][..], SavedProfiles::own_logins);

        logins
            .iter()
            .filter(|login| login.is_of(account.plugin(), account.provider()))
            .filter(|login| account.is_found_in_own_login(login.id()))
    }

    /// Whether `account` has OTTY's own login: its menu then has Log in
    /// again and Remove, and its page and row the mark.
    pub(crate) fn has_own_login(&self, account: &Account) -> bool {
        self.own_logins_of(account).next().is_some()
    }

    /// The profiles and what was read of them, to start reads and take
    /// their answers.
    pub(crate) fn profiles_mut(&mut self) -> &mut Profiles {
        &mut self.profiles
    }

    /// The accounts and what was read of them, to take the answers of
    /// their reads.
    pub(crate) fn accounts_mut(&mut self) -> &mut Accounts {
        &mut self.accounts
    }

    /// Take the profiles, the accounts and the content of the saved profiles
    /// that were read and return the profiles whose sessions to read. A
    /// profile that was shown before keeps its sessions and its tokens
    /// until they are read again; an account keeps what was read of it
    /// while the keys given for it are the same. A time zone that could
    /// not be read keeps the one known.
    pub(crate) fn apply_profiles(
        &mut self,
        loaded: LoadedProfiles,
    ) -> Vec<Profile> {
        let earlier_saved = std::mem::replace(&mut self.saved, loaded.saved);

        let to_read = self.profiles.apply_read(
            loaded.profiles,
            loaded.hidden_profiles,
            loaded.read_at,
        );
        self.accounts.apply_found(
            loaded.accounts,
            earlier_saved.as_ref(),
            self.saved.as_ref(),
        );
        if loaded.time_zone.is_some() {
            self.time_zone = loaded.time_zone;
        }

        to_read
    }

    /// Change the saved profiles as the user chose: `change` gets the state and
    /// the content read, and gives the new content, which shows at once
    /// and is written by the outcome returned. `None` when the saved
    /// profiles could not be read: nothing changes, and nothing is written
    /// over them.
    pub(crate) fn change_saved(
        &mut self,
        change: impl FnOnce(&Self, SavedProfiles) -> SavedProfiles,
    ) -> Option<AgentsOutcome> {
        self.change_saved_creating(None, change)
    }

    /// [`Self::change_saved`], with the config folder `create_dir` of a
    /// new profile created before the new content is written, as the
    /// profile dialog asks when OTTY makes the folder.
    pub(crate) fn change_saved_creating(
        &mut self,
        create_dir: Option<PathBuf>,
        change: impl FnOnce(&Self, SavedProfiles) -> SavedProfiles,
    ) -> Option<AgentsOutcome> {
        let saved = self.saved.clone()?;

        let changed = change(self, saved);
        self.apply_saved(changed.clone());
        Some(AgentsOutcome::SaveProfiles {
            saved: changed,
            create_dir,
        })
    }

    /// Start a count of the tokens of each shown profile whose config
    /// folder exists, that `which` picks and that has none on its way, and
    /// return those profiles. While the first read of the list prices is
    /// on its way the counts wait for it and start once it answers, so a
    /// start reads the session files once (issue 11 of spec
    /// 2026-11-23-accounts-apart-from-profiles).
    pub(crate) fn start_spend_reads(&mut self, which: Which) -> Vec<Profile> {
        let waits_for_prices = self.prices.is_first_read_on_its_way();

        self.profiles.start_spend_reads(which, waits_for_prices)
    }

    /// Start a read of the list prices when a profile is shown, since the
    /// money of every profile is its tokens at API prices, on a
    /// subscription too (spec 2026-11-23-accounts-apart-from-profiles,
    /// Decision 3), the prices are wanted for `which` at `now` and no read
    /// is on its way (spec Decision 16). Returns whether the read must
    /// fetch the price table again even within the day; `None` when no
    /// read starts.
    pub(crate) fn start_price_read(
        &mut self,
        which: Which,
        now: SystemTime,
    ) -> Option<bool> {
        let has_profiles = !self.profiles.shown().is_empty();
        if !has_profiles || !self.prices.is_wanted(which, now) {
            return None;
        }

        let fetch_again = self.prices.fetch_again();
        self.prices.start_reading().then_some(fetch_again)
    }

    /// Take the list prices that were read: the money of the profiles is
    /// counted at them when it is shown.
    pub(crate) fn apply_prices(&mut self, loaded: LoadedPrices) {
        self.prices.apply(loaded.prices, loaded.read_at);
        self.renew_api_prices();
    }

    /// Start a count of the tokens of each shown profile that waits for
    /// the list prices, unless a count is on its way: that one starts once
    /// it ends. Nothing starts while the first read of the prices is on
    /// its way. Returns those profiles.
    pub(crate) fn start_counts_at_new_prices(&mut self) -> Vec<Profile> {
        if self.prices.is_first_read_on_its_way() {
            return Vec::new();
        }

        self.profiles.start_counts_at_new_prices()
    }

    /// Start a read of the usage of each account paid per token that
    /// waits for new list prices and has none on its way, and return
    /// those accounts with the keys the user gave for them. Nothing starts
    /// while the first read of the prices is on its way. The read may
    /// start the agent's program when `may_start_programs`.
    pub(crate) fn start_account_reads_at_new_prices(
        &mut self,
        may_start_programs: bool,
    ) -> Vec<(Account, Vec<GivenKey>)> {
        if self.prices.is_first_read_on_its_way() {
            return Vec::new();
        }

        self.accounts
            .start_reads_at_new_prices(self.saved.as_ref(), may_start_programs)
    }

    /// Start a read of the usage of each listed account a provider part
    /// reads that `which` picks and that has none on its way, and return
    /// those accounts with the keys the user gave for them. The read may
    /// start the agent's program when `may_start_programs`, while the mode
    /// is on screen. A hidden account is not read.
    pub(crate) fn start_account_reads(
        &mut self,
        which: Which,
        may_start_programs: bool,
    ) -> Vec<(Account, Vec<GivenKey>)> {
        self.accounts.start_reads(
            self.saved.as_ref(),
            &self.registry,
            which,
            may_start_programs,
        )
    }

    /// Start a read of the bill of each listed organization a provider
    /// part reads that `which` picks and that has none on its way, and
    /// return those organizations with the keys the user gave for them
    /// (spec Decision 9). A hidden organization is not read.
    pub(crate) fn start_bill_reads(
        &mut self,
        which: Which,
    ) -> Vec<(Account, Vec<GivenKey>)> {
        self.accounts.start_bill_reads(
            self.saved.as_ref(),
            &self.registry,
            which,
        )
    }

    /// Take `saved`, the new content of the saved profiles, before it is
    /// written, so the choice shows at once. A shown profile it hides
    /// leaves the shown ones with what was read of it, and its sessions
    /// leave the projects; a profile it shows again is read with the next
    /// read of the profiles. An account whose given keys it changes is
    /// read again.
    fn apply_saved(&mut self, saved: SavedProfiles) {
        self.profiles.hide_as_saved(&saved);

        let earlier_saved = self.saved.replace(saved);
        self.accounts.forget_reads_with_other_keys(
            earlier_saved.as_ref(),
            self.saved.as_ref(),
        );
    }

    /// The prices the agent parts price at, from the latest prices read
    /// and the registry. When they changed, every shown profile wants a
    /// new count of its tokens, whose money follows the new prices, and
    /// every account paid per token a new read of its usage, whose part
    /// prices its sessions at them (issue 22).
    pub(super) fn renew_api_prices(&mut self) {
        let table = self.prices.table().cloned().unwrap_or_default();
        let renewed = ApiPrices::new(table, Arc::clone(&self.registry));
        if *self.api_prices == renewed {
            return;
        }

        self.api_prices = Arc::new(renewed);
        self.profiles.wait_for_prices();
        self.accounts.wait_for_prices();
    }
}

/// Take the answer of a save of the saved profiles. The dialog that waited for
/// it closes, and the profile it named is selected; a failure stays in
/// the dialog that waits, or is told when none waits. After a save the
/// profiles are read again.
pub(crate) fn save_answered(
    state: &mut AgentsState,
    result: Result<(), SaveError>,
) -> Vec<AgentsOutcome> {
    if let Err(error) = result {
        let reason = save_error_text(&error);
        let text = i18n::with_error(Key::TplAgentsSaveFailed, &reason);
        let Some(status) = state.waiting_save_mut() else {
            return vec![AgentsOutcome::Failed(text)];
        };

        status.fail(text);
        return Vec::new();
    }

    profile_dialog::close_after_save(state);
    rename_dialog::close_after_save(state);
    key_dialog::close_after_save(state);

    if !state.profiles_mut().start_reload() {
        return Vec::new();
    }
    vec![AgentsOutcome::LoadProfiles]
}

/// The notice that a change is not saved: the saved profiles could not be read.
pub(crate) fn saved_profiles_unread() -> AgentsOutcome {
    AgentsOutcome::Failed(i18n::t(Key::AgentsSavedProfilesUnread).to_string())
}

#[cfg(test)]
mod tests {
    use crate::event::{AgentsIntent, AgentsOutcome};
    use crate::reducer::reduce;
    use crate::saved_profiles::SavedProfiles;
    use crate::testing::{
        claude, claude_work, connected, profiles_loaded_from,
        with_saved_profiles,
    };

    #[test]
    fn a_saved_change_reads_the_profiles_again_after_the_read_on_its_way() {
        let mut state = with_saved_profiles(
            &[(claude_work(), connected())],
            SavedProfiles::default().with_added(claude_work()),
        );
        let _ = reduce(&mut state, AgentsIntent::RemoveProfile(claude_work()));
        let _ = reduce(&mut state, AgentsIntent::RemoveConfirmed);
        let _ = reduce(&mut state, AgentsIntent::Refresh);

        let saved = reduce(&mut state, AgentsIntent::ProfilesSaved(Ok(())));
        let loaded = reduce(
            &mut state,
            profiles_loaded_from(&[], SavedProfiles::default()),
        );

        assert!(saved.is_empty(), "a read is on its way");
        assert_eq!(loaded, vec![AgentsOutcome::LoadProfiles]);
    }

    #[test]
    fn a_failed_save_without_the_dialog_is_told() {
        let mut state = with_saved_profiles(
            &[(claude(), connected())],
            SavedProfiles::default(),
        );

        let outcomes = reduce(
            &mut state,
            AgentsIntent::ProfilesSaved(Err(crate::testing::disk_full())),
        );

        assert_eq!(
            outcomes,
            vec![AgentsOutcome::Failed(crate::testing::disk_full_text())]
        );
    }
}
