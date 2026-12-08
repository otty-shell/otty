//! The provider contract `otty:agents-provider@0.2.0` as a trait.

use std::marker::PhantomData;

use crate::agents::{
    Account, AccountUsage, Bill, DayRange, Found, LoginFolder, ReadError,
};
use crate::{Command, GivenKey};

/// One company that sells model use: its accounts and their usage. A
/// plugin implements it once and serves each provider part its manifest
/// lists; `provider` says which part is asked.
///
/// A provider part owns its accounts (spec
/// 2026-11-23-accounts-apart-from-profiles, Decisions 5 and 8): OTTY
/// gives it the profile folders of the agent parts its manifest names in
/// `logins`, and the part reads the logins there itself, keys as text. It
/// gives each account a stable id, which OTTY
/// keeps the user's name and Hide by, so the same account must have the
/// same id after its tokens are renewed. Whether two logins are one
/// account is the part's call.
///
/// A part whose manifest offers `log_in` in a `logins` entry gives the
/// agent's official login command for OTTY's own login folder
/// ([`Provider::log_in`]), and finds accounts there as in a profile
/// folder of that entry ([`LoginFolder::OwnLogin`]). That folder is never a
/// profile: no session or project of it is shown.
///
/// It reads an account's usage any way it can, only in the folders the
/// account was found in ([`Account::found_in`]): from the provider's
/// server with the login there through
/// [`http::request`](crate::http::request), or by asking the agent
/// there, such as with a program or a hidden terminal. `given` holds the keys the user gave for the account after
/// a need of the part asked for them; a part that needs a key it has not
/// got answers [`ReadError::NeedsUser`] with an
/// [`AskKey`](crate::NeedAction::AskKey) need. When no way works, the part
/// answers usage with nothing in it, not an error.
///
/// A way that gives only some of the numbers, such as the agent's
/// `/usage` screen in place of the provider's server, names the parts it
/// could not read in [`AccountUsage::missing`], from OTTY's fixed list
/// [`UsagePart`](crate::agents::UsagePart), so OTTY can keep the numbers
/// of those parts from the last complete answer. A part left out and not
/// named there is one the account does not have.
pub trait Provider {
    /// The accounts whose logins sit in `folders`, and the needs that
    /// belong to no account. Default: none, for a part whose manifest
    /// names no `logins` and so gets no folder.
    fn accounts(_provider: &str, _folders: &[LoginFolder]) -> Found {
        Found {
            accounts: Vec::new(),
            needs: Vec::new(),
        }
    }

    /// The account's usage right now, read any way the part can. Each
    /// of them is optional; the ones the account has but this way could
    /// not read go in `missing`.
    ///
    /// ```
    /// use otty_plugin_sdk::agents::{AccountUsage, LimitWindow, UsagePart};
    ///
    /// // What the agent's `/usage` screen tells: the windows, with the
    /// // reset as the agent wrote it, and no extra usage.
    /// let usage = AccountUsage {
    ///     windows: vec![LimitWindow {
    ///         length_minutes: Some(300),
    ///         model: None,
    ///         percent_used: 42.0,
    ///         resets_at_ms: None,
    ///         reset_text: Some("Resets 5pm".to_string()),
    ///     }],
    ///     credits: None,
    ///     extra_usage: None,
    ///     left: None,
    ///     key_limit: None,
    ///     spent_this_month: None,
    ///     plan: None,
    ///     recorded_at_ms: None,
    ///     missing: vec![UsagePart::ExtraUsage, UsagePart::ResetTimes],
    /// };
    ///
    /// assert_eq!(usage.missing.len(), 2);
    /// ```
    fn read_usage(
        provider: &str,
        account: &Account,
        given: &[GivenKey],
    ) -> Result<AccountUsage, ReadError>;

    /// The bill of the organization `account` over `days`. Default: not
    /// supported.
    fn read_bill(
        _provider: &str,
        _account: &Account,
        _given: &[GivenKey],
        _days: &DayRange,
    ) -> Result<Bill, ReadError> {
        Err(ReadError::NotSupported)
    }

    /// The agent's official login command pointed at OTTY's own login
    /// folder `folder`, such as `codex login` with `CODEX_HOME=<folder>`,
    /// which OTTY runs in a terminal tab the user sees. Default: none,
    /// for a part whose manifest offers no `log_in`.
    fn log_in(_provider: &str, _folder: &str) -> Option<Command> {
        None
    }
}

/// What [`export!`](crate::export) exports for a plugin type `T` with
/// `agents::provider`: the binding's trait, served by `T`'s
/// [`Provider`].
#[doc(hidden)]
pub struct ProviderExport<T>(PhantomData<T>);

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::{Provider, ProviderExport};
    use crate::agents::{
        Account, AccountUsage, Bill, DayRange, Found, LoginFolder,
        ReadError,
    };
    use crate::bindings::agents_provider::exports::otty::agents_provider::provider::{
        GivenKey as WitGivenKey, Guest,
    };
    use crate::{Command, GivenKey};

    impl<T: Provider> Guest for ProviderExport<T> {
        fn accounts(provider: String, folders: Vec<LoginFolder>) -> Found {
            T::accounts(&provider, &folders)
        }

        fn read_usage(
            provider: String,
            account: Account,
            given: Vec<WitGivenKey>,
        ) -> Result<AccountUsage, ReadError> {
            T::read_usage(&provider, &account, &given_keys(given))
        }

        fn read_bill(
            provider: String,
            account: Account,
            given: Vec<WitGivenKey>,
            days: DayRange,
        ) -> Result<Bill, ReadError> {
            T::read_bill(&provider, &account, &given_keys(given), &days)
        }

        fn log_in(provider: String, folder: String) -> Option<Command> {
            T::log_in(&provider, &folder)
        }
    }

    /// The keys OTTY gives a call, each under its slot.
    fn given_keys(given: Vec<WitGivenKey>) -> Vec<GivenKey> {
        given
            .into_iter()
            .map(|given| GivenKey::new(&given.slot, &given.key))
            .collect()
    }
}
