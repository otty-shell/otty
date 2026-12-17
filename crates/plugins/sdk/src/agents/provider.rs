//! The provider contract `otty:agents-provider@1.0.0` as a trait.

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
/// [`AskKey`](crate::NeedAction::AskKey) need.
///
/// A reading is taken part by part (spec 2026-11-16-agents-mode,
/// Decision 19), so a number the part read is used at once, even when
/// it could not read the others:
///
/// | The answer                         | What it means                                          |
/// |------------------------------------|--------------------------------------------------------|
/// | A value, zero included             | The provider observed it.                              |
/// | No value, its part in `missing`    | The account has it; the part could not read it now.   |
/// | No value, its part not in `missing`| The account does not have it.                          |
/// | No values, `missing` not empty     | A reading of only the parts it could not read.        |
/// | No values, `missing` empty         | The account has no usage to show: an empty success.   |
/// | The read failed                    | The [`ReadError`] that says why, as it is.            |
///
/// The parts come from OTTY's fixed list
/// [`UsagePart`](crate::agents::UsagePart), a window by its length in
/// minutes. A part should not give a value and name it missing too; when
/// it does, OTTY takes the value. `ModelWindows` names only the windows
/// of single models the answer does not hold. When no way works and the
/// part can not tell which parts the account has, the read fails: a
/// refused or expired login is [`ReadError::NeedsUser`], a failed host
/// operation [`ReadError::Host`], never an empty success.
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
    /// not read go in `missing`. The four kinds of answer:
    ///
    /// ```
    /// use otty_plugin_sdk::agents::{
    ///     AccountUsage, LimitWindow, ReadError, UsagePart,
    /// };
    /// use otty_plugin_sdk::{Need, NeedAction};
    ///
    /// let nothing = AccountUsage {
    ///     windows: Vec::new(),
    ///     credits: None,
    ///     extra_usage: None,
    ///     left: None,
    ///     key_limit: None,
    ///     spent_this_month: None,
    ///     plan: None,
    ///     recorded_at_ms: None,
    ///     missing: Vec::new(),
    /// };
    ///
    /// // A partial reading: the screen showed the five-hour window and
    /// // its reset text. The plugin could not retrieve the account-wide
    /// // weekly window, the weekly model windows, exact reset times or
    /// // extra usage.
    /// let partial = AccountUsage {
    ///     windows: vec![LimitWindow {
    ///         length_minutes: Some(300),
    ///         model: None,
    ///         percent_used: 42.0,
    ///         resets_at_ms: None,
    ///         reset_text: Some("Resets 5pm".to_string()),
    ///     }],
    ///     missing: vec![
    ///         UsagePart::Window(10080),
    ///         UsagePart::ModelWindows(10080),
    ///         UsagePart::ResetTimes,
    ///         UsagePart::ExtraUsage,
    ///     ],
    ///     ..nothing.clone()
    /// };
    ///
    /// // A reading of only missing parts: the key's money could not be
    /// // read this time, and the account has nothing else.
    /// let missing_only = AccountUsage {
    ///     missing: vec![UsagePart::MoneyLeft],
    ///     ..nothing.clone()
    /// };
    ///
    /// // A genuine empty success: the account has no usage to show.
    /// let empty: Result<AccountUsage, ReadError> = Ok(nothing);
    ///
    /// // A failed read: the provider refused the login.
    /// let failed: Result<AccountUsage, ReadError> =
    ///     Err(ReadError::NeedsUser(Need {
    ///         id: "log-in".to_string(),
    ///         title: "Log in again".to_string(),
    ///         text: "The provider refused the login.".to_string(),
    ///         action: NeedAction::OpenPage("https://example.com".to_string()),
    ///     }));
    ///
    /// assert_eq!(partial.windows[0].length_minutes, Some(300));
    /// assert!(partial.missing.contains(&UsagePart::Window(10080)));
    /// assert!(partial.missing.contains(&UsagePart::ModelWindows(10080)));
    /// assert_eq!(missing_only.missing, [UsagePart::MoneyLeft]);
    /// assert!(empty.is_ok_and(|usage| usage.missing.is_empty()));
    /// assert!(failed.is_err());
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
