//! OTTY's own login on disk (spec 2026-11-23-accounts-apart-from-profiles,
//! Decision 6): a new own login with a fresh id and the login command its
//! provider part gives for its folder, the empty folder
//! `<plugins folder>/<plugin>/accounts/<id>/` made on Continue (issue 13),
//! the question to the part whether the folder holds an account once the
//! login tab closed, and the removal of that folder when it holds none or
//! the user removed its account. Log in again asks the part for the login
//! command of a folder already made. They touch files or call a plugin
//! part, so each runs on a thread of its own. Only the folder of an own
//! login is ever removed, never a profile folder, also through a link.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use iced::Task;
use otty_agents::{AgentId, OwnLogin, ProviderId, SourceError};
use otty_agents_plugins::PluginProvider;
use otty_app_agents::{AgentsIntent, CheckedOwnLogin, PreparedOwnLogin};
use otty_app_i18n::{self as i18n, Key};

use crate::background::{on_own_thread, read_stopped};
use crate::plugin_parts::ProviderList;

/// Make a new own login of the provider part `provider` of the plugin
/// `plugin`, logged in with its agent part `agent`, with a fresh id, and
/// ask the part in the background for the agent's login command pointed
/// at its folder in the folder of the installed plugins `plugins_folder`.
/// Nothing is made on disk. The answer comes back as
/// [`AgentsIntent::OwnLoginPrepared`].
///
/// # Example
///
/// ```
/// use std::path::Path;
/// use std::sync::Arc;
///
/// use otty_agents::{AgentId, ProviderId};
///
/// let providers: otty_app_agents_io::ProviderList = Arc::from(Vec::new());
/// let asked = otty_app_agents_io::prepare_own_login(
///     &providers,
///     Path::new("/home/user/.local/share/otty/plugins"),
///     String::from("example"),
///     ProviderId::new("example-cloud"),
///     AgentId::new("coder"),
/// );
///
/// assert_eq!(asked.units(), 1);
/// ```
pub fn prepare_own_login(
    providers: &ProviderList,
    plugins_folder: &Path,
    plugin: String,
    provider: ProviderId,
    agent: AgentId,
) -> Task<AgentsIntent> {
    let login = OwnLogin::new(new_login_id(), plugin, provider, agent);

    ask_login_command(
        providers,
        plugins_folder,
        login,
        AgentsIntent::OwnLoginPrepared,
    )
}

/// Ask the provider part of `providers` that made `login`, in the
/// background, for the agent's login command pointed at its folder in
/// `plugins_folder`, for Log in again (issue 09 of spec
/// 2026-11-23-accounts-apart-from-profiles). The answer comes back as
/// [`AgentsIntent::LogInAgainPrepared`].
///
/// # Example
///
/// ```
/// use std::path::Path;
/// use std::sync::Arc;
///
/// use otty_agents::{AgentId, OwnLogin, ProviderId};
///
/// let providers: otty_app_agents_io::ProviderList = Arc::from(Vec::new());
/// let login = OwnLogin::new(
///     "6f0c1e2a",
///     "example",
///     ProviderId::new("example-cloud"),
///     AgentId::new("coder"),
/// );
/// let asked = otty_app_agents_io::log_in_again(
///     &providers,
///     Path::new("/home/user/.local/share/otty/plugins"),
///     login,
/// );
///
/// assert_eq!(asked.units(), 1);
/// ```
pub fn log_in_again(
    providers: &ProviderList,
    plugins_folder: &Path,
    login: OwnLogin,
) -> Task<AgentsIntent> {
    ask_login_command(
        providers,
        plugins_folder,
        login,
        AgentsIntent::LogInAgainPrepared,
    )
}

/// Make the empty folder of `login` in the folder of the installed plugins
/// `plugins_folder` in the background. The answer comes back as
/// [`AgentsIntent::OwnLoginFolderMade`] with the error ready to show, in the
/// user's language.
pub fn make_own_login_folder(
    plugins_folder: &Path,
    login: OwnLogin,
) -> Task<AgentsIntent> {
    let plugins_folder = plugins_folder.to_path_buf();
    let answer = login.clone();

    on_own_thread(
        String::from("making the folder of an own login"),
        move || make_folder(&plugins_folder, &login),
        || Err(i18n::t(Key::AgentsSaveStopped).to_string()),
        move |made| AgentsIntent::OwnLoginFolderMade {
            login: answer,
            made,
        },
    )
}

/// Ask the provider part of `providers` that made `login`, in the
/// background, whether its folder in `plugins_folder` holds an account
/// now. The answer comes back as [`AgentsIntent::OwnLoginChecked`].
pub fn check_own_login(
    providers: &ProviderList,
    plugins_folder: &Path,
    login: OwnLogin,
) -> Task<AgentsIntent> {
    let providers = Arc::clone(providers);
    let plugins_folder = plugins_folder.to_path_buf();
    let fallback = login.clone();

    on_own_thread(
        String::from("asking for the accounts of an own login"),
        move || {
            let found = has_account(&providers, &plugins_folder, &login);
            CheckedOwnLogin { login, found }
        },
        move || CheckedOwnLogin {
            login: fallback,
            found: Err(read_stopped()),
        },
        AgentsIntent::OwnLoginChecked,
    )
}

/// Remove the folder of `login` in `plugins_folder` in the background, with
/// everything in it, and nothing else. The folder is kept when it really
/// lies somewhere else, or when one of `profile_folders` really leads into
/// it, both through links (issue 09 of spec 2026-11-25-agents-review). The
/// answer comes back as [`AgentsIntent::OwnLoginFolderRemoved`] with the
/// error ready to show.
pub fn remove_own_login_folder(
    plugins_folder: &Path,
    login: OwnLogin,
    profile_folders: Vec<PathBuf>,
) -> Task<AgentsIntent> {
    let plugins_folder = plugins_folder.to_path_buf();

    on_own_thread(
        String::from("removing the folder of an own login"),
        move || remove_folder(&plugins_folder, &login, &profile_folders),
        || Err(i18n::t(Key::AgentsSaveStopped).to_string()),
        AgentsIntent::OwnLoginFolderRemoved,
    )
}

/// Ask the part that made `login` for its login command in the
/// background; `answer` makes the intent of the answer.
fn ask_login_command(
    providers: &ProviderList,
    plugins_folder: &Path,
    login: OwnLogin,
    answer: fn(PreparedOwnLogin) -> AgentsIntent,
) -> Task<AgentsIntent> {
    let providers = Arc::clone(providers);
    let plugins_folder = plugins_folder.to_path_buf();
    let fallback = login.clone();

    on_own_thread(
        format!("asking {} for its login", login.provider().as_str()),
        move || {
            let command = otty_agents_plugins::log_in_command(
                &providers,
                &login,
                &plugins_folder,
            );
            PreparedOwnLogin { login, command }
        },
        move || PreparedOwnLogin {
            login: fallback,
            command: Err(read_stopped()),
        },
        answer,
    )
}

/// A new id of an own login: 16 hex digits from the system's random seed
/// of a hasher and the time, a plain folder name.
fn new_login_id() -> String {
    let mut hasher = RandomState::new().build_hasher();
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    hasher.write_u128(nanos);
    hasher.write_u32(std::process::id());

    format!("{:016x}", hasher.finish())
}

/// Make the empty folder of `login` in `plugins_folder`, and the folders
/// before it. A folder that is there already is not taken.
fn make_folder(plugins_folder: &Path, login: &OwnLogin) -> Result<(), String> {
    let folder = login.folder_in(plugins_folder);
    let not_made = |error: std::io::Error| {
        folder_text(Key::TplAgentsOwnFolderNotMade, &folder, &error)
    };

    if let Some(accounts) = folder.parent() {
        std::fs::create_dir_all(accounts).map_err(not_made)?;
    }
    std::fs::create_dir(&folder).map_err(not_made)
}

/// Whether the part of `providers` that made `login` finds an account in
/// its folder in `plugins_folder`.
fn has_account(
    providers: &[PluginProvider],
    plugins_folder: &Path,
    login: &OwnLogin,
) -> Result<bool, SourceError> {
    let accounts = otty_agents_plugins::own_login_accounts(
        providers,
        login,
        plugins_folder,
    )?;

    Ok(!accounts.is_empty())
}

/// Remove the folder of `login` in `plugins_folder` with what it holds. A
/// folder that is gone already is removed. The real paths, every link
/// resolved, decide: the folder must really be the one in the real plugins
/// folder, and no folder of `profile_folders` may really lie in it.
fn remove_folder(
    plugins_folder: &Path,
    login: &OwnLogin,
    profile_folders: &[PathBuf],
) -> Result<(), String> {
    let folder = login.folder_in(plugins_folder);
    let not_removed = |error: std::io::Error| {
        folder_text(Key::TplAgentsOwnFolderNotRemoved, &folder, &error)
    };
    let kept = |reason: Key| {
        i18n::filled(
            Key::TplAgentsOwnFolderNotRemoved,
            &[
                ("path", &folder.display().to_string()),
                ("error", i18n::t(reason)),
            ],
        )
    };

    let real = match std::fs::canonicalize(&folder) {
        Ok(real) => real,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(());
        },
        Err(error) => return Err(not_removed(error)),
    };
    let real_plugins =
        std::fs::canonicalize(plugins_folder).map_err(not_removed)?;
    if real != login.folder_in(&real_plugins) {
        return Err(kept(Key::AgentsOwnFolderLeadsOut));
    }
    let is_used = profile_folders
        .iter()
        .filter_map(|profile| std::fs::canonicalize(profile).ok())
        .any(|profile| profile.starts_with(&real));
    if is_used {
        return Err(kept(Key::AgentsOwnFolderUsedByProfile));
    }

    match std::fs::remove_dir_all(&folder) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(not_removed(error)),
    }
}

/// The text `key` of `folder` and the system's reason `error`, in the
/// user's language.
fn folder_text(key: Key, folder: &Path, error: &std::io::Error) -> String {
    i18n::filled(
        key,
        &[
            ("path", &folder.display().to_string()),
            ("error", &format!("{error}")),
        ],
    )
}

#[cfg(test)]
mod tests {
    use otty_agents::{AgentId, OwnLogin, ProviderId};
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::{
        EXAMPLE_AGENT, EXAMPLE_CLOUD, providers_with_example, write,
    };

    fn example_login(id: &str) -> OwnLogin {
        OwnLogin::new(
            id,
            "example",
            ProviderId::new(EXAMPLE_CLOUD),
            AgentId::new(EXAMPLE_AGENT),
        )
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 6 and issue
    /// 13: Continue makes an empty folder
    /// `<plugins folder>/<plugin>/accounts/<id>/`.
    #[test]
    fn the_folder_of_a_new_own_login_is_made_empty_under_its_plugin() {
        let plugins = TempDir::new("own-login-make");
        let login = example_login("6f0c1e2a");

        let made = make_folder(plugins.path(), &login);

        let folder = plugins
            .path()
            .join("example")
            .join("accounts")
            .join("6f0c1e2a");
        assert_eq!(made, Ok(()));
        assert!(folder.is_dir());
        assert_eq!(std::fs::read_dir(&folder).expect("a folder").count(), 0);
    }

    /// A folder that is there already is not taken: it may hold another
    /// login.
    #[test]
    fn a_folder_that_is_there_already_is_not_made_again() {
        let plugins = TempDir::new("own-login-there");
        let login = example_login("6f0c1e2a");
        write(&login.folder_in(plugins.path()).join("a.json"), "{}");

        let made = make_folder(plugins.path(), &login);

        assert!(made.is_err(), "{made:?}");
    }

    /// Each new own login gets an id of its own, a plain name.
    #[test]
    fn each_new_own_login_gets_a_new_plain_id() {
        let ids: Vec<String> = (0..20).map(|_| new_login_id()).collect();

        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");
        assert!(ids.iter().all(|id| {
            id.len() == 16 && id.chars().all(|char| char.is_ascii_hexdigit())
        }));
    }

    /// Decision 6: once the login tab closes, the provider part is asked
    /// about the folder: nothing there is no login, the login of the
    /// example agent there is an account.
    #[test]
    fn the_part_tells_whether_the_folder_holds_an_account() {
        let home = TempDir::new("own-login-check");
        let plugins = home.path().join("data").join("plugins");
        let providers = providers_with_example(home.path());
        let empty = example_login("a1");
        let logged_in = example_login("b2");
        std::fs::create_dir_all(empty.folder_in(&plugins)).expect("a folder");
        let folder = logged_in.folder_in(&plugins);
        write(
            &folder.join("auth.json"),
            r#"{"api_key": "ex-made-up-key-0003", "email": "own@example.com"}"#,
        );

        let nothing = has_account(&providers, &plugins, &empty);
        let found = has_account(&providers, &plugins, &logged_in);

        assert_eq!(nothing, Ok(false));
        assert_eq!(found, Ok(true));
    }

    /// Only the folder of the own login goes: the other own logins and the
    /// folder of the plugin stay.
    #[test]
    fn removing_the_folder_of_an_own_login_removes_it_only() {
        let plugins = TempDir::new("own-login-remove");
        let gone = example_login("a1");
        let kept = example_login("b2");
        write(&gone.folder_in(plugins.path()).join("x.json"), "{}");
        write(&kept.folder_in(plugins.path()).join("y.json"), "{}");

        let removed = remove_folder(plugins.path(), &gone, &[]);

        assert_eq!(removed, Ok(()));
        assert!(!gone.folder_in(plugins.path()).exists());
        assert!(kept.folder_in(plugins.path()).join("y.json").exists());
    }

    /// The line of a folder of `login` in `plugins` kept for `reason`.
    fn kept_line(plugins: &Path, login: &OwnLogin, reason: Key) -> String {
        i18n::filled(
            Key::TplAgentsOwnFolderNotRemoved,
            &[
                ("path", &login.folder_in(plugins).display().to_string()),
                ("error", i18n::t(reason)),
            ],
        )
    }

    /// Issue 09 of spec 2026-11-25-agents-review: a profile whose folder
    /// is a link into the own login's folder, or a folder below a link to
    /// it, keeps that folder: Remove never deletes a profile's folder. An
    /// unrelated profile does not.
    #[cfg(unix)]
    #[test]
    fn a_folder_a_profile_leads_into_through_a_link_is_kept() {
        let home = TempDir::new("own-login-profile-link");
        let plugins = home.path().join("plugins");
        let login = example_login("a1");
        let folder = login.folder_in(&plugins);
        write(&folder.join("x.json"), "{}");
        let link = home.path().join("work-link");
        std::os::unix::fs::symlink(&folder, &link).expect("a link");
        let plugin_link = home.path().join("plugin-link");
        std::os::unix::fs::symlink(plugins.join("example"), &plugin_link)
            .expect("a link");
        let below = plugin_link.join("accounts/a1");
        let unrelated = home.path().join(".example-agent");
        std::fs::create_dir_all(&unrelated).expect("a folder");

        let through_link = remove_folder(&plugins, &login, &[link]);
        let through_folder_link =
            remove_folder(&plugins, &login, &[unrelated.clone(), below]);
        let line =
            kept_line(&plugins, &login, Key::AgentsOwnFolderUsedByProfile);

        assert_eq!(through_link, Err(line.clone()));
        assert_eq!(through_folder_link, Err(line));
        assert!(folder.join("x.json").exists());
        assert_eq!(remove_folder(&plugins, &login, &[unrelated]), Ok(()));
        assert!(!folder.exists());
    }

    /// Issue 09: an own login's folder that really is somewhere else, as
    /// when the plugin's `accounts` folder is a link, is not deleted.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_leads_out_of_its_plugin_is_kept() {
        let home = TempDir::new("own-login-leads-out");
        let plugins = home.path().join("plugins");
        let elsewhere = home.path().join("projects");
        write(&elsewhere.join("a1/notes.txt"), "mine");
        std::fs::create_dir_all(plugins.join("example")).expect("a folder");
        std::os::unix::fs::symlink(
            &elsewhere,
            plugins.join("example/accounts"),
        )
        .expect("a link");
        let login = example_login("a1");

        let removed = remove_folder(&plugins, &login, &[]);

        assert_eq!(
            removed,
            Err(kept_line(&plugins, &login, Key::AgentsOwnFolderLeadsOut))
        );
        assert!(elsewhere.join("a1/notes.txt").exists());
    }
}
