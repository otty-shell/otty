//! The provider contract: the bindings of v1, the one version the host
//! supports (ADR 0002, point 4), its types, and the calls into a provider
//! part. A v2 would go into a module `v2` next to `v1`; whether v1 then
//! stays is decided by the rule of ADR 0002.

pub mod v1;

use std::sync::Arc;

use wasmtime::Store;
use wasmtime::component::InstancePre;

use crate::agents::agent::ReadError;
use crate::agents::prices::PriceList;
/// The types of v1 of the provider contract, which the rest of OTTY uses.
pub use crate::agents::provider::v1::exports::otty::agents_provider::provider::{
    Account, AccountKind, AccountUsage, Bill, Credits, DayCost, DayRange,
    ExtraUsage, Found, GivenKey, KeyLimit, LimitWindow, LoginFolder, Money,
    UsagePart,
};
use crate::agents::provider::v1::exports::otty::agents_provider::provider::{
    Guest, GuestIndices,
};
use crate::calls::{CallBatch, CallError, CallKind, CallState};
use crate::contract::ProviderVersion;
use crate::operations::v1::otty::host::types::Command;

/// The provider contract of one loaded plugin, in the version its
/// component exports.
#[derive(Clone)]
pub(crate) enum ProviderExports {
    V1(GuestIndices),
}

impl ProviderExports {
    /// The exports of `version` of the provider contract in the component
    /// of `instance_pre`.
    pub(crate) fn new(
        version: ProviderVersion,
        instance_pre: &InstancePre<CallState>,
    ) -> wasmtime::Result<Self> {
        match version {
            ProviderVersion::V1 => {
                Ok(Self::V1(GuestIndices::new(instance_pre)?))
            },
        }
    }
}

/// A function of the provider contract, which sets the deadline of its
/// call: the host enforces it, and OTTY watches the call in the plugin
/// process with the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderFunction {
    /// `accounts`.
    Accounts,
    /// `read-usage`.
    ReadUsage,
    /// `read-bill`.
    ReadBill,
    /// `log-in`.
    LogIn,
}

impl ProviderFunction {
    /// The kind of a call of this function: `log-in` only says a command,
    /// so it is [`CallKind::Quick`]; the reads are [`CallKind::Usage`].
    ///
    /// ```
    /// use otty_plugin_host::CallKind;
    /// use otty_plugin_host::agents::provider::ProviderFunction;
    ///
    /// assert_eq!(ProviderFunction::LogIn.kind(), CallKind::Quick);
    /// assert_eq!(ProviderFunction::ReadUsage.kind(), CallKind::Usage);
    /// ```
    pub fn kind(self) -> CallKind {
        match self {
            ProviderFunction::LogIn => CallKind::Quick,
            _ => CallKind::Usage,
        }
    }
}

/// What a reading of an account's usage gave: the usage, or why the part
/// could not read it, and whether the host refused it a program or a
/// hidden terminal because OTTY starts none now, such as in a read while
/// Agents mode is away. Only then is a refusal OTTY's own restriction and
/// not a failure: the read on screen may start them. It crosses the
/// plugin process as it is.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UsageReading {
    answer: Result<AccountUsage, ReadError>,
    was_start_refused: bool,
}

impl UsageReading {
    /// The usage, or why the part could not read it.
    // A `ReadError` may hold a need, a record the contract can not box.
    #[allow(clippy::result_large_err)]
    pub fn answer(&self) -> &Result<AccountUsage, ReadError> {
        &self.answer
    }

    /// Whether the host refused the reading a program or a hidden
    /// terminal because OTTY starts none now.
    pub fn was_start_refused(&self) -> bool {
        self.was_start_refused
    }

    /// The reading that gave `answer`; `was_start_refused` when the host
    /// refused it a program or a hidden terminal because OTTY starts none
    /// now.
    // A `ReadError` may hold a need, a record the contract can not box.
    #[allow(clippy::result_large_err)]
    pub fn new(
        answer: Result<AccountUsage, ReadError>,
        was_start_refused: bool,
    ) -> Self {
        Self {
            answer,
            was_start_refused,
        }
    }

    /// The usage, or why the part could not read it.
    // A `ReadError` may hold a need, a record the contract can not box.
    #[allow(clippy::result_large_err)]
    pub fn into_answer(self) -> Result<AccountUsage, ReadError> {
        self.answer
    }
}

/// The calls of the provider contract into one provider part, within one
/// [`CallBatch`].
///
/// Each call gives the part its login folders: the folders `accounts` is
/// asked about, or the `found-in` of the account `read-usage` and
/// `read-bill` read (spec 2026-11-23-accounts-apart-from-profiles,
/// Decision 5); the caller gives only folders of profiles of the part's
/// own plugin. The keys the user gave for an account after a need of the
/// part asked for them go with their slot, as text.
pub struct ProviderCalls<'batch, 'plugin> {
    batch: &'batch mut CallBatch<'plugin>,
    exports: ProviderExports,
}

impl<'batch, 'plugin> ProviderCalls<'batch, 'plugin> {
    pub(crate) fn new(
        batch: &'batch mut CallBatch<'plugin>,
        exports: ProviderExports,
    ) -> Self {
        Self { batch, exports }
    }

    /// The accounts the part finds in `folders`, and its needs that
    /// belong to no account.
    pub fn accounts(
        &mut self,
        folders: &[LoginFolder],
    ) -> Result<Found, CallError> {
        let provider = self.batch.part().id().to_string();

        self.call_provider(ProviderFunction::Accounts, |guest, store| {
            guest.call_accounts(store, &provider, folders)
        })
    }

    /// The usage of `account` right now, read any way the part can in
    /// the folders it was found in, with the keys of `given`, each with
    /// its slot, and whether the host refused it a program or a hidden
    /// terminal because OTTY starts none now. While it reads, the
    /// part may price tokens at `prices` with `prices.price-of`, such as
    /// what the agent's own sessions spent through a key (issue 22 of spec
    /// 2026-11-23-accounts-apart-from-profiles).
    pub fn read_usage(
        &mut self,
        account: &Account,
        given: &[GivenKey],
        prices: &Arc<dyn PriceList>,
    ) -> Result<UsageReading, CallError> {
        let provider = self.batch.part().id().to_string();

        self.call_provider(ProviderFunction::ReadUsage, |guest, store| {
            store
                .data_mut()
                .agents_mut()
                .set_prices(Some(Arc::clone(prices)));
            let answer =
                guest.call_read_usage(&mut *store, &provider, account, given);
            store.data_mut().agents_mut().set_prices(None);

            Ok(UsageReading {
                answer: answer?,
                was_start_refused: store.data().was_start_refused(),
            })
        })
    }

    /// The bill of the organization `account` over `days`, read in the
    /// folders it was found in with the keys of `given`, each with its
    /// slot.
    pub fn read_bill(
        &mut self,
        account: &Account,
        given: &[GivenKey],
        days: &DayRange,
    ) -> Result<Result<Bill, ReadError>, CallError> {
        let provider = self.batch.part().id().to_string();

        self.call_provider(ProviderFunction::ReadBill, |guest, store| {
            guest.call_read_bill(store, &provider, account, given, days)
        })
    }

    /// The agent's official login command pointed at OTTY's own login
    /// folder `folder`, such as `codex login` with `CODEX_HOME` set to it
    /// (spec 2026-11-23-accounts-apart-from-profiles, Decision 6); `None`
    /// from a part that offers no "Log in with". The part only says the
    /// command: OTTY runs it in a terminal tab the user sees.
    pub fn log_in(
        &mut self,
        folder: &str,
    ) -> Result<Option<Command>, CallError> {
        let provider = self.batch.part().id().to_string();

        self.call_provider(ProviderFunction::LogIn, |guest, store| {
            guest.call_log_in(store, &provider, folder)
        })
    }

    /// Runs `call` of `function` with the exports of the plugin's version
    /// of the contract, with the deadline of the function's kind.
    fn call_provider<T>(
        &mut self,
        function: ProviderFunction,
        call: impl FnOnce(&Guest, &mut Store<CallState>) -> wasmtime::Result<T>,
    ) -> Result<T, CallError> {
        let exports = self.exports.clone();

        self.batch
            .call(function.kind(), |store, instance| match &exports {
                ProviderExports::V1(indices) => {
                    let guest = indices.load(&mut *store, instance)?;

                    call(&guest, store)
                },
            })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use otty_plugin_manifest::PartRef;

    use super::*;
    use crate::agents::prices::{
        MockPriceList, ModelPrice, PriceList, ProviderRef, TokenPrices,
    };
    use crate::engine::PluginEngine;
    use crate::https::MockHttpsSend;
    use crate::operations::v1::otty::host::http::Response;
    use crate::operations::v1::otty::host::types::{Command, NeedAction};
    use crate::system_keyring::MockKeyringRead;
    use crate::testing::{
        TempDir, engine_with, example_env, load_example, load_programs_plugin,
        no_prices, read_by_way, write_file,
    };

    const KEY: &str = "ex-made-up-key-0001";

    /// The example's provider part.
    const PROVIDER: &str = "example-cloud";

    /// The example's agent part, whose profiles hold the logins its
    /// provider part reads.
    const AGENT: &str = "example-agent";

    /// A folder of a profile of the example's agent part that no glob of
    /// the example names, with the login `key` of `email` in `auth.json`
    /// and its version in `state.json`.
    fn login_folder_with(key: &str, email: &str) -> TempDir {
        let folder = TempDir::new();
        write_file(
            &folder.path().join("auth.json"),
            format!(r#"{{"api_key": "{key}", "email": "{email}"}}"#).as_bytes(),
        );
        write_file(
            &folder.path().join("state.json"),
            br#"{"last_version": "1.4.2"}"#,
        );

        folder
    }

    /// A login folder with the login [`KEY`].
    fn login_folder() -> TempDir {
        login_folder_with(KEY, "dev@example.com")
    }

    /// The folder `folder` of a profile of the agent part `agent`, as OTTY
    /// gives it to a call.
    fn profile(agent: &str, folder: &Path) -> LoginFolder {
        let folder = folder.to_str().expect("a text path").to_string();

        LoginFolder::Profile((agent.to_string(), folder))
    }

    /// What the example's provider part finds in `folders`.
    fn accounts_in(folders: &[LoginFolder]) -> Found {
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_example(&engine, &example_env());
        let mut batch = plugin
            .start_calls(&PartRef::provider(PROVIDER))
            .expect("a listed part");

        batch
            .provider()
            .expect("a provider part")
            .accounts(folders)
            .expect("the call")
    }

    /// The folders an account of the example was found in.
    fn folders_of(account: &Account) -> Vec<&str> {
        account
            .found_in
            .iter()
            .map(|folder| match folder {
                LoginFolder::Profile((_, folder))
                | LoginFolder::OwnLogin((_, folder)) => folder.as_str(),
            })
            .collect()
    }

    /// An account of the example's provider part found in `folders`,
    /// with no id the part gave.
    fn account_in(kind: AccountKind, folders: &[LoginFolder]) -> Account {
        Account {
            id: "made-up".to_string(),
            name: "made-up".to_string(),
            kind,
            plan: None,
            found_in: folders.to_vec(),
            needs: Vec::new(),
        }
    }

    /// The usage the example's provider part reads of `account`.
    /// `https` serves its requests.
    // A `ReadError` may hold a need, a record the contract can not box.
    #[allow(clippy::result_large_err)]
    fn usage_of(
        account: &Account,
        https: MockHttpsSend,
    ) -> Result<AccountUsage, ReadError> {
        usage_at_prices(account, https, no_prices())
    }

    /// The usage the example's provider part reads of `account`, its
    /// tokens priced at `prices`. `https` serves its requests.
    // A `ReadError` may hold a need, a record the contract can not box.
    #[allow(clippy::result_large_err)]
    fn usage_at_prices(
        account: &Account,
        https: MockHttpsSend,
        prices: Arc<dyn PriceList>,
    ) -> Result<AccountUsage, ReadError> {
        let cache = TempDir::new();
        let engine = engine_with(&cache, https, MockKeyringRead::new());
        let plugin = load_example(&engine, &example_env());
        let mut batch = plugin
            .start_calls(&PartRef::provider(PROVIDER))
            .expect("a listed part");

        batch
            .provider()
            .expect("a provider part")
            .read_usage(account, &[], &prices)
            .expect("the call")
            .into_answer()
    }

    /// A price list where `example-large` of `example-cloud` costs $1 per
    /// million input tokens and $10 per million output tokens.
    fn example_large_prices() -> Arc<dyn PriceList> {
        let mut prices = MockPriceList::new();
        prices
            .expect_price_of()
            .withf(|model, provider| {
                model == "example-large"
                    && matches!(
                        provider,
                        Some(ProviderRef::Id(id)) if id == "example-cloud"
                    )
            })
            .returning(|_, _| {
                Some(ModelPrice {
                    standard: TokenPrices {
                        input: 1_000_000,
                        cached: 0,
                        cache_written: 0,
                        output: 10_000_000,
                    },
                    long_prompt: None,
                })
            });

        Arc::new(prices)
    }

    /// The login folder with [`KEY`] and a session file of the example
    /// agent with one answer written now, of 2 000 input and 300 output
    /// tokens of `example-large`.
    fn login_folder_with_session() -> TempDir {
        let folder = login_folder();
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("after 1970")
            .as_millis();
        let answer = format!(
            r#"{{"type":"answer","id":"a1","at_ms":{now_ms},"model":"example-large","tokens":{{"input":2000,"cached":0,"output":300}}}}"#
        );
        write_file(
            &folder.path().join("sessions/s1.jsonl"),
            format!("{answer}\n").as_bytes(),
        );

        folder
    }

    /// An HTTP mock that answers one request for the balance, which must
    /// carry [`KEY`], with `balance` US dollars.
    fn balance_answer(balance: f64) -> MockHttpsSend {
        let mut https = MockHttpsSend::new();
        https
            .expect_send()
            .withf(|sent| {
                sent.url == "https://api.example.com/v1/balance"
                    && sent.headers.iter().any(|(name, value)| {
                        name == "authorization"
                            && *value == format!("Bearer {KEY}")
                    })
            })
            .times(1)
            .returning(move |_| {
                Ok(Response {
                    status: 200,
                    headers: Vec::new(),
                    body: format!(
                        r#"{{"balance": {balance}, "currency": "USD"}}"#
                    )
                    .into_bytes(),
                })
            });

        https
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decisions 5 and 8:
    /// the part finds the accounts of the logins in the folders it is
    /// given, each with its id, its name and every folder it is in.
    #[test]
    fn accounts_come_from_the_folders_of_the_call() {
        let home = login_folder();
        let work = login_folder_with("ex-made-up-key-0002", "work@example.com");
        let copy = login_folder();

        let found = accounts_in(&[
            profile(AGENT, home.path()),
            profile(AGENT, work.path()),
            profile(AGENT, copy.path()),
        ]);

        let names: Vec<&str> = found
            .accounts
            .iter()
            .map(|account| account.name.as_str())
            .collect();
        assert_eq!(names, ["dev@example.com", "work@example.com"]);
        assert_ne!(found.accounts[0].id, found.accounts[1].id);
        assert_eq!(
            folders_of(&found.accounts[0]),
            [
                home.path().to_str().expect("a text path"),
                copy.path().to_str().expect("a text path")
            ]
        );
        assert!(found.needs.is_empty());
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 6: in OTTY's
    /// own login folder the part finds its account as in a profile folder
    /// of the entry that offers `log_in`, and the account names that
    /// folder.
    #[test]
    fn an_account_is_found_in_an_own_login_folder() {
        let folder = login_folder();
        let text = folder.path().to_str().expect("a text path").to_string();
        let own = LoginFolder::OwnLogin(("6f0c1e2a".to_string(), text.clone()));

        let found = accounts_in(&[own]);

        assert_eq!(found.accounts.len(), 1, "{found:?}");
        assert_eq!(found.accounts[0].name, "dev@example.com");
        assert!(
            matches!(&found.accounts[0].found_in[..],
                [LoginFolder::OwnLogin((id, folder))]
                    if id == "6f0c1e2a" && *folder == text),
            "{found:?}"
        );
    }

    /// Decision 6: the part gives the agent's own login command pointed at
    /// OTTY's own login folder, which OTTY runs in a terminal tab.
    #[test]
    fn the_part_gives_its_login_command_for_an_own_folder() {
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_example(&engine, &example_env());
        let mut batch = plugin
            .start_calls(&PartRef::provider(PROVIDER))
            .expect("a listed part");
        let folder = "/home/user/.local/share/otty/accounts/6f0c1e2a";

        let command = batch
            .provider()
            .expect("a provider part")
            .log_in(folder)
            .expect("the call");

        let Some(Command { program, args, env }) = command else {
            panic!("a login command");
        };
        assert_eq!(program, "example-agent");
        assert_eq!(args, ["login"]);
        assert_eq!(
            env,
            [("EXAMPLE_AGENT_HOME".to_string(), folder.to_string())]
        );
    }

    /// The part reads a login only inside a folder of an agent part its
    /// `logins` name: a folder of another agent part gives no account.
    #[test]
    fn a_folder_of_another_agent_part_gives_no_account() {
        let folder = login_folder();

        let found = accounts_in(&[profile("other-agent", folder.path())]);

        assert!(found.accounts.is_empty(), "{found:?}");
    }

    /// With no folder the part finds no account.
    #[test]
    fn no_folder_gives_no_account() {
        let found = accounts_in(&[]);

        assert!(found.accounts.is_empty());
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 5: the part
    /// reads the usage of an account with the login in its folder,
    /// its key as a handle, also when no glob of the part names the
    /// folder.
    #[test]
    fn usage_read_with_the_login_in_the_folders_of_the_account() {
        let folder = login_folder();
        let account =
            account_in(AccountKind::Key, &[profile(AGENT, folder.path())]);

        let usage = usage_of(&account, balance_answer(7.5));

        let Ok(usage) = usage else {
            panic!("the part's answer: {usage:?}");
        };
        assert_eq!(usage.left.map(|left| left.amount), Some(7.5));
    }

    /// Issue 22 of spec 2026-11-23-accounts-apart-from-profiles: a
    /// provider part asks OTTY's price list for the price of a model while
    /// it reads the usage of an account, as an agent part does while it
    /// reads its answers. The example counts this month's spend of a key
    /// from the sessions of its folders, at API prices kind by kind.
    #[test]
    fn a_provider_part_prices_tokens_while_it_reads_the_usage() {
        let folder = login_folder_with_session();
        let account =
            account_in(AccountKind::Key, &[profile(AGENT, folder.path())]);

        let usage = usage_at_prices(
            &account,
            balance_answer(7.5),
            example_large_prices(),
        );

        let Ok(usage) = usage else {
            panic!("the part's answer: {usage:?}");
        };
        let spent = usage.spent_this_month.expect("the spend of the key");
        let by_kind = spent.by_kind.expect("money at API prices");
        // 2 000 input at $1 and 300 output at $10 per million tokens.
        assert_eq!(
            (by_kind.total, by_kind.input, by_kind.output),
            (5_000, 2_000, 3_000)
        );
        assert!((spent.amount - 0.005).abs() < 1e-9, "{}", spent.amount);
        assert_eq!(spent.currency, "USD");
        assert!(usage.missing.is_empty(), "{:?}", usage.missing);
    }

    /// With no price for its model, the spend of the key is not known,
    /// and the part says it could not read it (Decision 19 of spec
    /// 2026-11-16-agents-mode).
    #[test]
    fn with_no_price_the_spend_is_not_told() {
        let folder = login_folder_with_session();
        let account =
            account_in(AccountKind::Key, &[profile(AGENT, folder.path())]);

        let usage = usage_at_prices(&account, balance_answer(7.5), no_prices());

        let Ok(usage) = usage else {
            panic!("the part's answer: {usage:?}");
        };
        assert!(usage.spent_this_month.is_none());
        assert_eq!(usage.missing, [UsagePart::SpentThisMonth]);
    }

    /// Decision 19 of spec 2026-11-16-agents-mode: an account found in
    /// no folder gives the part no way to read and no way to tell which
    /// parts it has, so the read fails, and sends nothing.
    #[test]
    fn an_account_in_no_folder_fails_its_read() {
        let mut https = MockHttpsSend::new();
        https.expect_send().never();

        let usage = usage_of(&account_in(AccountKind::Key, &[]), https);

        assert!(matches!(usage, Err(ReadError::Failed(_))), "{usage:?}");
    }

    /// A folder of the agent with no login in it: the read fails with
    /// the need that logs the user in there, not with an empty reading.
    #[test]
    fn a_folder_with_no_login_needs_the_user_to_log_in() {
        let folder = TempDir::new();
        let account =
            account_in(AccountKind::Key, &[profile(AGENT, folder.path())]);
        let mut https = MockHttpsSend::new();
        https.expect_send().never();

        let usage = usage_of(&account, https);

        let Err(ReadError::NeedsUser(need)) = &usage else {
            panic!("a need of the user: {usage:?}");
        };
        assert!(
            matches!(&need.action, NeedAction::Run(command)
                if command.args == ["login"]),
            "{need:?}"
        );
    }

    /// The reading `way` the `programs` test plugin answers, as it crosses
    /// the boundary of the component.
    // A `ReadError` may hold a need, a record the contract can not box.
    #[allow(clippy::result_large_err)]
    fn reading_of(way: &str) -> Result<AccountUsage, ReadError> {
        let cache = TempDir::new();
        let engine =
            PluginEngine::new(cache.path().to_path_buf()).expect("engine");
        let plugin = load_programs_plugin(&engine);
        let mut batch = plugin
            .start_calls(&PartRef::provider("test-provider"))
            .expect("a listed part");

        read_by_way(&mut batch, "/nowhere", way)
    }

    /// A window of `minutes` of `model`, used `percent_used`.
    fn window(
        minutes: u32,
        model: Option<&str>,
        percent_used: f64,
    ) -> LimitWindow {
        LimitWindow {
            length_minutes: Some(minutes),
            model: model.map(String::from),
            percent_used,
            resets_at_ms: None,
            reset_text: None,
        }
    }

    /// Usage with nothing in it.
    fn nothing() -> AccountUsage {
        AccountUsage {
            windows: Vec::new(),
            credits: None,
            extra_usage: None,
            left: None,
            key_limit: None,
            spent_this_month: None,
            plan: None,
            recorded_at_ms: None,
            missing: Vec::new(),
        }
    }

    /// Decision 19 of spec 2026-11-16-agents-mode: a partial reading
    /// crosses the boundary whole, with windows of five hours, a day and
    /// a week, two models of the same length next to the window of every
    /// model, a reset as text with no exact time, and its missing parts.
    #[test]
    fn a_partial_reading_crosses_the_boundary_with_its_missing_parts() {
        let five_hours = LimitWindow {
            reset_text: Some("Resets 5pm".to_string()),
            ..window(300, None, 0.0)
        };

        let usage = reading_of("reading-partial");

        assert_eq!(
            usage,
            Ok(AccountUsage {
                windows: vec![
                    five_hours,
                    window(1440, None, 20.0),
                    window(10080, None, 30.0),
                    window(10080, Some("Opus"), 40.0),
                    window(10080, Some("Sonnet"), 50.0),
                ],
                missing: vec![
                    UsagePart::ModelWindows(10080),
                    UsagePart::ResetTimes,
                    UsagePart::ExtraUsage,
                ],
                ..nothing()
            })
        );
    }

    /// A reading of only the parts the part could not read keeps them.
    #[test]
    fn a_reading_of_only_missing_parts_crosses_the_boundary() {
        let usage = reading_of("reading-missing-only");

        assert_eq!(
            usage,
            Ok(AccountUsage {
                missing: vec![UsagePart::MoneyLeft, UsagePart::SpentThisMonth],
                ..nothing()
            })
        );
    }

    /// The genuine empty answer of an account with no usage to show:
    /// no value and no missing part.
    #[test]
    fn an_empty_success_crosses_the_boundary() {
        assert_eq!(reading_of("reading-empty"), Ok(nothing()));
    }

    /// A failed read keeps its error, here the need of a new login.
    #[test]
    fn a_failed_reading_keeps_its_error() {
        let usage = reading_of("reading-failed");

        let Err(ReadError::NeedsUser(need)) = &usage else {
            panic!("a need of the user: {usage:?}");
        };
        assert_eq!(need.id, "log-in-again");
    }

    /// The bill the example's provider part reads of an organization
    /// found in no folder, with the keys of `given`; `https` serves its
    /// requests.
    // A `ReadError` may hold a need, a record the contract can not box.
    #[allow(clippy::result_large_err)]
    fn bill_with(
        given: &[GivenKey],
        https: MockHttpsSend,
    ) -> Result<Bill, ReadError> {
        let cache = TempDir::new();
        let engine = engine_with(&cache, https, MockKeyringRead::new());
        let plugin = load_example(&engine, &example_env());
        let mut batch = plugin
            .start_calls(&PartRef::provider(PROVIDER))
            .expect("a listed part");
        let days = DayRange {
            first: "2026-11-01".to_string(),
            last: "2026-11-02".to_string(),
        };

        batch
            .provider()
            .expect("a provider part")
            .read_bill(
                &account_in(AccountKind::Organization, &[]),
                given,
                &days,
            )
            .expect("the call")
    }

    /// Issue 20 and issue 02 of spec 2026-11-27-plugins-on-trust: a key
    /// the user gave for a slot a need asked for reaches the next
    /// `read-bill` as text with that slot, and the part puts it into its
    /// request itself.
    #[test]
    fn a_given_key_reaches_the_bill_with_its_slot() {
        let mut https = MockHttpsSend::new();
        https
            .expect_send()
            .withf(|sent| {
                sent.url.starts_with("https://api.example.com/v1/bill?")
                    && sent.headers.iter().any(|(name, value)| {
                        name == "authorization"
                            && value == "Bearer ex-admin-made-up-0001"
                    })
            })
            .times(1)
            .returning(|_| {
                Ok(Response {
                    status: 200,
                    headers: Vec::new(),
                    body: br#"{"days": [{"day": "2026-11-02", "usd": 4.0}]}"#
                        .to_vec(),
                })
            });
        let admin = GivenKey {
            slot: "admin".to_string(),
            key: "ex-admin-made-up-0001".to_string(),
        };

        let bill = bill_with(&[admin], https);

        let Ok(bill) = bill else {
            panic!("the bill: {bill:?}");
        };
        assert_eq!(bill.days[0].cost.amount, 4.0);
    }

    /// With no key under its slot, the part asks the user for one.
    #[test]
    fn a_bill_with_no_given_key_is_a_need_of_the_part() {
        let mut https = MockHttpsSend::new();
        https.expect_send().never();

        let bill = bill_with(&[], https);

        let Err(ReadError::NeedsUser(need)) = bill else {
            panic!("a need: {bill:?}");
        };
        assert!(
            matches!(&need.action, NeedAction::AskKey(ask) if ask.slot.as_deref() == Some("admin")),
            "{need:?}"
        );
    }
}
