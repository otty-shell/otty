//! What Agents mode keeps: the profiles the user added, what they
//! changed in the default profiles, the user's names and hidden accounts,
//! the hidden profiles, where the keys the user gave for the accounts are
//! kept, OTTY's own logins, and two choices of the mode: that the Found by
//! OTTY report was shown, and which plugins may read the system keyring
//! (spec Decisions 1 and 7; spec 2026-11-19-agent-plugins, issue 20).
//!
//! It holds names and paths only, never a secret. `otty-app-agents-io`
//! reads and writes it in OTTY's state database (`otty-app-state`). A default
//! profile is kept under its agent's id with only the parts the user
//! changed; an added profile with its id; an account by the plugin whose
//! provider part found it and the part's id of the account (spec
//! 2026-11-23-accounts-apart-from-profiles, "What OTTY stores"); a hidden
//! profile by its id, which a new name or folder keeps.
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
//! The entries of an agent or an installed plugin no entry of the registry
//! names, such as one that is off or failed to load, are kept as they are,
//! so they come back when the plugin does (spec 2026-11-19-agent-plugins).
//! Removing a plugin forgets what is kept for it: the store removes its
//! accounts with the places of the keys the user gave them, its own logins
//! and its keyring allowance with the plugin, and the mode reads again, so
//! a plugin installed later under the same id starts with nothing (issue
//! 07 of spec 2026-11-25-agents-review).

mod saved_accounts;

use std::path::{Path, PathBuf};

use otty_agents::{
    Account, AgentId, DefaultProfileChanges, GivenKey, KeyRef, OwnLogin,
    Profile, ProfileId,
};

pub use self::saved_accounts::SavedAccount;

/// The agents setup: what the user set up in Agents mode and OTTY keeps in
/// its state database. The profiles the user added, what they changed in
/// the default profiles, the user's names and hidden accounts, the hidden
/// profiles, where the keys the user gave for the accounts are kept, OTTY's
/// own logins, the plugins allowed to read the system keyring, and that
/// the Found by OTTY report was shown.
///
/// ```
/// use std::path::PathBuf;
///
/// use otty_agents::{AgentId, Profile, ProfileId};
/// use otty_app_agents::AgentsSetup;
///
/// let work = Profile::added(
///     ProfileId::new("6f0c1e2a"),
///     AgentId::new("coder"),
///     "Coder (Work)",
///     PathBuf::from("/home/user/.coder-work"),
/// );
///
/// let saved = AgentsSetup::default().with_added(work.clone());
///
/// assert_eq!(saved.added(), [work]);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentsSetup {
    default_changes: Vec<DefaultProfileChanges>,
    added: Vec<Profile>,
    accounts: Vec<SavedAccount>,
    hidden_profiles: Vec<ProfileId>,
    own_logins: Vec<OwnLogin>,
    is_found_report_shown: bool,
    keyring_plugins: Vec<String>,
}

impl AgentsSetup {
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

    /// The plugins whose parts the user allowed to read the system
    /// keyring, each once.
    pub fn keyring_allowed_plugins(&self) -> &[String] {
        &self.keyring_plugins
    }

    /// The keys the user gave for `account` after needs of plugin parts
    /// asked for them, each with its slot; empty when none.
    pub fn given_keys_of(&self, account: &Account) -> &[GivenKey] {
        self.saved_account(account)
            .map_or(&[], SavedAccount::given_keys)
    }

    /// The name the user gave `account`, if any (spec 2026-11-19,
    /// Decision 7).
    pub fn account_name(&self, account: &Account) -> Option<&str> {
        self.saved_account(account)?.name()
    }

    /// Whether the user hid `account`: OTTY does not read it (spec
    /// 2026-11-19, Decision 7).
    pub fn is_account_hidden(&self, account: &Account) -> bool {
        self.saved_account(account)
            .is_some_and(SavedAccount::is_hidden)
    }

    /// Whether the user hid the profile `id`: OTTY does not read it (spec
    /// 2026-11-19, Decision 7).
    pub fn is_profile_hidden(&self, id: &ProfileId) -> bool {
        self.hidden_profiles.contains(id)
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
    /// use otty_app_agents::AgentsSetup;
    ///
    /// let saved = AgentsSetup::default().with_keyring_allowed_for("example");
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

    /// The same content with `editing`, a profile of the agent whose own
    /// name is `agent_name`, as the user left it: named `name`, in
    /// `config_dir`.
    ///
    /// An added profile is found by its id and replaced whole, in its
    /// place, keeping its id; one that is not saved is added at the end. A
    /// default profile keeps only what differs from the agent's own: a
    /// name other than the agent's name, and the folder only when the user
    /// changed it, so a profile that follows the agent's variable keeps
    /// following it; a folder the user moved it to before stays.
    ///
    /// The id stays, so a hidden profile stays hidden under its new name
    /// and in its new folder.
    pub(crate) fn with_profile_edited(
        self,
        agent_name: &str,
        editing: &Profile,
        name: String,
        config_dir: PathBuf,
    ) -> Self {
        if editing.is_default() {
            return self
                .with_default_edited(agent_name, editing, &name, config_dir);
        }

        let profile = Profile::added(
            editing.id().clone(),
            editing.agent().clone(),
            name,
            config_dir,
        );
        self.with_added_replaced(profile)
    }

    /// The same content without the added `profile`, found by its id, and
    /// without its hidden mark. Only the entry goes: its config folder
    /// stays where it is. A default profile can not be removed, so nothing
    /// changes for it.
    pub(crate) fn without_profile(mut self, profile: &Profile) -> Self {
        if profile.is_default() {
            return self;
        }

        self.added.retain(|saved| !saved.is_same_profile(profile));
        self.hidden_profiles.retain(|hidden| hidden != profile.id());
        self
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

    /// The same content with one more profile the user added.
    pub fn with_added(mut self, profile: Profile) -> Self {
        self.added.push(profile);
        self
    }

    /// The same content with `key` as the place of the key the user gave
    /// for `account` under `slot`, in place of the one given before, or
    /// with no key under `slot`.
    ///
    /// ```
    /// use otty_agents::{Account, AccountKind, GivenKey, KeyRef, ProviderId};
    /// use otty_app_agents::AgentsSetup;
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
    /// let saved = AgentsSetup::default().with_given_key_of(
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
        self.with_account_changed(account, |saved| saved.give_key(slot, key))
    }

    /// The same content with `name` as the user's name of `account`, or
    /// with none, so it is shown by the name its part gives again. The
    /// name is kept by the account's plugin and id, so it stays when the
    /// part reads the account again.
    ///
    /// ```
    /// use otty_agents::{Account, AccountKind, ProviderId};
    /// use otty_app_agents::AgentsSetup;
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
    /// let saved = AgentsSetup::default()
    ///     .with_account_name(&login, Some("Login (Home)".into()));
    ///
    /// assert_eq!(saved.account_name(&login), Some("Login (Home)"));
    /// ```
    pub fn with_account_name(
        self,
        account: &Account,
        name: Option<String>,
    ) -> Self {
        self.with_account_changed(account, |saved| saved.rename(name))
    }

    /// The same content with `account` hidden or shown again, kept by its
    /// plugin and id.
    pub fn with_account_hidden(
        self,
        account: &Account,
        is_hidden: bool,
    ) -> Self {
        self.with_account_changed(account, |saved| saved.hide(is_hidden))
    }

    /// The same content with the choices `saved` for one account at the
    /// end, as the store keeps them; an entry that keeps nothing is not
    /// kept.
    pub fn with_saved_account(mut self, saved: SavedAccount) -> Self {
        if !saved.is_empty() {
            self.accounts.push(saved);
        }
        self
    }

    /// The same content with the profile `id` hidden, as the store keeps
    /// the mark: on the row of the added profile, or on the changes of the
    /// default profile, which the store reads first.
    pub fn with_hidden_profile(mut self, id: ProfileId) -> Self {
        if !self.hidden_profiles.contains(&id) {
            self.hidden_profiles.push(id);
        }
        self
    }

    /// The same content with `profile` hidden or shown again, kept by its
    /// id. A hidden default profile gets changes of its own, even with
    /// nothing else changed, so the store has a row for the mark.
    pub fn with_profile_hidden(
        mut self,
        profile: &Profile,
        is_hidden: bool,
    ) -> Self {
        self.hidden_profiles.retain(|hidden| hidden != profile.id());
        if !is_hidden {
            return self;
        }

        let agent = profile.agent();
        if profile.is_default() && self.default_changes_of(agent).is_none() {
            self.default_changes
                .push(DefaultProfileChanges::new(agent.clone()));
        }
        self.with_hidden_profile(profile.id().clone())
    }

    /// The same content with the default profile `editing`, of the agent
    /// whose own name is `agent_name`, renamed to `name` and in
    /// `config_dir`; only what differs from the agent's own is kept.
    fn with_default_edited(
        self,
        agent_name: &str,
        editing: &Profile,
        name: &str,
        config_dir: PathBuf,
    ) -> Self {
        let agent = editing.agent();
        let moved_before = self
            .default_changes_of(agent)
            .and_then(DefaultProfileChanges::config_dir)
            .map(Path::to_path_buf);

        let mut changes = DefaultProfileChanges::new(agent.clone());
        if name != agent_name {
            changes = changes.with_name(name);
        }
        if config_dir != editing.config_dir() {
            changes = changes.with_config_dir(config_dir);
        } else if let Some(moved) = moved_before {
            changes = changes.with_config_dir(moved);
        }

        self.with_default_changes(changes)
    }

    /// The same content with the added profile of the id of `profile`
    /// replaced by `profile`, in its place. A profile that is not saved is
    /// added at the end.
    fn with_added_replaced(mut self, profile: Profile) -> Self {
        let position = self
            .added
            .iter()
            .position(|saved| saved.is_same_profile(&profile));

        match position {
            Some(position) => self.added[position] = profile,
            None => self.added.push(profile),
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

    use super::*;
    use crate::testing::{
        claude_id, codex_id, codex_own_login,
        made_up_organization as organization, second_codex_own_login,
    };

    fn content() -> AgentsSetup {
        AgentsSetup::default()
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
                ProfileId::new("claude-code-work"),
                claude_id(),
                "Claude Code (Work)",
                PathBuf::from("/home/user/.claude-work"),
            ))
            .with_added(Profile::added(
                ProfileId::new("codex-work"),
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

    /// The default Claude Code profile in `/home/user/.claude`.
    fn default_claude() -> Profile {
        Profile::default_for(
            claude_id(),
            "Claude Code",
            PathBuf::from("/home/user/.claude"),
        )
    }

    /// The added Claude Code (Work) profile of [`content`].
    fn claude_work() -> Profile {
        Profile::added(
            ProfileId::new("claude-code-work"),
            claude_id(),
            "Claude Code (Work)",
            PathBuf::from("/home/user/.claude-work"),
        )
    }

    #[test]
    fn an_edited_default_profile_keeps_only_what_differs_from_the_agent() {
        let kept = AgentsSetup::default().with_profile_edited(
            "Claude Code",
            &default_claude(),
            String::from("Claude Code"),
            PathBuf::from("/home/user/.claude"),
        );
        let changed = AgentsSetup::default().with_profile_edited(
            "Claude Code",
            &default_claude(),
            String::from("Claude Code (Home)"),
            PathBuf::from("/data/claude"),
        );

        assert_eq!(
            kept,
            AgentsSetup::default()
                .with_default_changes(DefaultProfileChanges::new(claude_id()))
        );
        assert_eq!(
            changed,
            AgentsSetup::default().with_default_changes(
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
        let saved = AgentsSetup::default().with_default_changes(
            DefaultProfileChanges::new(claude_id())
                .with_config_dir(PathBuf::from("/data/claude")),
        );

        let edited = saved.with_profile_edited(
            "Claude Code",
            &moved,
            String::from("Claude Code (Home)"),
            PathBuf::from("/data/claude"),
        );

        assert_eq!(
            edited,
            AgentsSetup::default().with_default_changes(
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

        let saved = AgentsSetup::default()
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

    #[test]
    fn an_added_profile_is_replaced_in_its_place() {
        let edited = Profile::added(
            ProfileId::new("claude-code-work"),
            claude_id(),
            "Claude Code (Office)",
            PathBuf::from("/data/claude-office"),
        );

        let saved = content().with_profile_edited(
            "Claude Code",
            &claude_work(),
            String::from("Claude Code (Office)"),
            PathBuf::from("/data/claude-office"),
        );

        let names: Vec<_> = saved.added().iter().map(Profile::name).collect();
        assert_eq!(names, ["Claude Code (Office)", "Codex (Work)"]);
        assert_eq!(saved.added()[0], edited);
    }

    #[test]
    fn renaming_a_profile_keeps_its_id() {
        let saved = content().with_profile_edited(
            "Claude Code",
            &claude_work(),
            String::from("Claude Code (Job)"),
            PathBuf::from("/home/user/.claude-work"),
        );

        assert_eq!(saved.added()[0].name(), "Claude Code (Job)");
        assert_eq!(saved.added()[0].id(), claude_work().id());
    }

    /// The owner, 2026-12-01: the folder is a changeable attribute of a
    /// profile, not its identity; a hidden profile stays hidden in its new
    /// folder, an added one and a default one.
    #[test]
    fn moving_a_profile_to_another_folder_keeps_its_id_and_hidden() {
        let office = PathBuf::from("/data/claude-office");

        let saved = content()
            .with_profile_hidden(&claude_work(), true)
            .with_profile_hidden(&default_claude(), true)
            .with_profile_edited(
                "Claude Code",
                &claude_work(),
                String::from("Claude Code (Work)"),
                office.clone(),
            )
            .with_profile_edited(
                "Claude Code",
                &default_claude(),
                String::from("Claude Code"),
                PathBuf::from("/data/claude"),
            );

        assert_eq!(saved.added()[0].config_dir(), office);
        assert_eq!(saved.added()[0].id(), claude_work().id());
        assert!(saved.is_profile_hidden(claude_work().id()));
        assert!(saved.is_profile_hidden(default_claude().id()));
    }

    /// A default profile hidden with nothing else changed gets changes of
    /// its own, where the store keeps the mark.
    #[test]
    fn hiding_an_unchanged_default_profile_gives_it_changes() {
        let saved =
            AgentsSetup::default().with_profile_hidden(&default_claude(), true);

        assert_eq!(
            saved.default_changes(),
            [DefaultProfileChanges::new(claude_id())]
        );
        assert!(saved.is_profile_hidden(default_claude().id()));
    }

    #[test]
    fn replacing_a_profile_that_is_not_saved_adds_it() {
        let profile = Profile::added(
            ProfileId::new("codex-gone"),
            codex_id(),
            "Codex (New)",
            PathBuf::from("/data/codex"),
        );

        let gone = Profile::added(
            ProfileId::new("codex-gone"),
            codex_id(),
            "Codex (Gone)",
            PathBuf::from("/data/codex"),
        );

        let saved = AgentsSetup::default().with_profile_edited(
            "Codex",
            &gone,
            String::from("Codex (New)"),
            PathBuf::from("/data/codex"),
        );

        assert_eq!(saved.added(), [profile]);
    }

    /// A profile is removed by its id: a copy from before a rename removes
    /// it, and another profile of the same name does not.
    #[test]
    fn an_added_profile_is_removed_by_its_id() {
        let other = Profile::added(
            ProfileId::new("other"),
            claude_id(),
            "Claude Code (Work)",
            PathBuf::from("/home/user/.claude-work"),
        );
        let before_rename = Profile::added(
            ProfileId::new("claude-code-work"),
            claude_id(),
            "Claude Code (Old)",
            PathBuf::from("/home/user/.claude-work"),
        );

        let saved = content()
            .without_profile(&other)
            .without_profile(&before_rename);

        let names: Vec<_> = saved.added().iter().map(Profile::name).collect();
        assert_eq!(names, ["Codex (Work)"]);
        assert_eq!(
            saved.default_changes_of(&codex_id()),
            content().default_changes_of(&codex_id())
        );
    }

    /// A default profile is the agent's own: it can not be removed, and
    /// what the user changed in it stays.
    #[test]
    fn a_default_profile_is_not_removed() {
        let saved = content().without_profile(&default_claude());

        assert_eq!(saved, content());
    }

    #[test]
    fn new_changes_of_an_agent_replace_its_earlier_ones() {
        let saved = AgentsSetup::default()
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

    #[test]
    fn removing_a_hidden_profile_forgets_it_was_hidden() {
        let saved = content().with_profile_hidden(&claude_work(), true);

        let removed = saved.without_profile(&claude_work());

        assert!(!removed.is_profile_hidden(claude_work().id()));
        assert_eq!(removed, content().without_profile(&claude_work()));
    }

    #[test]
    fn removing_an_own_login_forgets_its_entry_only() {
        let saved = AgentsSetup::default()
            .with_own_login(codex_own_login())
            .with_own_login(second_codex_own_login());

        let removed = saved.without_own_login(codex_own_login().id());

        assert_eq!(removed.own_logins(), [second_codex_own_login()]);
    }
}
