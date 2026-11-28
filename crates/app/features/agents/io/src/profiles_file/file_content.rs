//! The text of `agents.json`, as it is read and written, and how it turns
//! into [`SavedProfiles`] and back. A default profile is listed under its
//! agent's id with only the parts the user changed; an added profile is a
//! whole entry; an account is listed by the plugin whose provider part
//! found it and the part's id of the account; a hidden profile by its
//! agent and its config folder; an own login by its id, its plugin and its
//! parts, its folder not written:
//!
//! ```json
//! {
//!   "default_profiles": {
//!     "writer": {
//!       "name": "Writer (Home)",
//!       "config_dir": "/data/writer"
//!     },
//!     "coder": { "name": "Coder (Home)" }
//!   },
//!   "added_profiles": [
//!     {
//!       "agent": "writer",
//!       "name": "Writer (Semrush)",
//!       "config_dir": "/home/user/.writer-semrush"
//!     }
//!   ],
//!   "accounts": [
//!     {
//!       "plugin": "example",
//!       "id": "org:00000000-0000-4000-8000-00000000000b",
//!       "name": "Acme",
//!       "given_keys": [
//!         { "slot": "admin", "file": "/home/user/.config/acme-key" }
//!       ]
//!     },
//!     { "plugin": "other", "id": "chatgpt:made-up-account", "hidden": true }
//!   ],
//!   "hidden_profiles": [
//!     { "agent": "coder", "config_dir": "/home/user/.coder-old" }
//!   ],
//!   "own_logins": [
//!     { "id": "6f0c1e2a", "plugin": "example", "provider": "example-cloud", "agent": "coder" }
//!   ],
//!   "found_report_shown": true,
//!   "keyring_allowed_plugins": ["example"]
//! }
//! ```
//!
//! `found_report_shown` tells that the Found by OTTY report was shown once,
//! so it does not open by itself again. `keyring_allowed_plugins` lists
//! the plugins whose parts the user allowed to read the entries of the
//! system keyring they declare (issue 07 of spec
//! 2026-11-25-agents-review). Only the place of a key the user gave is
//! written, never the key.
//!
//! Every part may be missing. The entries of an agent or a plugin no
//! entry of the registry names are read and written back as they are. An
//! unknown field is skipped. Agents mode was never released, so no earlier
//! layout of the file is read (spec 2026-11-23, Decision 12).

use std::collections::BTreeMap;
use std::path::PathBuf;

use otty_agents::{
    AccountKey, AgentId, DefaultProfileChanges, GivenKey, KeyRef, OwnLogin,
    Profile, ProviderId,
};
use otty_app_agents::{HiddenProfile, SavedAccount, SavedProfiles};
use serde::{Deserialize, Serialize};

use super::own_logins::is_plain_id;

/// The whole text of `agents.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
struct FileContent {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    default_profiles: BTreeMap<String, DefaultEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    added_profiles: Vec<AddedEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    accounts: Vec<AccountEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden_profiles: Vec<HiddenProfileEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    own_logins: Vec<OwnLoginEntry>,
    #[serde(default, skip_serializing_if = "is_false")]
    found_report_shown: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keyring_allowed_plugins: Vec<String>,
}

impl FileContent {
    /// The text of `saved`.
    fn of_saved(saved: &SavedProfiles) -> Self {
        let default_profiles: BTreeMap<String, DefaultEntry> = saved
            .default_changes()
            .iter()
            .map(|changes| {
                let agent = String::from(changes.agent().as_str());
                (agent, DefaultEntry::from_changes(changes))
            })
            .collect();

        let added_profiles =
            saved.added().iter().map(AddedEntry::from_profile).collect();

        Self {
            default_profiles,
            added_profiles,
            accounts: saved
                .accounts()
                .iter()
                .map(AccountEntry::from_saved)
                .collect(),
            hidden_profiles: saved
                .hidden_profiles()
                .iter()
                .map(HiddenProfileEntry::from_hidden)
                .collect(),
            own_logins: saved
                .own_logins()
                .iter()
                .map(OwnLoginEntry::from_login)
                .collect(),
            found_report_shown: saved.is_found_report_shown(),
            keyring_allowed_plugins: saved.keyring_allowed_plugins().to_vec(),
        }
    }

    /// The content this text holds. The entries of every agent and
    /// plugin are kept, whether or not an entry of the registry names
    /// them; an account entry that names no plugin or no id, or keeps
    /// nothing, a given key of no place, an own login whose id is no
    /// plain name and an empty plugin id of the keyring allowance are left
    /// out.
    fn into_saved(self) -> SavedProfiles {
        let mut saved = SavedProfiles::default();

        for (agent, entry) in self.default_profiles {
            saved = saved.with_default_changes(entry.into_changes(agent));
        }

        for entry in self.added_profiles {
            saved = saved.with_added(Profile::added(
                AgentId::new(entry.agent),
                entry.name,
                entry.config_dir,
            ));
        }

        for entry in self.accounts {
            if let Some(account) = entry.into_saved() {
                saved = saved.with_saved_account(account);
            }
        }
        for entry in self.hidden_profiles {
            saved = saved.with_hidden_profile(entry.into_hidden());
        }
        for entry in self.own_logins {
            if let Some(login) = entry.into_login() {
                saved = saved.with_own_login(login);
            }
        }
        if self.found_report_shown {
            saved = saved.with_found_report_shown();
        }
        for plugin in self.keyring_allowed_plugins {
            if !plugin.is_empty() {
                saved = saved.with_keyring_allowed_for(&plugin);
            }
        }

        saved
    }
}

/// The changes to one default profile in the text.
#[derive(Debug, Default, Serialize, Deserialize)]
struct DefaultEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    config_dir: Option<PathBuf>,
}

impl DefaultEntry {
    fn from_changes(changes: &DefaultProfileChanges) -> Self {
        Self {
            name: changes.name().map(String::from),
            config_dir: changes.config_dir().map(PathBuf::from),
        }
    }

    /// The changes of the default profile of `agent` this entry holds.
    fn into_changes(self, agent: String) -> DefaultProfileChanges {
        let changes = DefaultProfileChanges::new(AgentId::new(agent));
        let changes = match self.name {
            Some(name) => changes.with_name(name),
            None => changes,
        };

        match self.config_dir {
            Some(config_dir) => changes.with_config_dir(config_dir),
            None => changes,
        }
    }
}

/// One added profile in the text.
#[derive(Debug, Serialize, Deserialize)]
struct AddedEntry {
    agent: String,
    name: String,
    config_dir: PathBuf,
}

impl AddedEntry {
    fn from_profile(profile: &Profile) -> Self {
        Self {
            agent: String::from(profile.agent().as_str()),
            name: String::from(profile.name()),
            config_dir: profile.config_dir().to_path_buf(),
        }
    }
}

/// One account in the text, by the plugin whose provider part found it
/// and the part's id of it, with the user's name for it, whether it is
/// hidden and where the keys the user gave for it are kept, each under
/// its slot.
#[derive(Debug, Serialize, Deserialize)]
struct AccountEntry {
    #[serde(default)]
    plugin: String,
    #[serde(default)]
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    hidden: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    given_keys: Vec<GivenKeyEntry>,
}

impl AccountEntry {
    fn from_saved(saved: &SavedAccount) -> Self {
        Self {
            plugin: saved.key().plugin().to_string(),
            id: saved.key().id().to_string(),
            name: saved.name().map(String::from),
            hidden: saved.is_hidden(),
            given_keys: saved
                .given_keys()
                .iter()
                .map(GivenKeyEntry::from_given)
                .collect(),
        }
    }

    /// The choices for the account; `None` for an entry that names no
    /// plugin or no id, or one that keeps nothing. A plugin no entry of
    /// the registry names is kept as it is.
    fn into_saved(self) -> Option<SavedAccount> {
        if self.plugin.is_empty() || self.id.is_empty() {
            return None;
        }

        let given_keys = self
            .given_keys
            .into_iter()
            .filter_map(GivenKeyEntry::into_given)
            .collect();
        let saved = SavedAccount::new(
            AccountKey::new(self.plugin, self.id),
            self.name,
            self.hidden,
            given_keys,
        );
        (!saved.is_empty()).then_some(saved)
    }
}

/// One hidden profile in the text: its agent and its config folder.
#[derive(Debug, Serialize, Deserialize)]
struct HiddenProfileEntry {
    agent: String,
    config_dir: PathBuf,
}

impl HiddenProfileEntry {
    fn from_hidden(hidden: &HiddenProfile) -> Self {
        Self {
            agent: String::from(hidden.agent().as_str()),
            config_dir: hidden.config_dir().to_path_buf(),
        }
    }

    /// The hidden profile, of any agent.
    fn into_hidden(self) -> HiddenProfile {
        HiddenProfile::new(AgentId::new(self.agent), self.config_dir)
    }
}

/// One own login in the text: its id, the plugin, the provider part and
/// the agent part. Its folder is not written.
#[derive(Debug, Serialize, Deserialize)]
struct OwnLoginEntry {
    #[serde(default)]
    id: String,
    #[serde(default)]
    plugin: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    agent: String,
}

impl OwnLoginEntry {
    fn from_login(login: &OwnLogin) -> Self {
        Self {
            id: login.id().to_string(),
            plugin: login.plugin().to_string(),
            provider: login.provider().as_str().to_string(),
            agent: login.agent().as_str().to_string(),
        }
    }

    /// The own login, of any plugin; `None` when its id or its plugin is
    /// no plain name, so its folder would be another place than
    /// `<plugin>/accounts/<id>`, or when it names no provider part or agent
    /// part.
    fn into_login(self) -> Option<OwnLogin> {
        let names_its_parts =
            !self.provider.is_empty() && !self.agent.is_empty();
        if !is_plain_id(&self.id)
            || !is_plain_id(&self.plugin)
            || !names_its_parts
        {
            return None;
        }

        Some(OwnLogin::new(
            self.id,
            self.plugin,
            ProviderId::new(self.provider),
            AgentId::new(self.agent),
        ))
    }
}

/// A key the user gave, in the text: the slot of the part that asked for
/// it and where it is kept. Only the path or the name is written, never
/// the key.
#[derive(Debug, Serialize, Deserialize)]
struct GivenKeyEntry {
    slot: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    env_var: Option<String>,
}

impl GivenKeyEntry {
    fn from_given(given: &GivenKey) -> Self {
        let (file, env_var) = match given.key() {
            KeyRef::File(path) => (Some(path.clone()), None),
            KeyRef::EnvVar(name) => (None, Some(name.clone())),
        };

        Self {
            slot: given.slot().to_string(),
            file,
            env_var,
        }
    }

    /// The given key; `None` with no slot or no place. The file wins when
    /// both are written.
    fn into_given(self) -> Option<GivenKey> {
        let slot = self.slot.trim();
        if slot.is_empty() {
            return None;
        }

        let key = match (self.file, self.env_var) {
            (Some(path), _) => KeyRef::File(path),
            (None, Some(name)) => KeyRef::EnvVar(name),
            (None, None) => return None,
        };
        Some(GivenKey::new(slot, key))
    }
}

/// The content read from the text of `agents.json`.
///
/// An empty text is no changes. The entries of every agent and provider
/// are kept, whether or not an entry of the registry names them, and
/// unknown fields are skipped. Only text that is not this layout at all is
/// an error.
pub(super) fn from_json(
    text: &str,
) -> Result<SavedProfiles, serde_json::Error> {
    if text.trim().is_empty() {
        return Ok(SavedProfiles::default());
    }

    let file: FileContent = serde_json::from_str(text)?;

    Ok(file.into_saved())
}

/// The text of `agents.json` for `saved`. It fails only when a path is not
/// valid UTF-8 text.
pub(super) fn to_json(
    saved: &SavedProfiles,
) -> Result<String, serde_json::Error> {
    let file = FileContent::of_saved(saved);

    let mut text = serde_json::to_string_pretty(&file)?;
    text.push('\n');

    Ok(text)
}

/// Whether `value` is false: a flag that is off is not written.
fn is_false(value: &bool) -> bool {
    !value
}

#[cfg(test)]
mod tests {
    use otty_agents::{Account, AccountKind, FoundIn};
    use otty_app_testing::temp_dir::TempDir;

    use super::*;

    /// A made-up key, never a real one.
    const MADE_UP_KEY: &str = "sk-made-up-for-tests-0001";

    fn claude_id() -> AgentId {
        AgentId::new("claude-code")
    }

    fn codex_id() -> AgentId {
        AgentId::new("codex")
    }

    fn load(text: &str) -> SavedProfiles {
        from_json(text).expect("the text is the layout of agents.json")
    }

    /// A made-up Anthropic Console organization with the id `id`, read by
    /// the made-up plugin `example`, found in the Claude Code profile
    /// `/home/user/.claude`.
    fn organization(id: &str) -> Account {
        Account::new(
            "example",
            ProviderId::new("anthropic"),
            format!("org:{id}"),
            "dev@example.com",
            AccountKind::Organization,
            vec![FoundIn::profile(
                claude_id(),
                PathBuf::from("/home/user/.claude"),
            )],
        )
    }

    /// A made-up ChatGPT login with the account id `id`, read by the
    /// made-up plugin `example`, found in the Codex profile
    /// `/home/user/.codex`.
    fn chatgpt_login(id: &str) -> Account {
        Account::new(
            "example",
            ProviderId::new("openai"),
            format!("chatgpt:{id}"),
            "you@example.com",
            AccountKind::Subscription,
            vec![FoundIn::profile(
                codex_id(),
                PathBuf::from("/home/user/.codex"),
            )],
        )
    }

    /// A made-up key of Tealcloud, known by its fingerprint.
    fn key() -> Account {
        Account::new(
            "tealcloud",
            ProviderId::new("tealcloud"),
            "key:27c8d30e",
            "key ••••d30e",
            AccountKind::Key,
            Vec::new(),
        )
    }

    fn by_file() -> KeyRef {
        KeyRef::File(PathBuf::from("/home/user/.config/org-key"))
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

    fn named_and_hidden() -> SavedProfiles {
        SavedProfiles::default()
            .with_account_name(
                &chatgpt_login("made-up-one"),
                Some(String::from("ChatGPT (Home)")),
            )
            .with_account_hidden(&chatgpt_login("made-up-two"), true)
            .with_account_name(
                &organization("made-up-org"),
                Some(String::from("Acme")),
            )
            .with_account_hidden(&key(), true)
    }

    fn default_claude() -> Profile {
        Profile::default_for(
            claude_id(),
            "Claude Code",
            PathBuf::from("/home/user/.claude"),
        )
    }

    fn work_codex() -> Profile {
        Profile::added(
            codex_id(),
            "Work",
            PathBuf::from("/home/user/.codex-work"),
        )
    }

    #[test]
    fn saved_profiles_load_back_the_same() {
        let saved = content();

        let text = to_json(&saved).expect("the paths are text");

        assert_eq!(load(&text), saved);
    }

    #[test]
    fn the_text_has_the_layout_of_the_module_doc() {
        let text = r#"{
            "default_profiles": {
                "claude-code": {
                    "name": "Claude Code (Home)",
                    "config_dir": "/data/claude"
                },
                "codex": { "name": "Codex (Home)" }
            },
            "added_profiles": [
                {
                    "agent": "claude-code",
                    "name": "Claude Code (Work)",
                    "config_dir": "/home/user/.claude-work"
                },
                {
                    "agent": "codex",
                    "name": "Codex (Work)",
                    "config_dir": "/home/user/.codex-work"
                }
            ],
            "accounts": [
                {
                    "plugin": "example",
                    "id": "org:00000000-0000-4000-8000-00000000000b",
                    "given_keys": [
                        { "slot": "admin", "file": "/home/user/.config/anthropic-org-key" }
                    ]
                }
            ]
        }"#;

        assert_eq!(load(text), content());
    }

    #[test]
    fn only_the_place_of_a_given_key_is_written_never_the_key() {
        let dir = TempDir::new("agents-json-key");
        let key_file = dir.path().join("org-key");
        std::fs::write(&key_file, MADE_UP_KEY).expect("the key file");
        let saved = SavedProfiles::default().with_given_key_of(
            &organization("made-up-org"),
            "admin",
            Some(KeyRef::File(key_file.clone())),
        );

        let text = to_json(&saved).expect("the paths are text");

        assert!(text.contains(&format!("{}", key_file.display())));
        assert!(!text.contains(MADE_UP_KEY));
        assert!(!text.contains("sk-made-up"));
    }

    /// Spec Decision 2: the Found by OTTY report opens on the first start
    /// only, so the file remembers it was shown.
    #[test]
    fn the_file_remembers_that_the_found_report_was_shown() {
        let shown = SavedProfiles::default().with_found_report_shown();

        let text = to_json(&shown).expect("the paths are text");
        let not_shown =
            to_json(&SavedProfiles::default()).expect("the paths are text");

        assert!(text.contains(r#""found_report_shown": true"#), "{text}");
        assert!(load(&text).is_found_report_shown());
        assert!(!not_shown.contains("found_report"), "{not_shown}");
        assert!(!load(&not_shown).is_found_report_shown());
    }

    /// Issue 07 of spec 2026-11-25-agents-review: the user allows the read
    /// of the system keyring per plugin, and the file keeps the ids of
    /// the plugins allowed, each once.
    #[test]
    fn the_file_remembers_which_plugins_may_read_the_keyring() {
        let allowed = SavedProfiles::default()
            .with_keyring_allowed_for("example")
            .with_keyring_allowed_for("keeper")
            .with_keyring_allowed_for("example");

        let text = to_json(&allowed).expect("the paths are text");
        let loaded = load(&text);
        let not_allowed =
            to_json(&SavedProfiles::default()).expect("the paths are text");

        assert_eq!(loaded, allowed);
        assert_eq!(text.matches(r#""example""#).count(), 1, "{text}");
        assert!(loaded.is_keyring_allowed_for("example"));
        assert!(loaded.is_keyring_allowed_for("keeper"));
        assert!(!loaded.is_keyring_allowed_for("other"));
        assert!(!not_allowed.contains("keyring"), "{not_allowed}");
    }

    #[test]
    fn the_text_lists_the_plugins_that_may_read_the_keyring() {
        let text = r#"{ "keyring_allowed_plugins": ["example", ""] }"#;

        let loaded = load(text);

        assert_eq!(
            loaded,
            SavedProfiles::default().with_keyring_allowed_for("example")
        );
    }

    #[test]
    fn an_empty_text_is_no_changes() {
        assert_eq!(load(""), SavedProfiles::default());
        assert_eq!(load("  \n"), SavedProfiles::default());
        assert_eq!(load("{}"), SavedProfiles::default());
    }

    /// Spec 2026-11-19-agent-plugins, "`agents.json`": the entries of an
    /// agent or a plugin no entry of the registry names, such as one that
    /// is off, are kept and written back, so they come back with
    /// the plugin; an unknown field is skipped.
    #[test]
    fn the_entries_of_an_unknown_agent_or_provider_are_kept() {
        let text = r#"{
            "default_profiles": {
                "future-agent": { "name": "Future" },
                "codex": { "name": "Codex (Home)", "colour": "blue" }
            },
            "added_profiles": [
                {
                    "agent": "future-agent",
                    "name": "Future (Work)",
                    "config_dir": "/home/user/.future-work"
                },
                {
                    "agent": "claude-code",
                    "name": "Claude Code (Work)",
                    "config_dir": "/home/user/.claude-work",
                    "colour": "blue"
                }
            ],
            "accounts": [
                { "plugin": "future", "id": "chatgpt:made-up", "hidden": true }
            ],
            "hidden_profiles": [
                { "agent": "gone-agent", "config_dir": "/home/user/.config/gone-agent" }
            ],
            "theme": "dark"
        }"#;
        let future = AgentId::new("future-agent");
        let gone = Profile::added(
            AgentId::new("gone-agent"),
            "Gone Agent",
            PathBuf::from("/home/user/.config/gone-agent"),
        );
        let future_login = Account::new(
            "future",
            ProviderId::new("openai"),
            "chatgpt:made-up",
            "you@example.com",
            AccountKind::Subscription,
            Vec::new(),
        );

        let loaded = load(text);

        let changes = loaded.default_changes_of(&future);
        assert_eq!(
            changes.and_then(DefaultProfileChanges::name),
            Some("Future")
        );
        let added: Vec<_> = loaded
            .added()
            .iter()
            .map(|profile| profile.name())
            .collect();
        assert_eq!(added, ["Future (Work)", "Claude Code (Work)"]);
        assert!(loaded.is_account_hidden(&future_login));
        assert!(loaded.is_profile_hidden(&gone));
        let written = to_json(&loaded).expect("the paths are text");
        assert_eq!(load(&written), loaded);
        assert!(!written.contains("colour"), "{written}");
    }

    #[test]
    fn a_text_that_is_not_this_layout_is_an_error() {
        let broken = from_json("{ not json");
        let wrong_type = from_json(r#"{"added_profiles":7}"#);

        assert!(broken.is_err());
        assert!(wrong_type.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_text_can_not_be_saved() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let path = PathBuf::from(OsStr::from_bytes(b"/home/user/.claude-\xff"));
        let saved = SavedProfiles::default().with_added(Profile::added(
            claude_id(),
            "Claude Code (Work)",
            path,
        ));

        assert!(to_json(&saved).is_err());
    }

    /// Spec 2026-11-19, Decision 7: the names and the hidden accounts are
    /// kept in `agents.json`.
    #[test]
    fn names_and_hidden_accounts_are_saved_and_read_back() {
        let saved = named_and_hidden();

        let text = to_json(&saved).expect("the paths are text");
        let loaded = load(&text);

        assert_eq!(loaded, saved);
        assert_eq!(
            loaded.account_name(&chatgpt_login("made-up-one")),
            Some("ChatGPT (Home)")
        );
        assert_eq!(
            loaded.account_name(&organization("made-up-org")),
            Some("Acme")
        );
        assert_eq!(loaded.account_name(&chatgpt_login("made-up-two")), None);
        assert!(loaded.is_account_hidden(&chatgpt_login("made-up-two")));
        assert!(loaded.is_account_hidden(&key()));
        assert!(!loaded.is_account_hidden(&chatgpt_login("made-up-one")));
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, "What OTTY stores":
    /// an entry is the plugin and the part's id of the account.
    #[test]
    fn the_text_keeps_each_account_by_its_plugin_and_id() {
        let text = r#"{
            "accounts": [
                { "plugin": "example", "id": "chatgpt:made-up-one", "name": "ChatGPT (Home)" },
                { "plugin": "example", "id": "chatgpt:made-up-two", "hidden": true },
                { "plugin": "example", "id": "org:made-up-org", "name": "Acme" },
                { "plugin": "tealcloud", "id": "key:27c8d30e", "hidden": true }
            ]
        }"#;

        assert_eq!(load(text), named_and_hidden());
    }

    #[test]
    fn a_name_and_a_given_key_of_one_organization_share_its_entry() {
        let organization = organization("made-up-org");
        let saved = SavedProfiles::default()
            .with_given_key_of(&organization, "admin", Some(by_file()))
            .with_account_name(&organization, Some(String::from("Acme")));

        let text = to_json(&saved).expect("the paths are text");
        let loaded = load(&text);

        assert_eq!(text.matches("made-up-org").count(), 1, "{text}");
        assert_eq!(
            loaded.given_keys_of(&organization),
            [GivenKey::new("admin", by_file())]
        );
        assert_eq!(loaded.account_name(&organization), Some("Acme"));
    }

    #[test]
    fn no_name_and_show_again_leave_no_entry() {
        let login = chatgpt_login("made-up-one");
        let saved = SavedProfiles::default()
            .with_account_name(&login, Some(String::from("Home")))
            .with_account_hidden(&login, true);

        let cleared = saved
            .with_account_name(&login, None)
            .with_account_hidden(&login, false);
        let text = to_json(&cleared).expect("the paths are text");

        assert_eq!(cleared, SavedProfiles::default());
        assert!(!text.contains("accounts"), "{text}");
    }

    /// Decision 1: one id of two plugins is two accounts, so the user
    /// hides or names each for itself.
    #[test]
    fn the_choices_of_an_account_are_kept_per_plugin() {
        let of_plugin = |plugin: &str| {
            Account::new(
                plugin,
                ProviderId::new("openai"),
                "chatgpt:made-up-one",
                "you@example.com",
                AccountKind::Subscription,
                Vec::new(),
            )
        };
        let saved = SavedProfiles::default()
            .with_account_hidden(&of_plugin("openai-fork"), true)
            .with_account_name(&of_plugin("openai"), Some("Home".into()));

        let text = to_json(&saved).expect("the paths are text");
        let loaded = load(&text);

        assert_eq!(loaded, saved);
        assert!(text.contains(r#""plugin": "openai-fork""#), "{text}");
        assert!(loaded.is_account_hidden(&of_plugin("openai-fork")));
        assert!(!loaded.is_account_hidden(&of_plugin("openai")));
        assert_eq!(loaded.account_name(&of_plugin("openai")), Some("Home"));
    }

    /// An entry that names no plugin or no id, one that keeps nothing,
    /// and an entry of the earlier layout are left out (spec 2026-11-23,
    /// Decision 12).
    #[test]
    fn an_entry_that_names_no_account_is_left_out() {
        let text = r#"{
            "accounts": [
                { "plugin": "example", "id": "", "name": "Nobody" },
                { "plugin": "", "id": "x", "hidden": true },
                { "plugin": "example", "id": "y" },
                { "plugin": "example", "id": "z", "given_keys": [{ "slot": "admin" }] },
                { "provider": "openai", "account_id": "made-up", "hidden": true }
            ]
        }"#;

        assert_eq!(load(text), SavedProfiles::default());
    }

    /// Spec 2026-11-19, Decision 7: a hidden profile is kept by its agent
    /// and its folder, so a default profile, which has no entry of its
    /// own, stays hidden, and so does a profile after a new name.
    #[test]
    fn hidden_profiles_are_saved_by_agent_and_folder_and_read_back() {
        let saved = SavedProfiles::default()
            .with_profile_hidden(&default_claude(), true)
            .with_profile_hidden(&work_codex(), true);
        let renamed = Profile::added(
            codex_id(),
            "Codex (Office)",
            PathBuf::from("/home/user/.codex-work"),
        );
        let other_folder = Profile::default_for(
            codex_id(),
            "Codex",
            PathBuf::from("/home/user/.codex"),
        );

        let text = to_json(&saved).expect("the paths are text");
        let loaded = load(&text);

        assert_eq!(loaded, saved);
        assert!(loaded.is_profile_hidden(&default_claude()));
        assert!(loaded.is_profile_hidden(&renamed));
        assert!(!loaded.is_profile_hidden(&other_folder));
    }

    #[test]
    fn the_text_lists_each_hidden_profile_by_its_agent_and_folder() {
        let text = r#"{
            "hidden_profiles": [
                { "agent": "claude-code", "config_dir": "/home/user/.claude" },
                { "agent": "codex", "config_dir": "/home/user/.codex-work" }
            ]
        }"#;

        let expected = SavedProfiles::default()
            .with_profile_hidden(&default_claude(), true)
            .with_profile_hidden(&work_codex(), true);
        assert_eq!(load(text), expected);
    }

    #[test]
    fn show_again_forgets_the_hidden_profile() {
        let hidden = SavedProfiles::default()
            .with_profile_hidden(&work_codex(), true)
            .with_profile_hidden(&work_codex(), true);

        let shown = hidden.clone().with_profile_hidden(&work_codex(), false);
        let text = to_json(&shown).expect("the paths are text");

        assert!(hidden.is_profile_hidden(&work_codex()));
        assert_eq!(shown, SavedProfiles::default());
        assert!(!text.contains("hidden"), "{text}");
    }

    /// Spec 2026-11-19-agent-plugins, "What the UI shows": a hidden
    /// profile of an agent with no entry is kept, and is hidden again when
    /// its entry comes back.
    #[test]
    fn a_hidden_profile_of_an_unknown_agent_is_kept() {
        let text = r#"{
            "hidden_profiles": [
                { "agent": "future-agent", "config_dir": "/home/user/.future" }
            ]
        }"#;
        let future = Profile::added(
            AgentId::new("future-agent"),
            "Future",
            PathBuf::from("/home/user/.future"),
        );

        let loaded = load(text);

        assert!(loaded.is_profile_hidden(&future));
        assert_eq!(
            load(&to_json(&loaded).expect("the paths are text")),
            loaded
        );
    }
}
