//! The read of the usage of one account (spec
//! 2026-11-23-accounts-apart-from-profiles, Decision 5): the money left, a
//! key limit, or the limits of a subscription. The provider part that
//! found the account reads it in the folders it found it in, any way it
//! can (spec 2026-11-19-agent-plugins, issue 29), with handles to the keys
//! the user gave for it, which OTTY reads again and drops. It may ask a
//! server over the network or start the agent's program, so it runs on a
//! thread of its own.

use std::sync::Arc;
use std::time::SystemTime;

use iced::Task;
use otty_agents::{Account, ApiPrices, GivenKey};
use otty_agents_plugins::PluginProvider;
use otty_app_agents::{AgentsIntent, LoadedAccountUsage};
use otty_app_background::on_own_thread;
use otty_app_login_shell::LoginEnvironment;

use crate::background::read_stopped;
use crate::plugin_parts::ProviderList;

/// Read the usage of `account` in the background by the provider part
/// of `providers` that found it, with the keys the user gave for it
/// (`given`), read from their files or variables, a variable from the copy
/// of the user's login shell environment `login_env` keeps for the home
/// folder. The part reads with a handle to
/// each key, any way it can, in the folders the account was found in; its
/// programs start only when `starts_programs`, and it may price tokens at
/// `prices`, such as what the agent's own sessions spent through a key
/// this month. A key is used for this read only and never logged. The
/// answer comes back as [`AgentsIntent::AccountUsageLoaded`].
///
/// # Example
///
/// ```
/// use std::path::Path;
/// use std::sync::Arc;
///
/// use otty_agents::{Account, AccountKind, ProviderId};
/// use otty_app_login_shell::LoginEnvironment;
///
/// let login_env = Arc::new(LoginEnvironment::new(
///     "/bin/zsh",
///     Path::new("/usr/bin/otty"),
///     Path::new("/home/user"),
/// ));
/// let account = Account::new(
///     "example",
///     ProviderId::new("example-cloud"),
///     "chatgpt:made-up-account",
///     "you@example.com",
///     AccountKind::Subscription,
///     Vec::new(),
/// );
/// let providers: otty_app_agents_io::ProviderList = Arc::from(Vec::new());
/// let read = otty_app_agents_io::load_account_usage(
///     &providers,
///     account,
///     Vec::new(),
///     true,
///     &Arc::default(),
///     &login_env,
/// );
///
/// assert_eq!(read.units(), 1);
/// ```
pub fn load_account_usage(
    providers: &ProviderList,
    account: Account,
    given: Vec<GivenKey>,
    starts_programs: bool,
    prices: &Arc<ApiPrices>,
    login_env: &Arc<LoginEnvironment>,
) -> Task<AgentsIntent> {
    let task = format!(
        "reading the usage of a {} account",
        account.provider().as_str()
    );
    let providers = Arc::clone(providers);
    let prices = Arc::clone(prices);
    let fallback = account.clone();
    let login_env = Arc::clone(login_env);

    on_own_thread(
        task,
        move || {
            read_account_usage(
                &providers,
                account,
                &given,
                starts_programs,
                &prices,
                |name| login_env.variable(login_env.home(), name),
            )
        },
        move || LoadedAccountUsage {
            account: fallback,
            usage: Err(read_stopped()),
            read_at: SystemTime::now(),
            waits_for_screen: false,
        },
        AgentsIntent::AccountUsageLoaded,
    )
}

/// The usage of `account`, read with the keys the user gave for it
/// (`given`), starting programs only when `starts_programs`, its tokens
/// priced at `prices`; `env_var` gives the value of an environment
/// variable. Each call reaches the provider part, which gives no earlier
/// answer again, so the time the read ended is the time OTTY read it; a
/// reading from an older record carries its own time (review of PR #140,
/// point 4). A reading away that OTTY refused a program start keeps its
/// values and waits for one read on screen (owner, 2026-12-17).
fn read_account_usage(
    providers: &[PluginProvider],
    account: Account,
    given: &[GivenKey],
    starts_programs: bool,
    prices: &Arc<ApiPrices>,
    env_var: impl Fn(&str) -> Option<String>,
) -> LoadedAccountUsage {
    let read = otty_agents_plugins::read_account_usage(
        providers,
        &account,
        given,
        starts_programs,
        prices,
        env_var,
    );

    LoadedAccountUsage {
        account,
        waits_for_screen: read.waits_for_screen(),
        usage: read.into_usage(),
        read_at: SystemTime::now(),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;

    use otty_agents::{
        AccountKind, AgentId, FoundIn, ProviderId, SourceError, Unavailable,
    };
    use otty_app_testing::task::task_outputs;
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{
        EXAMPLE_AGENT, EXAMPLE_CLOUD, agents_and_providers_with_shell,
        executable_script, login_env_with, providers_with_example, write,
    };

    /// The login the example plugin found in a made-up folder of the
    /// example agent under `home`, whose `auth.json` now names its email
    /// but holds no key: the agent still works with it, as the owner's
    /// Claude Code profile with no token did (issue 29).
    fn login_without_key(home: &TempDir) -> Account {
        let config_dir = home.path().join(".example-agent-test");
        write(
            &config_dir.join("auth.json"),
            r#"{"email": "dev@example.com"}"#,
        );

        Account::new(
            "example",
            ProviderId::new(EXAMPLE_CLOUD),
            "key:made-up",
            "dev@example.com",
            AccountKind::Key,
            vec![FoundIn::profile(AgentId::new(EXAMPLE_AGENT), config_dir)],
        )
    }

    /// A shell in `home` that only counts its starts and gives no
    /// environment: the plugin process asks it once a program is about to
    /// start, and then starts none, since the made-up agent is on no
    /// `PATH`.
    fn counting_shell(home: &TempDir) -> String {
        let starts = home.path().join("starts");

        executable_script(
            home.path(),
            "counting-shell",
            &format!("echo started >> '{}'\nexit 1", starts.display()),
        )
        .display()
        .to_string()
    }

    fn started(home: &TempDir) -> bool {
        home.path().join("starts").exists()
    }

    /// Issue 29, the owner's case: no key in the login's files, so the
    /// provider part reads the usage with `example-agent usage` in a
    /// hidden terminal in the folder the account was found in. The shell
    /// here is asked for its environment as the terminal is about to
    /// start; it only counts its starts, so the made-up agent never shows
    /// its screen.
    #[test]
    fn a_login_with_no_key_is_read_in_a_hidden_terminal_in_its_folder() {
        let home = TempDir::new("agents-usage-no-key");
        let account = login_without_key(&home);
        let shell = counting_shell(&home);
        let (_, providers) =
            agents_and_providers_with_shell(home.path(), &shell);

        let loaded = read_account_usage(
            &providers,
            account.clone(),
            &[],
            true,
            &Arc::default(),
            |_| None,
        );

        assert!(
            started(&home),
            "`example-agent usage` was not asked to start"
        );
        assert_eq!(loaded.account, account);
    }

    /// While Agents mode is away the provider part starts no hidden
    /// terminal: the read is deferred, OTTY's own restriction and no
    /// answer of the part, and the next read on screen starts it (review
    /// of PR #140, point 2).
    #[test]
    fn a_read_in_the_background_starts_no_hidden_terminal_and_waits() {
        let home = TempDir::new("agents-usage-background");
        let account = login_without_key(&home);
        let shell = counting_shell(&home);
        let (_, providers) =
            agents_and_providers_with_shell(home.path(), &shell);

        let loaded = read_account_usage(
            &providers,
            account,
            &[],
            false,
            &Arc::default(),
            |_| None,
        );

        assert!(!started(&home), "the shell was started");
        assert_eq!(
            loaded.usage,
            Err(SourceError::NotAvailable(
                Unavailable::ProgramsNotStartedAway
            ))
        );
    }

    /// An organization the example plugin found in the folder of the
    /// example agent under `home`, which holds no login now.
    fn organization_in(home: &Path) -> Account {
        Account::new(
            "example",
            ProviderId::new(EXAMPLE_CLOUD),
            "org:made-up-org",
            "Made-up org",
            AccountKind::Organization,
            vec![FoundIn::profile(
                AgentId::new(EXAMPLE_AGENT),
                home.join(".example-agent"),
            )],
        )
    }

    /// An account of a plugin no part of which is installed is not read:
    /// nothing is sent and no test reaches the network.
    #[test]
    fn an_account_no_part_reads_is_not_available_and_nothing_is_sent() {
        let folder = TempDir::new("agents-usage-no-part");
        let account = Account::new(
            "no-such-plugin",
            ProviderId::new(EXAMPLE_CLOUD),
            "org:made-up-org",
            "Made-up org",
            AccountKind::Organization,
            Vec::new(),
        );
        let before = SystemTime::now();

        let loaded = read_account_usage(
            &providers_with_example(folder.path()),
            account.clone(),
            &[],
            true,
            &Arc::default(),
            |_| None,
        );

        assert_eq!(loaded.account, account);
        assert!(loaded.read_at >= before, "the read tells when it ended");
        assert_eq!(
            loaded.usage,
            Err(SourceError::NotAvailable(Unavailable::NoAccountSource))
        );
    }

    #[test]
    fn the_read_runs_in_the_background_and_answers_with_an_intent() {
        let folder = TempDir::new("agents-usage-task");
        let account = organization_in(folder.path());

        let providers = providers_with_example(folder.path());
        let answers = task_outputs(load_account_usage(
            &providers,
            account.clone(),
            Vec::new(),
            false,
            &Arc::default(),
            &login_env_with(&folder, &[]),
        ));

        assert!(matches!(
            answers.as_slice(),
            [AgentsIntent::AccountUsageLoaded(loaded)]
                if loaded.account == account
        ));
    }
}
