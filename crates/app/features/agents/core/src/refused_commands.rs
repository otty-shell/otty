//! The commands of plugin parts OTTY refused at a press because their
//! manifests do not allow them (issue 01 of spec
//! 2026-11-25-agents-review): New session, Continue or Copy resume command
//! of a profile, and Log in again of an account. Nothing runs. Each stays
//! as a need on the page the press came from until the next command of
//! that part starts or the plugins are read again, and a notification
//! that opens that page tells the user. A refused command a read brings,
//! such as the command of a need, shows as that need, and is told once
//! (`real_failures.rs`).

use std::path::PathBuf;

use otty_agents::{Account, AccountKey, CommandRefused, Profile};
use otty_app_domain::place::AppPlace;
use otty_app_i18n::{self as i18n, Key};
use otty_plugin_host::PluginPart;

use super::event::AgentsOutcome;
use super::state::AgentsState;

/// The commands refused at a press, by the profile or the account whose
/// page shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RefusedCommands {
    on_profiles: Vec<(Profile, CommandRefused)>,
    on_accounts: Vec<(AccountKey, CommandRefused)>,
}

impl RefusedCommands {
    /// The refused commands the page of `profile` shows.
    pub(crate) fn of_profile(&self, profile: &Profile) -> Vec<&CommandRefused> {
        self.on_profiles
            .iter()
            .filter(|(refused_on, _)| refused_on == profile)
            .map(|(_, refused)| refused)
            .collect()
    }

    /// The refused commands the page of `account` shows.
    pub(crate) fn of_account(&self, account: &Account) -> Vec<&CommandRefused> {
        self.on_accounts
            .iter()
            .filter(|(key, _)| key == account.key())
            .map(|(_, refused)| refused)
            .collect()
    }

    /// Keep `refused` on the page of `profile`, in place of an earlier
    /// refusal of the same part there.
    fn refuse_on_profile(
        &mut self,
        profile: &Profile,
        refused: CommandRefused,
    ) {
        self.on_profiles.retain(|(refused_on, earlier)| {
            refused_on != profile
                || !is_same_part(earlier.part(), refused.part())
        });

        self.on_profiles.push((profile.clone(), refused));
    }

    /// Keep `refused` on the page of `account`, in place of an earlier
    /// refusal of the same part there.
    fn refuse_on_account(
        &mut self,
        account: &Account,
        refused: CommandRefused,
    ) {
        self.on_accounts.retain(|(key, earlier)| {
            key != account.key()
                || !is_same_part(earlier.part(), refused.part())
        });

        self.on_accounts.push((account.key().clone(), refused));
    }

    /// A command of the part `part` of the plugin `plugin` started: its
    /// refusals go from every page.
    pub(crate) fn started(&mut self, plugin: &str, part: &str) {
        let is_of_part = |refused: &CommandRefused| {
            refused.part().plugin() == plugin && refused.part().part() == part
        };

        self.on_profiles.retain(|(_, refused)| !is_of_part(refused));
        self.on_accounts.retain(|(_, refused)| !is_of_part(refused));
    }
}

/// A press on `profile` asked to run a command its part's manifest does
/// not allow: its page shows the need, and the notification that opens
/// that page.
pub(crate) fn refused_on_profile(
    state: &mut AgentsState,
    profile: &Profile,
    refused: CommandRefused,
) -> AgentsOutcome {
    let text = notice(&refused);

    state.refused_mut().refuse_on_profile(profile, refused);

    AgentsOutcome::FailedWithPlace {
        text,
        place: profile_place(profile),
    }
}

/// A press on `account` asked to run a command its part's manifest does
/// not allow: its page shows the need, and the notification that opens
/// that page.
pub(crate) fn refused_on_account(
    state: &mut AgentsState,
    account: &Account,
    refused: CommandRefused,
) -> AgentsOutcome {
    let text = notice(&refused);

    state.refused_mut().refuse_on_account(account, refused);

    AgentsOutcome::FailedWithPlace {
        text,
        place: account_place(account),
    }
}

/// The notification of `refused`: "Plugin <plugin> asked to run a command
/// it did not declare."
pub(crate) fn notice(refused: &CommandRefused) -> String {
    i18n::filled(
        Key::TplAgentsCommandRefusedNotice,
        &[("plugin", refused.part().name())],
    )
}

/// The page of `profile`, as a notification names it.
pub(crate) fn profile_place(profile: &Profile) -> AppPlace {
    AppPlace::AgentsProfile {
        agent: profile.agent().as_str().to_string(),
        folder: PathBuf::from(profile.config_dir()),
    }
}

/// The page of `account`, as a notification names it.
pub(crate) fn account_place(account: &Account) -> AppPlace {
    AppPlace::AgentsAccount {
        plugin: account.plugin().to_string(),
        account: account.key().id().to_string(),
    }
}

/// Whether `one` and `other` are the same part of the same plugin.
fn is_same_part(one: &PluginPart, other: &PluginPart) -> bool {
    one.plugin() == other.plugin() && one.part() == other.part()
}
