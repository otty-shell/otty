//! OTTY's own login of a provider part (spec
//! 2026-11-23-accounts-apart-from-profiles, Decision 6): Add account →
//! "Log in with <agent>" makes an empty folder of OTTY's own,
//! `<plugins folder>/<plugin>/accounts/<id>/` (issue 13), runs the agent's
//! official login command there in a terminal tab, and then asks the
//! provider part for the accounts in that folder. OTTY never handles a
//! password or a login flow itself, and the folder is never a profile: no
//! session or project of it is read.
//!
//! The folder belongs to the plugin that made the login: it sits next to
//! the plugin's version folders, so an update of the plugin keeps it and
//! removing the plugin removes it. The saved profiles keep each own login by
//! its id, the plugin, the provider part and the agent part; the folder is
//! always found from the plugin and the id.

use std::path::{Component, Path, PathBuf};

use crate::agent::AgentId;
use crate::provider::ProviderId;

/// The folder of a plugin's folder that holds the own logins its provider
/// parts made.
const ACCOUNTS_FOLDER: &str = "accounts";

/// One own login: which provider part made it, with which agent part, and
/// the id its folder is named by.
///
/// ```
/// use std::path::{Path, PathBuf};
///
/// use otty_agents::{AgentId, OwnLogin, ProviderId};
///
/// let login = OwnLogin::new(
///     "6f0c1e2a",
///     "example",
///     ProviderId::new("example-cloud"),
///     AgentId::new("coder"),
/// );
///
/// assert_eq!(
///     login.folder_in(Path::new("/data/otty/plugins")),
///     PathBuf::from("/data/otty/plugins/example/accounts/6f0c1e2a")
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnLogin {
    id: String,
    plugin: String,
    provider: ProviderId,
    agent: AgentId,
}

impl OwnLogin {
    /// The id, a plain name its folder is named by.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The id of the plugin whose provider part made it.
    pub fn plugin(&self) -> &str {
        &self.plugin
    }

    /// The id of the provider part that made it, such as `openai`.
    pub fn provider(&self) -> &ProviderId {
        &self.provider
    }

    /// The agent part whose login command logged in there, such as
    /// `codex`.
    pub fn agent(&self) -> &AgentId {
        &self.agent
    }

    /// The own login `id` made by the provider part `provider` of the
    /// plugin `plugin`, logged in with the agent part `agent`.
    pub fn new(
        id: impl Into<String>,
        plugin: impl Into<String>,
        provider: ProviderId,
        agent: AgentId,
    ) -> Self {
        Self {
            id: id.into(),
            plugin: plugin.into(),
            provider,
            agent,
        }
    }

    /// Whether its id and its plugin are plain names: letters, digits,
    /// `-` and `_` only, not empty. Only then does its folder stay inside
    /// the folder of its plugin; the app reads no other own login, such as
    /// one a hand edit of the saved profiles made.
    ///
    /// ```
    /// use otty_agents::{AgentId, OwnLogin, ProviderId};
    ///
    /// let login = |id: &str| {
    ///     let cloud = ProviderId::new("cloud");
    ///     OwnLogin::new(id, "example", cloud, AgentId::new("coder"))
    /// };
    ///
    /// assert!(login("6f0c1e2a").has_plain_names());
    /// assert!(!login("../../.ssh").has_plain_names());
    /// ```
    pub fn has_plain_names(&self) -> bool {
        is_plain_name(&self.id) && is_plain_name(&self.plugin)
    }

    /// Its folder: `<plugin>/accounts/<id>` in the folder of the installed
    /// plugins `plugins_folder`. It stays there only for an own login
    /// with [plain names](Self::has_plain_names).
    pub fn folder_in(&self, plugins_folder: &Path) -> PathBuf {
        plugins_folder
            .join(&self.plugin)
            .join(ACCOUNTS_FOLDER)
            .join(&self.id)
    }

    /// Whether the provider part `provider` of the plugin `plugin` made
    /// it: only that part reads its folder.
    pub fn is_of(&self, plugin: &str, provider: &ProviderId) -> bool {
        self.plugin == plugin && self.provider == *provider
    }
}

/// Whether `folder` is inside the own login folders of a plugin in the
/// folder of the installed plugins `plugins_folder`, at
/// `<plugin>/accounts/` or below it. Such a folder can not be a profile:
/// Remove of an own login, and removing its plugin, delete it.
///
/// ```
/// use std::path::Path;
///
/// let plugins = Path::new("/data/otty/plugins");
///
/// assert!(otty_agents::is_own_login_folder(
///     Path::new("/data/otty/plugins/openai/accounts/6f0c1e2a"),
///     plugins,
/// ));
/// assert!(!otty_agents::is_own_login_folder(
///     Path::new("/home/user/.codex"),
///     plugins,
/// ));
/// ```
pub fn is_own_login_folder(folder: &Path, plugins_folder: &Path) -> bool {
    let Ok(inside) = folder.strip_prefix(plugins_folder) else {
        return false;
    };

    let mut parts = inside.components();
    let plugin = parts.next();
    let accounts = parts.next();
    matches!(plugin, Some(Component::Normal(_)))
        && accounts == Some(Component::Normal(ACCOUNTS_FOLDER.as_ref()))
}

/// Whether `name` can name one folder of the path of an own login:
/// letters, digits, `-` and `_` only, not empty.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|char| {
            char.is_ascii_alphanumeric() || matches!(char, '-' | '_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Issue 13 of spec 2026-11-23-accounts-apart-from-profiles: the
    /// folder of an own login belongs to the plugin that made it,
    /// `<plugins folder>/<plugin>/accounts/<id>/`, next to its version
    /// folders.
    #[test]
    fn the_folder_of_an_own_login_is_under_its_plugin() {
        assert_eq!(
            own_login().folder_in(Path::new(PLUGINS_FOLDER)),
            own_folder()
        );
    }

    /// Issue 13: a folder inside `<plugins folder>/*/accounts/` is an own
    /// login folder, or the folder that holds them; a version folder of a
    /// plugin, the plugins folder itself and a folder elsewhere are not.
    #[test]
    fn a_folder_inside_the_accounts_of_a_plugin_is_an_own_login_folder() {
        let plugins = Path::new(PLUGINS_FOLDER);
        let inside = [
            "/home/user/.local/share/otty/plugins/openai/accounts",
            "/home/user/.local/share/otty/plugins/openai/accounts/6f0c1e2a",
            "/home/user/.local/share/otty/plugins/openai/accounts/a1/.codex",
        ];
        let outside = [
            "/home/user/.local/share/otty/plugins",
            "/home/user/.local/share/otty/plugins/openai",
            "/home/user/.local/share/otty/plugins/openai/0.2.13",
            "/home/user/.local/share/otty/plugins/accounts",
            "/home/user/.local/share/otty/accounts/6f0c1e2a",
            "/home/user/.codex",
        ];

        for folder in inside {
            assert!(
                is_own_login_folder(Path::new(folder), plugins),
                "{folder}"
            );
        }
        for folder in outside {
            assert!(
                !is_own_login_folder(Path::new(folder), plugins),
                "{folder}"
            );
        }
    }

    /// Issue 13: an id or a plugin that could name another folder, or no
    /// folder, is not a plain name.
    #[test]
    fn only_letters_digits_dashes_and_underscores_are_plain_names() {
        let login = |id: &str, plugin: &str| {
            OwnLogin::new(
                id,
                plugin,
                ProviderId::new("example-cloud"),
                AgentId::new("coder"),
            )
        };

        assert!(login("6f0c1e2a", "example").has_plain_names());
        assert!(login("a_1-b", "my-plugin_2").has_plain_names());
        for (id, plugin) in [
            ("", "example"),
            ("..", "example"),
            ("a/b", "example"),
            ("6f0c1e2a", "../other"),
            ("6f0c1e2a", ""),
            ("a b", "example"),
        ] {
            assert!(!login(id, plugin).has_plain_names(), "{id} {plugin}");
        }
    }

    #[test]
    fn an_own_login_belongs_to_the_part_that_made_it() {
        let login = own_login();

        assert!(login.is_of("example", &ProviderId::new("example-cloud")));
        assert!(!login.is_of("other", &ProviderId::new("example-cloud")));
        assert!(!login.is_of("example", &ProviderId::new("other-cloud")));
    }
}
