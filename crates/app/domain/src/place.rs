//! A place in the app that a notification leads to (issues 01 and 23 of spec
//! 2026-11-25-agents-review): pressing the notification opens it, so the
//! notifications feature names a place of another feature without knowing
//! its types.

use std::path::PathBuf;

/// A page of the app a notification leads to. A plain bag of names: the
/// feature that owns the page finds it by them.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_app_domain::place::AppPlace;
///
/// let profile = AppPlace::AgentsProfile {
///     agent: String::from("codex"),
///     folder: PathBuf::from("/home/user/.codex"),
/// };
///
/// assert_ne!(
///     profile,
///     AppPlace::AgentsAccount {
///         plugin: String::from("openai"),
///         account: String::from("chatgpt:made-up"),
///     }
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppPlace {
    /// The page of a profile in Agents mode.
    AgentsProfile {
        /// The id of the profile's agent, such as `codex`.
        agent: String,
        /// The profile's config folder.
        folder: PathBuf,
    },
    /// The page of an account in Agents mode.
    AgentsAccount {
        /// The id of the plugin whose provider part found it.
        plugin: String,
        /// The part's id of the account.
        account: String,
    },
    /// The page of an installed plugin in Plugins mode, such as one whose
    /// files changed outside OTTY (issue 23 of spec
    /// 2026-11-25-agents-review).
    Plugin {
        /// The plugin id.
        plugin: String,
    },
}
