//! Test helpers of the crate: a store in a folder of its own, and made-up
//! values of each group of tables.

use std::collections::BTreeMap;
use std::path::PathBuf;

use otty_agents::{
    Account, AccountKind, AgentId, DefaultProfileChanges, KeyRef, OwnLogin,
    Profile, ProfileId, ProviderId,
};
use otty_app_agents::AgentsSetup;
use otty_app_domain::exit_behavior::ExitBehavior;
use otty_app_domain::quick_launch::{
    CommandSpec, CustomCommand, EnvVar, QuickLaunch, SshCommand,
};
use otty_app_quick_launch::{
    QuickLaunchFile, QuickLaunchFolder, QuickLaunchNode,
};
use otty_app_testing::temp_dir::TempDir;
use otty_plugin_manifest::{PartKind, PluginVersion};
use otty_plugin_types::{FileHashes, InstalledPart, InstalledPlugin, Source};

use crate::store::Store;

/// The store of a new database in `folder`.
pub(crate) fn store_in(folder: &TempDir) -> Store {
    Store::open(folder.path()).expect("the store should open")
}

/// The installed plugin `id` from the registry, with two agent parts listed
/// out of the order of their ids, a provider part that is off and serves a
/// host, and the hashes of one tag.
pub(crate) fn plugin(id: &str) -> InstalledPlugin {
    let version = PluginVersion::parse("0.1.0").expect("a version");
    let wasm = format!("{id}.wasm");
    let hashes = BTreeMap::from([(
        format!("{id}-v0.1.0"),
        FileHashes::from([(wasm.clone(), "ab".repeat(32))]),
    )]);
    let parts = vec![
        InstalledPart::new(
            PartKind::Agent,
            &format!("{id}-writer"),
            true,
            Vec::new(),
        ),
        InstalledPart::new(
            PartKind::Agent,
            &format!("{id}-coder"),
            true,
            Vec::new(),
        ),
        InstalledPart::new(
            PartKind::Provider,
            &format!("{id}-cloud"),
            false,
            vec![String::from("api.example.com")],
        ),
    ];

    InstalledPlugin::from_saved(
        id,
        &format!("Plugin {id}"),
        Source::Registry {
            repository: format!("https://github.com/someone/{id}"),
        },
        version,
        &format!("{id}-v0.1.0"),
        &wasm,
        hashes,
        parts,
    )
}

/// An organization of the provider part of the plugin `plugin`.
pub(crate) fn account(plugin: &str, id: &str) -> Account {
    Account::new(
        plugin,
        ProviderId::new(format!("{plugin}-cloud")),
        id,
        "Made-up org",
        AccountKind::Organization,
        Vec::new(),
    )
}

/// An own login of the plugin `plugin`.
pub(crate) fn own_login(plugin: &str, id: &str) -> OwnLogin {
    OwnLogin::new(
        id,
        plugin,
        ProviderId::new(format!("{plugin}-cloud")),
        AgentId::new(format!("{plugin}-agent")),
    )
}

/// Saved profiles with a row in every table of the agents group, for the
/// plugin `plugin`. The lists are in the order the store reads them back:
/// the own logins in the order they were made, not by id.
pub(crate) fn agents_setup_of(plugin: &str) -> AgentsSetup {
    AgentsSetup::default()
        .with_default_changes(
            DefaultProfileChanges::new(AgentId::new("claude-code"))
                .with_name("Claude Code (Home)")
                .with_config_dir(PathBuf::from("/data/claude")),
        )
        .with_default_changes(
            DefaultProfileChanges::new(AgentId::new("codex"))
                .with_name("Codex (Home)"),
        )
        .with_added(Profile::added(
            ProfileId::new("codex-work"),
            AgentId::new("codex"),
            "Codex (Work)",
            PathBuf::from("/home/user/.codex-work"),
        ))
        .with_added(Profile::added(
            ProfileId::new("claude-code-work"),
            AgentId::new("claude-code"),
            "Claude Code (Work)",
            PathBuf::from("/home/user/.claude-work"),
        ))
        .with_given_key_of(
            &account(plugin, "org:a"),
            "admin",
            Some(KeyRef::File(PathBuf::from("/home/user/.org-key"))),
        )
        .with_given_key_of(
            &account(plugin, "org:a"),
            "billing",
            Some(KeyRef::EnvVar(String::from("ORG_BILLING_KEY"))),
        )
        .with_account_name(
            &account(plugin, "org:a"),
            Some(String::from("Acme")),
        )
        .with_account_hidden(&account(plugin, "org:b"), true)
        .with_profile_hidden(
            &Profile::added(
                ProfileId::new("claude-code-work"),
                AgentId::new("claude-code"),
                "Claude Code (Work)",
                PathBuf::from("/home/user/.claude-work"),
            ),
            true,
        )
        .with_own_login(own_login(plugin, &format!("{plugin}-login")))
        .with_own_login(own_login(plugin, &format!("{plugin}-a-login")))
        .with_found_report_shown()
        .with_keyring_allowed_for(plugin)
}

/// A launch of `program` on this computer.
pub(crate) fn local_launch(title: &str, program: &str) -> QuickLaunchNode {
    QuickLaunchNode::Command(QuickLaunch::new(
        String::from(title),
        CommandSpec::Custom {
            custom: CustomCommand::new(
                String::from(program),
                vec![String::from("-la"), String::from("two words")],
                vec![EnvVar::new(String::from("LANG"), String::from("C"))],
                Some(String::from("/home/user/projects")),
            ),
        },
        ExitBehavior::KeepOpen,
    ))
}

/// A launch over SSH to `host` on `port`, as `user` when one is given.
pub(crate) fn ssh_launch(
    title: &str,
    port: u16,
    user: Option<&str>,
) -> QuickLaunchNode {
    QuickLaunchNode::Command(QuickLaunch::new(
        String::from(title),
        CommandSpec::Ssh {
            ssh: SshCommand::new(
                String::from("192.168.1.20"),
                port,
                user.map(String::from),
                Some(String::from("/home/user/.ssh/id_ed25519")),
                vec![String::from("-A")],
            ),
        },
        ExitBehavior::CloseOnSuccess,
    ))
}

/// A tree of launches whose top holds `children`.
pub(crate) fn launches_with(children: Vec<QuickLaunchNode>) -> QuickLaunchFile {
    QuickLaunchFile::with_root(QuickLaunchFolder::new(
        String::from("Root"),
        true,
        children,
    ))
}

/// A folder of the tree.
pub(crate) fn folder(
    title: &str,
    expanded: bool,
    children: Vec<QuickLaunchNode>,
) -> QuickLaunchNode {
    QuickLaunchNode::Folder(QuickLaunchFolder::new(
        String::from(title),
        expanded,
        children,
    ))
}

/// The launches as JSON, to compare two trees: the tree has no `PartialEq`.
pub(crate) fn json_of(launches: &QuickLaunchFile) -> serde_json::Value {
    serde_json::to_value(launches).expect("the launches turn into JSON")
}
