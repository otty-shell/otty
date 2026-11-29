//! OTTY's own login of a provider part, as the part that made it tells
//! (spec 2026-11-23-accounts-apart-from-profiles, Decision 6): the agent's
//! official login command pointed at its folder, and the accounts found in
//! that folder alone.

use std::path::Path;

use crate::account::Account;
use crate::command::AgentCommand;
use crate::error::{SourceError, Unavailable};
use crate::own_login::OwnLogin;
use crate::plugin::provider::PluginProvider;

/// The agent's official login command for `login`, pointed at its folder
/// in `plugins_folder`, as the provider part of `providers` that made it
/// gives it. It blocks.
///
/// # Errors
///
/// [`Unavailable::NoLogIn`] when no part of `providers` made it or the
/// part gives no command; a failure of the part.
pub fn log_in_command(
    providers: &[PluginProvider],
    login: &OwnLogin,
    plugins_folder: &Path,
) -> Result<AgentCommand, SourceError> {
    let no_log_in = || SourceError::NotAvailable(Unavailable::NoLogIn);
    let provider = providers
        .iter()
        .find(|part| part.made(login))
        .ok_or_else(no_log_in)?;

    provider
        .log_in(&login.folder_in(plugins_folder))?
        .ok_or_else(no_log_in)
}

/// The accounts the provider part of `providers` that made `login` finds
/// in its folder in `plugins_folder` alone, as after its login tab closed.
/// Only the accounts found in that folder count. It blocks.
///
/// # Errors
///
/// [`Unavailable::NoAccountSource`] when no part of `providers` made it;
/// a failure of the part.
pub fn own_login_accounts(
    providers: &[PluginProvider],
    login: &OwnLogin,
    plugins_folder: &Path,
) -> Result<Vec<Account>, SourceError> {
    let provider = providers
        .iter()
        .find(|part| part.made(login))
        .ok_or(SourceError::NotAvailable(Unavailable::NoAccountSource))?;

    let (mut accounts, _) = provider.accounts(
        &[],
        &[],
        std::slice::from_ref(login),
        plugins_folder,
    )?;

    accounts.retain(|account| account.is_found_in_own_login(login.id()));
    Ok(accounts)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_plugin_host::agents::provider::LoginFolder;

    use super::*;
    use crate::account::{AccountKind, FoundIn};
    use crate::agent::AgentId;
    use crate::plugin::provider::MockProviderPartCalls;
    use crate::provider::ProviderId;

    const PLUGINS_FOLDER: &str = "/home/user/.local/share/otty/plugins";

    fn own_login() -> OwnLogin {
        OwnLogin::new(
            "6f0c1e2a",
            "example",
            ProviderId::new("example-cloud"),
            AgentId::new("coder"),
        )
    }

    fn own_folder() -> PathBuf {
        PathBuf::from(
            "/home/user/.local/share/otty/plugins/example/accounts/6f0c1e2a",
        )
    }

    /// The account the part finds in OTTY's own login folder.
    fn own_account() -> Account {
        Account::new(
            "example",
            ProviderId::new("example-cloud"),
            "key:made-up",
            "dev@example.com",
            AccountKind::Key,
            vec![FoundIn::own_login("6f0c1e2a", own_folder())],
        )
    }

    fn example_cloud(calls: MockProviderPartCalls) -> PluginProvider {
        PluginProvider::made_up("example-cloud", &["coder"], calls)
    }

    /// Decision 6: the part that made the own login gives the agent's own
    /// login command pointed at its folder.
    #[test]
    fn the_part_gives_the_login_command_for_the_folder() {
        let mut calls = MockProviderPartCalls::new();
        calls
            .expect_log_in()
            .withf(|folder| folder == own_folder())
            .times(1)
            .returning(|folder| {
                let home = folder.display().to_string();
                Ok(Some(
                    AgentCommand::new("coder")
                        .with_arg("login")
                        .with_env("CODER_HOME", home),
                ))
            });

        let command = log_in_command(
            &[example_cloud(calls)],
            &own_login(),
            Path::new(PLUGINS_FOLDER),
        );

        assert_eq!(
            command,
            Ok(AgentCommand::new("coder").with_arg("login").with_env(
                "CODER_HOME",
                "/home/user/.local/share/otty/plugins/example/accounts/6f0c1e2a"
            ))
        );
    }

    /// A part that is gone, or that gives no command, can not log in.
    #[test]
    fn with_no_part_or_no_command_there_is_no_login() {
        let mut silent = MockProviderPartCalls::new();
        silent.expect_log_in().returning(|_| Ok(None));

        let no_part =
            log_in_command(&[], &own_login(), Path::new(PLUGINS_FOLDER));
        let no_command = log_in_command(
            &[example_cloud(silent)],
            &own_login(),
            Path::new(PLUGINS_FOLDER),
        );

        let refused = Err(SourceError::NotAvailable(Unavailable::NoLogIn));
        assert_eq!(no_part, refused);
        assert_eq!(no_command, refused);
    }

    /// Decision 6: after the login tab closes, the part that made the own
    /// login is asked about its folder alone.
    #[test]
    fn the_accounts_of_an_own_login_come_from_its_folder_alone() {
        let mut calls = MockProviderPartCalls::new();
        calls
            .expect_accounts()
            .withf(|folders| {
                matches!(folders, [LoginFolder::OwnLogin((id, folder))]
                    if id == "6f0c1e2a"
                        && *folder == own_folder().display().to_string())
            })
            .times(1)
            .returning(|_| Ok((vec![own_account()], Vec::new())));

        let found = own_login_accounts(
            &[example_cloud(calls)],
            &own_login(),
            Path::new(PLUGINS_FOLDER),
        );

        assert_eq!(found, Ok(vec![own_account()]));
    }

    /// An account the part finds there that names another folder only is
    /// not the own login's account.
    #[test]
    fn only_an_account_found_in_the_own_folder_counts() {
        let mut calls = MockProviderPartCalls::new();
        calls.expect_accounts().returning(|_| {
            let elsewhere = Account::new(
                "example",
                ProviderId::new("example-cloud"),
                "key:other",
                "other@example.com",
                AccountKind::Key,
                vec![FoundIn::profile(AgentId::new("coder"), "/home/u/.c")],
            );
            Ok((vec![elsewhere], Vec::new()))
        });

        let found = own_login_accounts(
            &[example_cloud(calls)],
            &own_login(),
            Path::new(PLUGINS_FOLDER),
        );

        assert_eq!(found, Ok(Vec::new()));
    }
}
