//! The content of `agents.json`: the profiles the user added, what they
//! changed in the default profiles, the user's names and hidden accounts,
//! the hidden profiles, where the keys the user gave for the accounts are
//! kept, OTTY's own logins, and two choices of the mode: that the Found by
//! OTTY report was shown, and which plugins may read the system keyring
//! (spec Decisions 1 and 7; spec 2026-11-19-agent-plugins, issue 20).
//!
//! It holds names and paths only, never a secret. The text of the file and
//! reading and writing it are the job of `otty-app-agents-io`. A default
//! profile is kept under its agent's id with only the parts the user
//! changed; an account by the plugin whose provider part found it and the
//! part's id of the account (spec 2026-11-23-accounts-apart-from-profiles,
//! "What OTTY stores"); a hidden profile by its agent and its config
//! folder, so a default profile the user did not change can be hidden too.
//!
//! An own login is OTTY's own login of a provider part (spec
//! 2026-11-23-accounts-apart-from-profiles, Decision 6), kept by its id;
//! it is no hidden profile.
//!
//! An account entry keeps only the user's choices: a name, Hide, and where
//! the keys the user gave for it are, each under the slot of the plugin
//! part that asked for it: a file or an environment variable; the key
//! itself is never kept. The id is the part's own, which it keeps the
//! same between reads, so the choices survive a renewed token.
//!
//! The entries of an agent or a plugin no entry of the registry names,
//! such as one that is off or failed to load, are kept as they are, so
//! they come back when the plugin does (spec 2026-11-19-agent-plugins,
//! "`agents.json`"). Removing a plugin forgets what is kept for it: its
//! accounts with the places of the keys the user gave them, its own logins
//! and its keyring allowance, so a plugin installed later under the same
//! id starts with nothing (issue 07 of spec 2026-11-25-agents-review).

mod hidden_profiles;
mod saved_accounts;

use std::path::Path;

use otty_agents::{
    Account, AgentId, DefaultProfileChanges, GivenKey, KeyRef, OwnLogin,
    Profile,
};

pub use self::hidden_profiles::HiddenProfile;
pub use self::saved_accounts::SavedAccount;

/// The content of `agents.json`: the profiles the user added, what they
/// changed in the default profiles, the user's names and hidden accounts,
/// the hidden profiles, where the keys the user gave for the accounts are
/// kept, and OTTY's own logins.
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_agents::{AgentId, Profile};
/// use otty_app_agents::SavedProfiles;
///
/// let work = Profile::added(
///     AgentId::new("coder"),
///     "Coder (Work)",
///     PathBuf::from("/home/user/.coder-work"),
/// );
///
/// let saved = SavedProfiles::default().with_added(work.clone());
///
/// assert_eq!(saved.added(), [work]);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavedProfiles {
    default_changes: Vec<DefaultProfileChanges>,
    added: Vec<Profile>,
    accounts: Vec<SavedAccount>,
    hidden_profiles: Vec<HiddenProfile>,
    own_logins: Vec<OwnLogin>,
    is_found_report_shown: bool,
    keyring_plugins: Vec<String>,
}

impl SavedProfiles {
    /// OTTY's own logins, in the order they were made, of every plugin,
    /// whether or not it is installed.
    pub fn own_logins(&self) -> &[OwnLogin] {
        &self.own_logins
    }

    /// What the user changed in the default profiles, one entry for each
    /// agent, of every agent, whether or not a plugin reads it.
    pub fn default_changes(&self) -> &[DefaultProfileChanges] {
        &self.default_changes
    }

    /// What the user changed in the default profile of `agent`, if
    /// anything.
    pub fn default_changes_of(
        &self,
        agent: &AgentId,
    ) -> Option<&DefaultProfileChanges> {
        self.default_changes
            .iter()
            .find(|changes| changes.agent() == agent)
    }

    /// The profiles the user added, in the order they were added.
    pub fn added(&self) -> &[Profile] {
        &self.added
    }

    /// The choices kept for the accounts, of every plugin, each entry
    /// keeping something.
    pub fn accounts(&self) -> &[SavedAccount] {
        &self.accounts
    }

    /// The profiles the user hid, of every agent.
    pub fn hidden_profiles(&self) -> &[HiddenProfile] {
        &self.hidden_profiles
    }

    /// The plugins whose parts the user allowed to read the system
    /// keyring, each once.
    pub fn keyring_allowed_plugins(&self) -> &[String] {
        &self.keyring_plugins
    }

    /// The keys the user gave for `account` after needs of plugin parts
    /// asked for them, each with its slot; empty when none.
    pub fn given_keys_of(&self, account: &Account) -> &[GivenKey] {
        self.saved_account(account)
            .map_or(&[], |saved| saved.given_keys.as_slice())
    }

    /// The name the user gave `account`, if any (spec 2026-11-19,
    /// Decision 7).
    pub fn account_name(&self, account: &Account) -> Option<&str> {
        self.saved_account(account)?.name.as_deref()
    }

    /// Whether the user hid `account`: OTTY does not read it (spec
    /// 2026-11-19, Decision 7).
    pub fn is_account_hidden(&self, account: &Account) -> bool {
        self.saved_account(account)
            .is_some_and(|saved| saved.is_hidden)
    }

    /// Whether the user hid `profile`, by its agent and its config folder:
    /// OTTY does not read it (spec 2026-11-19, Decision 7).
    pub fn is_profile_hidden(&self, profile: &Profile) -> bool {
        self.hidden_profiles
            .iter()
            .any(|hidden| hidden.is_of(profile))
    }

    /// Whether the Found by OTTY report was shown once: it opens by itself
    /// on the first start only (spec Decision 2).
    pub fn is_found_report_shown(&self) -> bool {
        self.is_found_report_shown
    }

    /// Whether the user allowed the parts of the plugin `plugin` to read
    /// the entries of the system keyring they declare (spec 2026-11-19,
    /// Decision 8; issue 07 of spec 2026-11-25-agents-review).
    ///
    /// ```
    /// use otty_app_agents::SavedProfiles;
    ///
    /// let saved = SavedProfiles::default().with_keyring_allowed_for("example");
    ///
    /// assert!(saved.is_keyring_allowed_for("example"));
    /// assert!(!saved.is_keyring_allowed_for("other"));
    /// ```
    pub fn is_keyring_allowed_for(&self, plugin: &str) -> bool {
        self.keyring_plugins.iter().any(|allowed| allowed == plugin)
    }

    /// The same content with `changes` to the default profile of their
    /// agent, in place of the earlier changes of that agent.
    pub fn with_default_changes(
        mut self,
        changes: DefaultProfileChanges,
    ) -> Self {
        self.default_changes
            .retain(|earlier| earlier.agent() != changes.agent());
        self.default_changes.push(changes);
        self
    }

    /// The same content with the default profile `editing`, of the agent
    /// whose own name is `agent_name`, saved as the user left it,
    /// `edited`: its name and config folder.
    ///
    /// Only what differs from the agent's own is kept: a name other than
    /// the agent's name, and the folder only when the user changed it, so
    /// a profile that follows the agent's variable keeps following it; a
    /// folder the user moved it to before stays.
    ///
    /// ```
    /// use std::path::PathBuf;
    ///
    /// use otty_agents::{AgentId, Profile};
    /// use otty_app_agents::SavedProfiles;
    ///
    /// let coder = Profile::default_for(
    ///     AgentId::new("coder"),
    ///     "Coder",
    ///     PathBuf::from("/home/user/.coder"),
    /// );
    /// let renamed = Profile::default_for(
    ///     AgentId::new("coder"),
    ///     "Coder (Home)",
    ///     PathBuf::from("/home/user/.coder"),
    /// );
    ///
    /// let saved =
    ///     SavedProfiles::default().with_default_edited("Coder", &coder, renamed);
    /// let changes = saved.default_changes_of(&AgentId::new("coder"));
    ///
    /// assert_eq!(
    ///     changes.and_then(|changes| changes.name()),
    ///     Some("Coder (Home)")
    /// );
    /// assert_eq!(changes.and_then(|changes| changes.config_dir()), None);
    /// ```
    pub fn with_default_edited(
        self,
        agent_name: &str,
        editing: &Profile,
        edited: Profile,
    ) -> Self {
        let agent = editing.agent();
        let moved_before = self
            .default_changes_of(agent)
            .and_then(DefaultProfileChanges::config_dir)
            .map(Path::to_path_buf);

        let mut changes = DefaultProfileChanges::new(agent.clone());
        if edited.name() != agent_name {
            changes = changes.with_name(edited.name());
        }
        if edited.config_dir() != editing.config_dir() {
            changes =
                changes.with_config_dir(edited.config_dir().to_path_buf());
        } else if let Some(moved) = moved_before {
            changes = changes.with_config_dir(moved);
        }

        self.with_default_changes(changes)
    }

    /// The same content, remembering that the Found by OTTY report was
    /// shown.
    pub fn with_found_report_shown(mut self) -> Self {
        self.is_found_report_shown = true;
        self
    }

    /// The same content, remembering that the user allowed the parts of
    /// the plugin `plugin` to read the system keyring.
    pub fn with_keyring_allowed_for(mut self, plugin: &str) -> Self {
        if !self.is_keyring_allowed_for(plugin) {
            self.keyring_plugins.push(plugin.to_string());
        }
        self
    }

    /// The same content with one more own login, at the end.
    pub fn with_own_login(mut self, login: OwnLogin) -> Self {
        self.own_logins.push(login);
        self
    }

    /// The same content without the own login `id`. Only the entry goes:
    /// its folder is the app's to delete.
    pub fn without_own_login(mut self, id: &str) -> Self {
        self.own_logins.retain(|login| login.id() != id);
        self
    }

    /// The same content without anything kept for the plugin `plugin`, as
    /// after the user removed it: its accounts, with their names, Hide and
    /// the places of the keys the user gave them, its own logins, whose
    /// folders went with the plugin, and its keyring allowance (issue 13
    /// of spec 2026-11-23-accounts-apart-from-profiles; issue 07 of spec
    /// 2026-11-25-agents-review). The keys stay where they are: only
    /// their places are forgotten.
    ///
    /// ```
    /// use otty_agents::{Account, AccountKind, KeyRef, ProviderId};
    /// use otty_app_agents::SavedProfiles;
    ///
    /// let organization = Account::new(
    ///     "example",
    ///     ProviderId::new("example-cloud"),
    ///     "org:made-up",
    ///     "Made-up org",
    ///     AccountKind::Organization,
    ///     Vec::new(),
    /// );
    /// let key = KeyRef::EnvVar("EXAMPLE_ORG_KEY".into());
    /// let saved = SavedProfiles::default()
    ///     .with_given_key_of(&organization, "admin", Some(key))
    ///     .with_keyring_allowed_for("example");
    ///
    /// let removed = saved.without_plugin("example");
    ///
    /// assert!(removed.given_keys_of(&organization).is_empty());
    /// assert!(!removed.is_keyring_allowed_for("example"));
    /// ```
    pub fn without_plugin(mut self, plugin: &str) -> Self {
        self.accounts.retain(|saved| saved.key.plugin() != plugin);
        self.own_logins.retain(|login| login.plugin() != plugin);
        self.keyring_plugins.retain(|allowed| allowed != plugin);
        self
    }

    /// The same content with one more profile the user added.
    pub fn with_added(mut self, profile: Profile) -> Self {
        self.added.push(profile);
        self
    }

    /// The same content with the added profile of `agent` named `name`
    /// replaced by `profile`, in its place. A profile that is not saved
    /// is added at the end.
    ///
    /// Names are unique
    /// ([`check_profile_name`](otty_agents::check_profile_name)),
    /// so the agent and the name find one profile.
    pub fn with_added_replaced(
        mut self,
        agent: &AgentId,
        name: &str,
        profile: Profile,
    ) -> Self {
        let position = self
            .added
            .iter()
            .position(|saved| saved.agent() == agent && saved.name() == name);

        match position {
            Some(position) => self.added[position] = profile,
            None => self.added.push(profile),
        }

        self
    }

    /// The same content without the added profile of `agent` named `name`.
    /// Only the entry goes: its config folder stays where it is.
    pub fn without_added(mut self, agent: &AgentId, name: &str) -> Self {
        self.added
            .retain(|saved| !(saved.agent() == agent && saved.name() == name));
        self
    }

    /// The same content with `key` as the place of the key the user gave
    /// for `account` under `slot`, in place of the one given before, or
    /// with no key under `slot`.
    ///
    /// ```
    /// use otty_agents::{Account, AccountKind, GivenKey, KeyRef, ProviderId};
    /// use otty_app_agents::SavedProfiles;
    ///
    /// let organization = Account::new(
    ///     "example",
    ///     ProviderId::new("example-cloud"),
    ///     "org:made-up",
    ///     "Made-up org",
    ///     AccountKind::Organization,
    ///     Vec::new(),
    /// );
    /// let key = KeyRef::EnvVar("EXAMPLE_ORG_KEY".into());
    ///
    /// let saved = SavedProfiles::default().with_given_key_of(
    ///     &organization,
    ///     "admin",
    ///     Some(key.clone()),
    /// );
    ///
    /// assert_eq!(
    ///     saved.given_keys_of(&organization),
    ///     [GivenKey::new("admin", key)]
    /// );
    /// ```
    pub fn with_given_key_of(
        self,
        account: &Account,
        slot: &str,
        key: Option<KeyRef>,
    ) -> Self {
        self.with_account_changed(account, |saved| {
            saved.given_keys.retain(|given| given.slot() != slot);
            if let Some(key) = key {
                saved.given_keys.push(GivenKey::new(slot, key));
            }
        })
    }

    /// The same content with `name` as the user's name of `account`, or
    /// with none, so it is shown by the name its part gives again. The
    /// name is kept by the account's plugin and id, so it stays when the
    /// part reads the account again.
    ///
    /// ```
    /// use otty_agents::{Account, AccountKind, ProviderId};
    /// use otty_app_agents::SavedProfiles;
    ///
    /// let login = Account::new(
    ///     "example",
    ///     ProviderId::new("other-cloud"),
    ///     "chatgpt:made-up-account",
    ///     "you@example.com",
    ///     AccountKind::Subscription,
    ///     Vec::new(),
    /// );
    ///
    /// let saved = SavedProfiles::default()
    ///     .with_account_name(&login, Some("Login (Home)".into()));
    ///
    /// assert_eq!(saved.account_name(&login), Some("Login (Home)"));
    /// ```
    pub fn with_account_name(
        self,
        account: &Account,
        name: Option<String>,
    ) -> Self {
        self.with_account_changed(account, |saved| saved.name = name)
    }

    /// The same content with `account` hidden or shown again, kept by its
    /// plugin and id.
    pub fn with_account_hidden(
        self,
        account: &Account,
        is_hidden: bool,
    ) -> Self {
        self.with_account_changed(account, |saved| saved.is_hidden = is_hidden)
    }

    /// The same content with the choices `saved` for one account at the
    /// end, as the file lists them; an entry that keeps nothing is not
    /// kept.
    pub fn with_saved_account(mut self, saved: SavedAccount) -> Self {
        if !saved.is_empty() {
            self.accounts.push(saved);
        }
        self
    }

    /// The same content with the profile `hidden` hid at the end, as the
    /// file lists it.
    pub fn with_hidden_profile(mut self, hidden: HiddenProfile) -> Self {
        self.hidden_profiles.push(hidden);
        self
    }

    /// The same content with `profile` hidden or shown again, kept by its
    /// agent and its config folder.
    pub fn with_profile_hidden(
        mut self,
        profile: &Profile,
        is_hidden: bool,
    ) -> Self {
        self.hidden_profiles.retain(|hidden| !hidden.is_of(profile));
        if is_hidden {
            self.hidden_profiles.push(HiddenProfile::of(profile));
        }

        self
    }

    /// The choices kept for `account`, if any.
    fn saved_account(&self, account: &Account) -> Option<&SavedAccount> {
        self.accounts.iter().find(|saved| saved.is_of(account))
    }

    /// The same content with the choices for `account` changed by
    /// `change`, in their place or in a new entry at the end. An entry
    /// left with nothing to keep goes.
    fn with_account_changed(
        mut self,
        account: &Account,
        change: impl FnOnce(&mut SavedAccount),
    ) -> Self {
        let position =
            self.accounts.iter().position(|saved| saved.is_of(account));
        let mut saved = match position {
            Some(position) => self.accounts.remove(position),
            None => SavedAccount::of(account),
        };

        change(&mut saved);

        if !saved.is_empty() {
            let at = position.unwrap_or(self.accounts.len());
            self.accounts.insert(at, saved);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use otty_agents::{AccountKind, ProviderId};

    use super::*;
    use crate::testing::made_up_organization as organization;

    fn claude_id() -> AgentId {
        AgentId::new("claude-code")
    }

    fn codex_id() -> AgentId {
        AgentId::new("codex")
    }

    fn content() -> SavedProfiles {
        SavedProfiles::default()
            .with_default_changes(
                DefaultProfileChanges::new(claude_id())
                    .with_name("Claude Code (Home)")
                    .with_config_dir(PathBuf::from("/data/claude")),
            )
            .with_default_changes(
                DefaultProfileChanges::new(codex_id())
                    .with_name("Codex (Home)"),
            )
            .with_added(Profile::added(
                claude_id(),
                "Claude Code (Work)",
                PathBuf::from("/home/user/.claude-work"),
            ))
            .with_added(Profile::added(
                codex_id(),
                "Codex (Work)",
                PathBuf::from("/home/user/.codex-work"),
            ))
            .with_given_key_of(
                &organization("00000000-0000-4000-8000-00000000000b"),
                "admin",
                Some(KeyRef::File(PathBuf::from(
                    "/home/user/.config/anthropic-org-key",
                ))),
            )
    }

    /// The default Writer profile in `/home/user/.writer`.
    fn default_claude() -> Profile {
        Profile::default_for(
            claude_id(),
            "Claude Code",
            PathBuf::from("/home/user/.claude"),
        )
    }

    #[test]
    fn an_edited_default_profile_keeps_only_what_differs_from_the_agent() {
        let renamed_and_moved = Profile::default_for(
            claude_id(),
            "Claude Code (Home)",
            PathBuf::from("/data/claude"),
        );

        let kept = SavedProfiles::default().with_default_edited(
            "Claude Code",
            &default_claude(),
            default_claude(),
        );
        let changed = SavedProfiles::default().with_default_edited(
            "Claude Code",
            &default_claude(),
            renamed_and_moved,
        );

        assert_eq!(
            kept,
            SavedProfiles::default()
                .with_default_changes(DefaultProfileChanges::new(claude_id()))
        );
        assert_eq!(
            changed,
            SavedProfiles::default().with_default_changes(
                DefaultProfileChanges::new(claude_id())
                    .with_name("Claude Code (Home)")
                    .with_config_dir(PathBuf::from("/data/claude"))
            )
        );
    }

    /// The folder is written only when the user changed it, so a profile
    /// that follows the agent's variable keeps following it; a folder the
    /// user moved it to before stays.
    #[test]
    fn an_edit_that_keeps_the_folder_keeps_the_folder_moved_before() {
        let moved = Profile::default_for(
            claude_id(),
            "Claude Code",
            PathBuf::from("/data/claude"),
        );
        let saved = SavedProfiles::default().with_default_changes(
            DefaultProfileChanges::new(claude_id())
                .with_config_dir(PathBuf::from("/data/claude")),
        );
        let renamed = Profile::default_for(
            claude_id(),
            "Claude Code (Home)",
            PathBuf::from("/data/claude"),
        );

        let edited = saved.with_default_edited("Claude Code", &moved, renamed);

        assert_eq!(
            edited,
            SavedProfiles::default().with_default_changes(
                DefaultProfileChanges::new(claude_id())
                    .with_name("Claude Code (Home)")
                    .with_config_dir(PathBuf::from("/data/claude"))
            )
        );
    }

    /// Issue 20: a key given again under the same slot replaces the one
    /// before; other slots stay, and none removes the slot.
    #[test]
    fn a_key_given_again_under_its_slot_replaces_the_one_before() {
        let organization = organization("made-up-org");
        let place = |name: &str| KeyRef::EnvVar(name.to_string());

        let saved = SavedProfiles::default()
            .with_given_key_of(&organization, "admin", Some(place("FIRST")))
            .with_given_key_of(&organization, "other", Some(place("OTHER")))
            .with_given_key_of(&organization, "admin", Some(place("SECOND")));
        let removed =
            saved
                .clone()
                .with_given_key_of(&organization, "admin", None);

        assert_eq!(
            saved.given_keys_of(&organization),
            [
                GivenKey::new("other", place("OTHER")),
                GivenKey::new("admin", place("SECOND")),
            ]
        );
        assert_eq!(
            removed.given_keys_of(&organization),
            [GivenKey::new("other", place("OTHER"))]
        );
    }

    /// Issue 07 of spec 2026-11-25-agents-review: removing a plugin
    /// forgets everything OTTY keeps for it: its accounts with their
    /// names, Hide and the places of the keys the user gave them, its own
    /// logins and its keyring allowance. The entries of other plugins and
    /// the profiles stay.
    #[test]
    fn a_removed_plugin_leaves_nothing_of_its_own_in_the_file() {
        let of_plugin = |plugin: &str, id: &str| {
            Account::new(
                plugin,
                ProviderId::new("anthropic"),
                id,
                "dev@example.com",
                AccountKind::Organization,
                Vec::new(),
            )
        };
        let own_login = |plugin: &str, id: &str| {
            OwnLogin::new(id, plugin, ProviderId::new("anthropic"), claude_id())
        };
        let admin_key = || Some(KeyRef::EnvVar(String::from("ORG_KEY")));
        let others = || {
            content()
                .with_account_name(
                    &of_plugin("other", "org:a"),
                    Some(String::from("Acme")),
                )
                .with_given_key_of(
                    &of_plugin("other", "org:b"),
                    "admin",
                    admin_key(),
                )
                .with_own_login(own_login("other", "c3"))
                .with_keyring_allowed_for("other")
        };
        let saved = others()
            .with_given_key_of(
                &of_plugin("anthropic", "org:a"),
                "admin",
                admin_key(),
            )
            .with_account_name(
                &of_plugin("anthropic", "org:b"),
                Some(String::from("Home")),
            )
            .with_account_hidden(&of_plugin("anthropic", "org:c"), true)
            .with_own_login(own_login("anthropic", "a1"))
            .with_keyring_allowed_for("anthropic");

        let removed = saved.without_plugin("anthropic");

        assert_eq!(removed, others());
        assert!(
            removed
                .given_keys_of(&of_plugin("anthropic", "org:a"))
                .is_empty()
        );
        assert!(!removed.is_keyring_allowed_for("anthropic"));
    }

    #[test]
    fn an_added_profile_is_replaced_in_its_place() {
        let edited = Profile::added(
            claude_id(),
            "Claude Code (Office)",
            PathBuf::from("/data/claude-office"),
        );

        let saved = content().with_added_replaced(
            &claude_id(),
            "Claude Code (Work)",
            edited.clone(),
        );

        let names: Vec<_> = saved.added().iter().map(Profile::name).collect();
        assert_eq!(names, ["Claude Code (Office)", "Codex (Work)"]);
        assert_eq!(saved.added()[0], edited);
    }

    #[test]
    fn replacing_a_profile_that_is_not_saved_adds_it() {
        let profile = Profile::added(
            codex_id(),
            "Codex (New)",
            PathBuf::from("/data/codex"),
        );

        let saved = SavedProfiles::default().with_added_replaced(
            &codex_id(),
            "Codex (Gone)",
            profile.clone(),
        );

        assert_eq!(saved.added(), [profile]);
    }

    #[test]
    fn an_added_profile_is_removed_by_its_agent_and_name() {
        let saved = content()
            .without_added(&codex_id(), "Claude Code (Work)")
            .without_added(&claude_id(), "Claude Code (Work)");

        let names: Vec<_> = saved.added().iter().map(Profile::name).collect();
        assert_eq!(names, ["Codex (Work)"]);
        assert_eq!(
            saved.default_changes_of(&codex_id()),
            content().default_changes_of(&codex_id())
        );
    }

    #[test]
    fn new_changes_of_an_agent_replace_its_earlier_ones() {
        let saved = SavedProfiles::default()
            .with_default_changes(
                DefaultProfileChanges::new(codex_id()).with_name("Codex (Old)"),
            )
            .with_default_changes(
                DefaultProfileChanges::new(codex_id())
                    .with_config_dir(PathBuf::from("/data/codex")),
            );

        let changes = saved.default_changes_of(&codex_id());

        assert_eq!(
            changes,
            Some(
                &DefaultProfileChanges::new(codex_id())
                    .with_config_dir(PathBuf::from("/data/codex"))
            )
        );
        assert_eq!(saved.default_changes_of(&claude_id()), None);
    }

    fn codex_login(id: &str) -> OwnLogin {
        OwnLogin::new(
            id,
            "openai",
            ProviderId::new("openai"),
            AgentId::new("codex"),
        )
    }

    /// Issue 13: a removed plugin takes its own logins with it, so their
    /// entries leave; the own logins of other plugins stay.
    #[test]
    fn forgetting_the_own_logins_of_a_plugin_keeps_the_others() {
        let claude = OwnLogin::new(
            "b2",
            "anthropic",
            ProviderId::new("anthropic"),
            AgentId::new("claude-code"),
        );
        let saved = SavedProfiles::default()
            .with_own_login(codex_login("6f0c1e2a"))
            .with_own_login(claude.clone())
            .with_own_login(codex_login("7a1d2b3c"));

        let forgotten = saved.without_plugin("openai");

        assert_eq!(forgotten.own_logins(), [claude]);
    }

    #[test]
    fn removing_an_own_login_forgets_its_entry_only() {
        let saved = SavedProfiles::default()
            .with_own_login(codex_login("6f0c1e2a"))
            .with_own_login(codex_login("7a1d2b3c"));

        let removed = saved.without_own_login("6f0c1e2a");

        assert_eq!(removed.own_logins(), [codex_login("7a1d2b3c")]);
    }
}
