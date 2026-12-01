//! The plugin manifest, `otty-plugin.toml` (spec 2026-11-19-agent-plugins,
//! "What a plugin is"): the plugin and its parts. It is checked as a whole
//! when read. It declares no permissions: a plugin has full access (ADR
//! 0002). The contracts the plugin serves are not in it: the `.wasm`
//! exports them.

mod error;
pub(crate) mod raw;

use std::collections::BTreeSet;

use crate::agent_program::{ProgramInstall, ProgramPlace};
use crate::environment::is_variable_name;
use crate::login_rule::LoginRule;
pub use crate::manifest::error::ManifestError;
use crate::manifest::raw::{RawAgent, RawManifest, RawPlugin, RawProvider};
use crate::part::{PartKind, PartRef, is_valid_id};
use crate::plugin_page::is_plugin_page;
use crate::version::PluginVersion;

/// The manifest's file name in a release or a folder.
pub const MANIFEST_FILE: &str = "otty-plugin.toml";

/// A checked manifest, with the text it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    plugin: PluginInfo,
    agents: Vec<AgentPart>,
    providers: Vec<ProviderPart>,
    text: String,
}

impl Manifest {
    /// The TOML text the manifest was read from: the plugin process reads
    /// the manifest again from it, as OTTY read it.
    ///
    /// ```
    /// use otty_plugin_manifest::Manifest;
    ///
    /// let text = r#"
    ///     [plugin]
    ///     id = "example"
    ///     name = "Example"
    ///     version = "0.1.0"
    ///     wasm = "example.wasm"
    ///
    ///     [[agents.agent]]
    ///     id = "example-agent"
    ///     name = "Example agent"
    ///     icon = "example.svg"
    ///     "#;
    /// let manifest = Manifest::parse(text).expect("a valid manifest");
    ///
    /// assert_eq!(Manifest::parse(manifest.text()), Ok(manifest));
    /// ```
    pub fn text(&self) -> &str {
        &self.text
    }

    /// `[plugin]`.
    pub fn plugin(&self) -> &PluginInfo {
        &self.plugin
    }

    /// The `[[agents.agent]]` parts.
    pub fn agents(&self) -> &[AgentPart] {
        &self.agents
    }

    /// The `[[agents.provider]]` parts.
    pub fn providers(&self) -> &[ProviderPart] {
        &self.providers
    }

    /// Every part, agents first.
    pub fn parts(&self) -> Vec<PartRef> {
        let agents = self.agents.iter().map(|part| PartRef::agent(part.id()));
        let providers = self
            .providers
            .iter()
            .map(|part| PartRef::provider(part.id()));

        agents.chain(providers).collect()
    }

    /// The part whose icon stands for the whole plugin: its first part,
    /// agents first. A checked manifest always has one.
    pub fn icon_part(&self) -> Option<PartRef> {
        self.parts().into_iter().next()
    }

    /// The file name of the icon that stands for the whole plugin, the
    /// one of [`Manifest::icon_part`]: OTTY shows it for an installed
    /// plugin, and the registry names it in its catalog, by this one rule.
    ///
    /// ```
    /// use otty_plugin_manifest::Manifest;
    ///
    /// let manifest = Manifest::parse(
    ///     r#"
    ///     [plugin]
    ///     id = "example"
    ///     name = "Example"
    ///     version = "0.1.0"
    ///     wasm = "example.wasm"
    ///
    ///     [[agents.agent]]
    ///     id = "example-agent"
    ///     name = "Example agent"
    ///     icon = "example.svg"
    ///     "#,
    /// )
    /// .expect("a valid manifest");
    ///
    /// assert_eq!(manifest.icon(), Some("example.svg"));
    /// ```
    pub fn icon(&self) -> Option<&str> {
        let part = self.icon_part()?;

        self.part(&part).map(ManifestPart::icon)
    }

    /// Whether the manifest lists the part `part`.
    ///
    /// ```
    /// use otty_plugin_manifest::{Manifest, PartRef};
    ///
    /// let manifest = Manifest::parse(
    ///     r#"
    ///     [plugin]
    ///     id = "example"
    ///     name = "Example"
    ///     version = "0.1.0"
    ///     wasm = "example.wasm"
    ///
    ///     [[agents.agent]]
    ///     id = "example-agent"
    ///     name = "Example agent"
    ///     icon = "example.svg"
    ///     "#,
    /// )
    /// .expect("a valid manifest");
    ///
    /// assert!(manifest.has_part(&PartRef::agent("example-agent")));
    /// assert!(!manifest.has_part(&PartRef::provider("example-agent")));
    /// ```
    pub fn has_part(&self, part: &PartRef) -> bool {
        self.part(part).is_some()
    }

    /// The part `part`, an agent part or a provider part; `None` when the
    /// manifest does not list it.
    ///
    /// ```
    /// use otty_plugin_manifest::{Manifest, PartRef};
    ///
    /// let manifest = Manifest::parse(
    ///     r#"
    ///     [plugin]
    ///     id = "example"
    ///     name = "Example"
    ///     version = "0.1.0"
    ///     wasm = "example.wasm"
    ///
    ///     [[agents.agent]]
    ///     id = "example-agent"
    ///     name = "Example agent"
    ///     icon = "example.svg"
    ///     "#,
    /// )
    /// .expect("a valid manifest");
    ///
    /// let part = manifest.part(&PartRef::agent("example-agent"));
    ///
    /// assert_eq!(part.map(|part| part.name()), Some("Example agent"));
    /// assert_eq!(part.map(|part| part.icon()), Some("example.svg"));
    /// ```
    pub fn part(&self, part: &PartRef) -> Option<ManifestPart<'_>> {
        match part.kind() {
            PartKind::Agent => self
                .agents
                .iter()
                .find(|agent| agent.id() == part.id())
                .map(ManifestPart::Agent),
            PartKind::Provider => self
                .providers
                .iter()
                .find(|provider| provider.id() == part.id())
                .map(ManifestPart::Provider),
        }
    }

    /// The manifest in `text`, checked as a whole.
    ///
    /// ```
    /// use otty_plugin_manifest::Manifest;
    ///
    /// let manifest = Manifest::parse(
    ///     r#"
    ///     [plugin]
    ///     id = "example"
    ///     name = "Example"
    ///     version = "0.1.0"
    ///     wasm = "example.wasm"
    ///
    ///     [[agents.agent]]
    ///     id = "example-agent"
    ///     name = "Example agent"
    ///     icon = "example.svg"
    ///     program = "example-agent"
    ///     "#,
    /// )
    /// .expect("a valid manifest");
    ///
    /// assert_eq!(manifest.plugin().id(), "example");
    /// assert_eq!(manifest.agents().len(), 1);
    /// ```
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let raw: RawManifest = toml::from_str(text).map_err(|error| {
            ManifestError::Shape(error.message().to_string())
        })?;

        Self::of_raw(&raw, text)
    }

    /// The manifest in the file bytes `bytes`, checked as a whole: the
    /// file must be UTF-8 text.
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, ManifestError> {
        let text = std::str::from_utf8(bytes).map_err(|_| {
            ManifestError::Shape("it is not UTF-8 text".to_string())
        })?;

        Self::parse(text)
    }

    /// The manifest `raw` as `toml` read it from `text`, checked as a
    /// whole.
    pub(crate) fn of_raw(
        raw: &RawManifest,
        text: &str,
    ) -> Result<Self, ManifestError> {
        let plugin = PluginInfo::of_raw(&raw.plugin)?;
        let agents = raw
            .agents
            .agent
            .iter()
            .map(AgentPart::of_raw)
            .collect::<Result<Vec<_>, _>>()?;
        let providers = raw
            .agents
            .provider
            .iter()
            .map(|provider| ProviderPart::of_raw(provider, &agents))
            .collect::<Result<Vec<_>, _>>()?;

        let manifest = Self {
            plugin,
            agents,
            providers,
            text: text.to_string(),
        };
        manifest.check_parts()?;

        Ok(manifest)
    }

    /// Checks the parts against each other: there is one at least, and no
    /// two of one kind share an id.
    fn check_parts(&self) -> Result<(), ManifestError> {
        let parts = self.parts();
        if parts.is_empty() {
            return Err(ManifestError::NoParts);
        }

        let mut seen = BTreeSet::new();
        for part in &parts {
            if !seen.insert((part.kind(), part.id())) {
                return Err(ManifestError::DuplicatePart {
                    kind: part.kind(),
                    id: part.id().to_string(),
                });
            }
        }

        Ok(())
    }
}
/// `[plugin]`: what the plugin is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginInfo {
    id: String,
    name: String,
    version: PluginVersion,
    description: Option<String>,
    repository: Option<String>,
    license: Option<String>,
    authors: Vec<String>,
    wasm: String,
}

impl PluginInfo {
    /// The plugin id; a new id is a new plugin.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The name shown in Plugins mode.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The release version; it equals the release tag without `v`.
    pub fn version(&self) -> &PluginVersion {
        &self.version
    }

    /// One line on what the plugin reads.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// The plugin's repository, an `https` page with a host.
    pub fn repository(&self) -> Option<&str> {
        self.repository.as_deref()
    }

    /// The plugin's licence.
    pub fn license(&self) -> Option<&str> {
        self.license.as_deref()
    }

    /// The plugin's authors.
    pub fn authors(&self) -> &[String] {
        &self.authors
    }

    /// The file name of the component, next to the manifest.
    pub fn wasm(&self) -> &str {
        &self.wasm
    }

    fn of_raw(raw: &RawPlugin) -> Result<Self, ManifestError> {
        if !is_valid_id(&raw.id) {
            return Err(ManifestError::BadPluginId(raw.id.clone()));
        }
        if raw.name.trim().is_empty() {
            return Err(ManifestError::MissingName("plugin".to_string()));
        }
        let Some(version) = PluginVersion::parse(&raw.version) else {
            return Err(ManifestError::BadVersion(raw.version.clone()));
        };
        if !is_plain_file_name(&raw.wasm, ".wasm") {
            return Err(ManifestError::BadWasmName(raw.wasm.clone()));
        }
        if let Some(repository) = &raw.repository
            && !is_plugin_page(repository)
        {
            return Err(ManifestError::BadRepository(repository.clone()));
        }

        Ok(Self {
            id: raw.id.clone(),
            name: raw.name.clone(),
            version,
            description: raw.description.clone(),
            repository: raw.repository.clone(),
            license: raw.license.clone(),
            authors: raw.authors.clone(),
            wasm: raw.wasm.clone(),
        })
    }
}

/// One `[[agents.agent]]` part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPart {
    id: String,
    name: String,
    description: Option<String>,
    icon: String,
    program: Option<String>,
    program_places: Vec<ProgramPlace>,
    tested_version: Option<String>,
    folder_env: Option<String>,
    install: Option<ProgramInstall>,
    keyring: Vec<String>,
}

impl AgentPart {
    /// The agent id, saved in the saved profiles; it never changes.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The agent's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// One sentence on what the part does, shown on its card in Plugins
    /// mode.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// The file name of the agent's SVG icon, next to the manifest.
    pub fn icon(&self) -> &str {
        &self.icon
    }

    /// The agent's program, looked up on `PATH` to tell whether it is
    /// installed.
    pub fn program(&self) -> Option<&str> {
        self.program.as_deref()
    }

    /// The places the agent's official installer puts its program, which
    /// OTTY checks when the login shell does not find it by its name.
    pub fn program_places(&self) -> &[ProgramPlace] {
        &self.program_places
    }

    /// How to install the agent's program, if the part says.
    pub fn install(&self) -> Option<&ProgramInstall> {
        self.install.as_ref()
    }

    /// The newest agent version this release was checked with.
    pub fn tested_version(&self) -> Option<&str> {
        self.tested_version.as_deref()
    }

    /// The variable that moves the agent's config folder, such as
    /// `CODEX_HOME`: OTTY sets it to the folder of a profile that is not
    /// the default one.
    pub fn folder_env(&self) -> Option<&str> {
        self.folder_env.as_deref()
    }

    /// The services of the system keyring the agent keeps its keys in,
    /// such as `Codex Auth`. OTTY asks the user once before the plugin may
    /// read the keyring, since a read may make the system ask to unlock
    /// it, and names these services then.
    pub fn keyring(&self) -> &[String] {
        &self.keyring
    }

    fn of_raw(raw: &RawAgent) -> Result<Self, ManifestError> {
        let part = PartRef::agent(&raw.id);
        check_part_id(&part)?;
        check_name(&raw.name, &part)?;
        let icon = checked_icon(raw.icon.as_deref(), &part)?;
        let program_places = program_places(&raw.program_places, &part)?;
        let install = raw
            .install
            .as_ref()
            .map(|install| {
                ProgramInstall::new(&install.command, install.page.as_deref())
            })
            .transpose()
            .map_err(|problem| ManifestError::BadInstall {
                part: part.clone(),
                problem,
            })?;
        check_folder_env(raw.folder_env.as_deref(), &part)?;
        if raw.keyring.iter().any(|service| service.trim().is_empty()) {
            return Err(ManifestError::BadPart {
                part,
                reason: "names an empty keyring service".to_string(),
            });
        }

        Ok(Self {
            id: raw.id.clone(),
            name: raw.name.clone(),
            description: raw.description.clone(),
            icon,
            program: raw.program.clone(),
            program_places,
            tested_version: raw.tested_version.clone(),
            folder_env: raw.folder_env.clone(),
            install,
            keyring: raw.keyring.clone(),
        })
    }
}

/// One `[[agents.provider]]` part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderPart {
    id: String,
    name: String,
    description: Option<String>,
    icon: String,
    hosts: Vec<String>,
    usage_page: Option<String>,
    plan_usage_page: Option<String>,
    priced_as: Option<String>,
    program: Option<String>,
    program_places: Vec<ProgramPlace>,
    logins: Vec<LoginRule>,
}

impl ProviderPart {
    /// The provider id; provider ids and agent ids are separate lists.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The provider's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// One sentence on what the part does, shown on its card in Plugins
    /// mode.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// The file name of the provider's SVG icon, next to the manifest.
    pub fn icon(&self) -> &str {
        &self.icon
    }

    /// The hosts of the provider's servers: an account known by a host,
    /// such as the server a key is sent to, is the provider's when its
    /// host is one of these or ends with `.` and one of these.
    pub fn hosts(&self) -> &[String] {
        &self.hosts
    }

    /// The provider's usage page: of a key or an organization, and of a
    /// subscription when the part names no page of its plan.
    pub fn usage_page(&self) -> Option<&str> {
        self.usage_page.as_deref()
    }

    /// The usage page of a subscription's plan, such as ChatGPT's page of
    /// the Codex limits, when it is another page than [`Self::usage_page`].
    pub fn plan_usage_page(&self) -> Option<&str> {
        self.plan_usage_page.as_deref()
    }

    /// The name the LiteLLM price table knows the provider by, when it is
    /// not the id, such as `gemini` for the id `google`.
    pub fn priced_as(&self) -> Option<&str> {
        self.priced_as.as_deref()
    }

    /// The provider's own program, such as a login program of a plugin
    /// with no agent part.
    pub fn program(&self) -> Option<&str> {
        self.program.as_deref()
    }

    /// The places the installer of the provider's program puts it, which
    /// OTTY checks when the login shell does not find it by its name.
    pub fn program_places(&self) -> &[ProgramPlace] {
        &self.program_places
    }

    /// The agent parts of the plugin whose profiles the part reads its
    /// accounts in.
    pub fn logins(&self) -> &[LoginRule] {
        &self.logins
    }

    /// The `logins` entry that offers Add account → "Log in with" its
    /// agent part, if one does (spec
    /// 2026-11-23-accounts-apart-from-profiles, Decision 6); at most one
    /// does.
    pub fn log_in(&self) -> Option<&LoginRule> {
        self.logins.iter().find(|rule| rule.offers_log_in())
    }

    fn of_raw(
        raw: &RawProvider,
        agents: &[AgentPart],
    ) -> Result<Self, ManifestError> {
        let part = PartRef::provider(&raw.id);
        check_part_id(&part)?;
        check_name(&raw.name, &part)?;
        let icon = checked_icon(raw.icon.as_deref(), &part)?;
        if raw.hosts.is_empty() {
            return Err(ManifestError::BadPart {
                part,
                reason: "lists no host".to_string(),
            });
        }
        for host in &raw.hosts {
            check_host(host, &part)?;
        }
        for page in raw.usage_page.iter().chain(&raw.plan_usage_page) {
            if !is_plugin_page(page) {
                return Err(ManifestError::BadPart {
                    part,
                    reason: format!(
                        "has the usage page `{page}`, not an https:// page \
                         with a host"
                    ),
                });
            }
        }
        if raw
            .priced_as
            .as_ref()
            .is_some_and(|name| name.trim().is_empty())
        {
            return Err(ManifestError::BadPart {
                part,
                reason: "has an empty `priced_as`".to_string(),
            });
        }
        let program_places = program_places(&raw.program_places, &part)?;
        let logins = LoginRule::all_of_raw(&raw.logins, agents, &part)?;

        Ok(Self {
            id: raw.id.clone(),
            name: raw.name.clone(),
            description: raw.description.clone(),
            icon,
            hosts: raw.hosts.clone(),
            usage_page: raw.usage_page.clone(),
            plan_usage_page: raw.plan_usage_page.clone(),
            priced_as: raw.priced_as.clone(),
            program: raw.program.clone(),
            program_places,
            logins,
        })
    }
}

/// One part of a manifest as [`Manifest::part`] finds it: an agent part
/// or a provider part, with what both kinds have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestPart<'a> {
    /// An `[[agents.agent]]` part.
    Agent(&'a AgentPart),
    /// An `[[agents.provider]]` part.
    Provider(&'a ProviderPart),
}

impl<'a> ManifestPart<'a> {
    /// The part's name, such as "Codex".
    pub fn name(self) -> &'a str {
        match self {
            ManifestPart::Agent(agent) => agent.name(),
            ManifestPart::Provider(provider) => provider.name(),
        }
    }

    /// One sentence on what the part does, when it says.
    pub fn description(self) -> Option<&'a str> {
        match self {
            ManifestPart::Agent(agent) => agent.description(),
            ManifestPart::Provider(provider) => provider.description(),
        }
    }

    /// The file name of the part's SVG icon, next to the manifest.
    pub fn icon(self) -> &'a str {
        match self {
            ManifestPart::Agent(agent) => agent.icon(),
            ManifestPart::Provider(provider) => provider.icon(),
        }
    }
}

/// Checks that `folder_env`, the variable that moves a config folder,
/// which an agent part or a `logins` entry of `part` may name, is a
/// variable name.
pub(crate) fn check_folder_env(
    folder_env: Option<&str>,
    part: &PartRef,
) -> Result<(), ManifestError> {
    let Some(name) = folder_env else {
        return Ok(());
    };
    if is_variable_name(name) {
        return Ok(());
    }

    Err(ManifestError::BadPart {
        part: part.clone(),
        reason: format!("names `{name}`, which is not a variable name"),
    })
}

/// The program places `places` of `part`, checked.
fn program_places(
    places: &[String],
    part: &PartRef,
) -> Result<Vec<ProgramPlace>, ManifestError> {
    places
        .iter()
        .map(|place| {
            ProgramPlace::parse(place).map_err(|problem| {
                ManifestError::BadProgramPlace {
                    part: part.clone(),
                    place: place.clone(),
                    problem,
                }
            })
        })
        .collect()
}

/// Checks that `host` is a lowercase host name such as `api.openai.com`.
fn check_host(host: &str, part: &PartRef) -> Result<(), ManifestError> {
    // Each label of a host in small letters has the rule of an id:
    // letters, digits and dashes, with no dash at either end.
    if host.split('.').all(is_valid_id) {
        return Ok(());
    }

    Err(ManifestError::BadHost {
        part: part.clone(),
        host: host.to_string(),
    })
}

fn check_part_id(part: &PartRef) -> Result<(), ManifestError> {
    if is_valid_id(part.id()) {
        return Ok(());
    }

    Err(ManifestError::BadPartId {
        kind: part.kind(),
        id: part.id().to_string(),
    })
}

fn check_name(name: &str, part: &PartRef) -> Result<(), ManifestError> {
    if name.trim().is_empty() {
        return Err(ManifestError::MissingName(part.to_string()));
    }

    Ok(())
}

fn checked_icon(
    icon: Option<&str>,
    part: &PartRef,
) -> Result<String, ManifestError> {
    let Some(icon) = icon.filter(|icon| !icon.is_empty()) else {
        return Err(ManifestError::MissingIcon(part.clone()));
    };
    if !is_plain_file_name(icon, ".svg") {
        return Err(ManifestError::BadIconName {
            part: part.clone(),
            icon: icon.to_string(),
        });
    }

    Ok(icon.to_string())
}

/// Whether `name` is a file name with no folder, not hidden, ending in
/// `extension`.
fn is_plain_file_name(name: &str, extension: &str) -> bool {
    name.len() > extension.len()
        && name.ends_with(extension)
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_program::{
        ProgramInstallError, ProgramPlace, ProgramPlaceError,
    };
    use crate::testing::{
        OPENAI_MANIFEST, OPENCODE_MANIFEST, edited, with_codex_logins,
    };

    fn refusal(text: &str) -> ManifestError {
        Manifest::parse(text).expect_err("refused")
    }

    #[test]
    fn a_manifest_file_is_read_as_utf8_text() {
        let parsed = Manifest::parse_bytes(OPENAI_MANIFEST.as_bytes());
        let not_text = Manifest::parse_bytes(&[0xff, 0xfe, 0x00]);

        assert_eq!(parsed, Manifest::parse(OPENAI_MANIFEST));
        assert_eq!(
            not_text,
            Err(ManifestError::Shape("it is not UTF-8 text".to_string()))
        );
    }

    /// Issue 36: each part may say in one sentence what it does; a part
    /// that says nothing has no description.
    #[test]
    fn a_part_may_say_what_it_does() {
        let text = edited(
            OPENAI_MANIFEST,
            r#"icon = "codex.svg""#,
            r#"icon = "codex.svg"
description = "Finds Codex profiles, sessions, tokens and logins.""#,
        );

        let provider = edited(
            OPENAI_MANIFEST,
            r#"icon = "openai.svg""#,
            r#"icon = "openai.svg"
description = "Reads ChatGPT limits and OpenAI API spending.""#,
        );

        let manifest = Manifest::parse(&text).expect("valid");
        let with_provider = Manifest::parse(&provider).expect("valid");

        assert_eq!(
            manifest.agents()[0].description(),
            Some("Finds Codex profiles, sessions, tokens and logins.")
        );
        assert_eq!(manifest.providers()[0].description(), None);
        assert_eq!(
            with_provider.providers()[0].description(),
            Some("Reads ChatGPT limits and OpenAI API spending.")
        );
        assert_eq!(with_provider.agents()[0].description(), None);
    }

    /// Issue 08 of spec 2026-11-27-agents-review-followups: a part is
    /// found by its kind and id, with its name, description and icon; an
    /// id of the other kind, or one the manifest does not list, finds
    /// nothing.
    #[test]
    fn a_part_is_found_by_its_kind_and_id() {
        let text = edited(
            OPENAI_MANIFEST,
            r#"icon = "codex.svg""#,
            r#"icon = "codex.svg"
description = "Finds Codex profiles.""#,
        );
        let manifest = Manifest::parse(&text).expect("valid");

        let agent = manifest.part(&PartRef::agent("codex")).expect("codex");
        let provider =
            manifest.part(&PartRef::provider("openai")).expect("openai");

        assert_eq!(agent.name(), "Codex");
        assert_eq!(agent.description(), Some("Finds Codex profiles."));
        assert_eq!(agent.icon(), "codex.svg");
        assert_eq!(provider.name(), "OpenAI");
        assert_eq!(provider.description(), None);
        assert_eq!(provider.icon(), "openai.svg");
        assert!(manifest.part(&PartRef::provider("codex")).is_none());
        assert!(manifest.part(&PartRef::agent("gemini")).is_none());
    }

    /// The icon of a plugin is the one of its first part, agents first:
    /// OTTY shows it for an installed plugin and the registry names it in
    /// the catalog, by this one rule.
    #[test]
    fn the_icon_of_a_plugin_is_the_one_of_its_first_part() {
        let agent_block = "[[agents.agent]]\nid = \"codex\"\nname = \
                           \"Codex\"\nicon = \"codex.svg\"\nprogram = \
                           \"codex\"\ntested_version = \"0.169.0\"\n";
        let both = Manifest::parse(OPENAI_MANIFEST).expect("valid");
        let provider_only =
            Manifest::parse(&edited(OPENAI_MANIFEST, agent_block, ""))
                .expect("valid");

        assert_eq!(both.icon_part(), Some(PartRef::agent("codex")));
        assert_eq!(both.icon(), Some("codex.svg"));
        assert_eq!(
            provider_only.icon_part(),
            Some(PartRef::provider("openai"))
        );
        assert_eq!(provider_only.icon(), Some("openai.svg"));
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 5: a
    /// provider part names the agent parts of its plugin whose profiles
    /// it reads.
    #[test]
    fn a_provider_part_names_the_logins_it_reads_in_profiles() {
        let manifest = Manifest::parse(&with_codex_logins()).expect("valid");

        let logins = manifest.providers()[0].logins();

        assert_eq!(logins.len(), 1);
        assert_eq!(logins[0].agent(), "codex");
        assert_eq!(logins[0].agent_name(), "Codex");
        assert_eq!(logins[0].folder_env(), Some("CODEX_HOME"));
        assert!(
            Manifest::parse(OPENAI_MANIFEST).expect("valid").providers()[0]
                .logins()
                .is_empty()
        );
    }

    /// Spec 2026-11-23-accounts-apart-from-profiles, Decision 6: a
    /// `logins` entry may offer "Log in with" its agent part, which makes
    /// OTTY's own login there; an entry offers nothing by default.
    #[test]
    fn a_logins_entry_may_offer_log_in_with_its_agent() {
        let offering = edited(
            &with_codex_logins(),
            r#"folder_env = "CODEX_HOME""#,
            "folder_env = \"CODEX_HOME\"\nlog_in = true",
        );

        let manifest = Manifest::parse(&offering).expect("valid");
        let plain = Manifest::parse(&with_codex_logins()).expect("valid");

        let part = &manifest.providers()[0];
        assert!(part.logins()[0].offers_log_in());
        assert_eq!(part.log_in().map(LoginRule::agent_name), Some("Codex"));
        assert!(!plain.providers()[0].logins()[0].offers_log_in());
        assert_eq!(plain.providers()[0].log_in(), None);
    }

    /// Decision 6: at most one entry of a part offers "Log in with", so
    /// Add account knows which agent logs in.
    #[test]
    fn two_entries_that_offer_log_in_are_refused() {
        let entry =
            "\n[[agents.provider.logins]]\nagent = \"codex\"\nlog_in = true\n";
        let text = format!("{}{entry}{entry}", with_codex_logins());

        let error = refusal(&text);

        assert!(
            matches!(&error, ManifestError::BadPart { part, reason }
                if *part == PartRef::provider("openai")
                    && reason.contains("log_in")),
            "{error:?}"
        );
    }

    /// Decision 5: a provider part never reads the profiles of another
    /// plugin, so `agent` names an agent part of the same manifest.
    #[test]
    fn logins_of_no_agent_part_of_the_plugin_are_refused() {
        for agent in ["claude-code", "openai", ""] {
            let error = refusal(&edited(
                &with_codex_logins(),
                r#"agent = "codex""#,
                &format!(r#"agent = "{agent}""#),
            ));

            assert!(
                matches!(
                    &error,
                    ManifestError::BadPart { part, reason }
                        if *part == PartRef::provider("openai")
                            && reason.contains(&format!("`{agent}`"))
                ),
                "{agent}: {error:?}"
            );
        }
    }

    #[test]
    fn a_login_folder_variable_that_is_no_variable_name_is_refused() {
        let error = refusal(&edited(
            &with_codex_logins(),
            r#"folder_env = "CODEX_HOME""#,
            r#"folder_env = "CODEX-HOME""#,
        ));

        assert!(
            matches!(&error, ManifestError::BadPart { reason, .. } if reason.contains("`CODEX-HOME`")),
            "{error:?}"
        );
    }

    #[test]
    fn a_manifest_with_two_parts_is_read() {
        let manifest = Manifest::parse(OPENAI_MANIFEST).expect("valid");

        assert_eq!(manifest.plugin().id(), "openai");
        assert_eq!(manifest.plugin().version().to_string(), "0.4.0");
        assert_eq!(
            manifest.parts(),
            vec![PartRef::agent("codex"), PartRef::provider("openai"),]
        );
        assert!(manifest.has_part(&PartRef::agent("codex")));
        assert!(manifest.has_part(&PartRef::provider("openai")));
        assert!(!manifest.has_part(&PartRef::agent("openai")));
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: a plugin has full
    /// access, so a manifest declares no permissions; one that still does
    /// is refused like any unknown table, with no translation of the old
    /// format (Agents mode is unreleased).
    #[test]
    fn a_manifest_with_permissions_is_refused() {
        let sections = [
            "\n[agents.agent.permissions]\nread = [\"~/.codex*/**\"]\n",
            "\n[[agents.agent.starts]]\nargs = []\n",
            "\n[agents.provider.permissions]\nhttp = [\"chatgpt.com\"]\n",
            "\n[[agents.provider.starts]]\nprogram = \"codex\"\n",
        ];

        for section in sections {
            let (agent, provider) = OPENAI_MANIFEST
                .split_once("[[agents.provider]]")
                .expect("two parts");
            let text = if section.contains("agents.agent") {
                format!("{agent}{section}[[agents.provider]]{provider}")
            } else {
                format!("{OPENAI_MANIFEST}{section}")
            };

            let error = refusal(&text);

            assert!(
                matches!(&error, ManifestError::Shape(reason) if reason.contains("unknown field")),
                "{section}: {error:?}"
            );
        }
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: a `logins` entry
    /// names its agent part only; what the provider part reads in its
    /// folders is no longer declared.
    #[test]
    fn a_logins_entry_with_read_or_keys_is_refused() {
        let with_read =
            format!("{}read = [\"sessions/**\"]\n", with_codex_logins());

        let error = refusal(&with_read);

        assert!(
            matches!(&error, ManifestError::Shape(reason) if reason.contains("unknown field")),
            "{error:?}"
        );
    }

    /// An agent part names the variable that moves its config folder, a
    /// variable name; a part names none by default.
    #[test]
    fn an_agent_part_may_name_its_folder_variable() {
        let text = edited(
            OPENAI_MANIFEST,
            r#"tested_version = "0.169.0""#,
            "tested_version = \"0.169.0\"\nfolder_env = \"CODEX_HOME\"",
        );

        let manifest = Manifest::parse(&text).expect("valid");
        let plain = Manifest::parse(OPENAI_MANIFEST).expect("valid");
        let bad = refusal(&edited(&text, "\"CODEX_HOME\"", "\"CODEX-HOME\""));

        assert_eq!(manifest.agents()[0].folder_env(), Some("CODEX_HOME"));
        assert_eq!(plain.agents()[0].folder_env(), None);
        assert!(
            matches!(&bad, ManifestError::BadPart { reason, .. } if reason.contains("`CODEX-HOME`")),
            "{bad:?}"
        );
    }

    /// The keyring consent stays (ADR 0002, point 6): an agent part names
    /// the keyring services its agent keeps keys in, which OTTY names when
    /// it asks the user to allow the read. A part names none by default.
    #[test]
    fn an_agent_part_may_name_the_keyring_services_of_its_agent() {
        let text = edited(
            OPENAI_MANIFEST,
            r#"tested_version = "0.169.0""#,
            "tested_version = \"0.169.0\"\nkeyring = [\"Codex Auth\"]",
        );

        let manifest = Manifest::parse(&text).expect("valid");
        let plain = Manifest::parse(OPENAI_MANIFEST).expect("valid");
        let blank = refusal(&edited(&text, "\"Codex Auth\"", "\" \""));

        assert_eq!(manifest.agents()[0].keyring(), ["Codex Auth"]);
        assert!(plain.agents()[0].keyring().is_empty());
        assert!(matches!(blank, ManifestError::BadPart { .. }), "{blank:?}");
    }

    /// Issue 21: the parts belong to the `agents` domain, so a part
    /// table at the top level is an unknown key.
    #[test]
    fn a_part_outside_its_domain_is_an_unknown_key() {
        let agent = refusal(
            &OPENAI_MANIFEST
                .replace("[[agents.agent", "[[agent")
                .replace("[agents.agent", "[agent"),
        );
        let provider = refusal(
            &OPENAI_MANIFEST
                .replace("[[agents.provider", "[[provider")
                .replace("[agents.provider", "[provider"),
        );

        for error in [agent, provider] {
            assert!(
                matches!(&error, ManifestError::Shape(text) if text.contains("unknown field")),
                "{error:?}"
            );
        }
    }

    /// Issue 21: an extension point the `agents` domain does not have is
    /// refused.
    #[test]
    fn an_unknown_point_of_the_domain_is_refused() {
        let error = refusal(&edited(
            OPENAI_MANIFEST,
            "[[agents.provider]]",
            "[[agents.panel]]",
        ));

        assert!(matches!(error, ManifestError::Shape(_)), "{error:?}");
    }

    #[test]
    fn a_bad_plugin_id_is_refused() {
        let error = refusal(&edited(
            OPENAI_MANIFEST,
            r#"id = "openai""#,
            r#"id = "Open_AI""#,
        ));

        assert_eq!(error, ManifestError::BadPluginId("Open_AI".to_string()));
        assert!(
            error
                .to_string()
                .contains("lowercase letters, digits and dashes")
        );
    }

    #[test]
    fn a_bad_part_id_is_refused() {
        let error = refusal(&edited(
            OPENAI_MANIFEST,
            r#"id = "codex""#,
            r#"id = "co dex""#,
        ));

        assert!(matches!(
            error,
            ManifestError::BadPartId {
                kind: PartKind::Agent,
                ..
            }
        ));
    }

    #[test]
    fn a_version_that_is_not_semver_is_refused() {
        let error = refusal(&edited(
            OPENAI_MANIFEST,
            r#"version = "0.4.0""#,
            r#"version = "v0.4""#,
        ));

        assert_eq!(error, ManifestError::BadVersion("v0.4".to_string()));
    }

    #[test]
    fn a_missing_icon_is_refused() {
        let error =
            refusal(&edited(OPENAI_MANIFEST, "icon = \"codex.svg\"\n", ""));

        assert_eq!(error, ManifestError::MissingIcon(PartRef::agent("codex")));
        assert_eq!(error.to_string(), "The agent part `codex` has no icon");
    }

    #[test]
    fn an_icon_in_another_folder_is_refused() {
        let error = refusal(&edited(
            OPENAI_MANIFEST,
            r#""codex.svg""#,
            r#""../codex.svg""#,
        ));

        assert!(matches!(error, ManifestError::BadIconName { .. }));
    }

    /// Issue 15 of spec 2026-11-23-accounts-apart-from-profiles: the
    /// contract versions come from the `.wasm`, so a manifest that still
    /// names them in `[api]` is refused like any unknown table.
    #[test]
    fn a_manifest_with_api_is_refused() {
        let text =
            format!("{OPENAI_MANIFEST}\n[api]\nagents.agent = \"0.1\"\n");

        let error = refusal(&text);

        assert!(
            matches!(&error, ManifestError::Shape(reason) if reason.contains("unknown field `api`")),
            "{error}"
        );
    }

    /// A manifest says nothing about contracts: an agent part alone is a
    /// whole plugin, whatever its `.wasm` exports besides.
    #[test]
    fn an_agent_part_alone_is_a_whole_plugin() {
        let manifest = Manifest::parse(OPENCODE_MANIFEST).expect("valid");

        assert_eq!(manifest.parts(), [PartRef::agent("opencode")]);
    }

    #[test]
    fn a_manifest_with_no_part_is_refused() {
        let text = r#"
            [plugin]
            id = "empty"
            name = "Empty"
            version = "0.1.0"
            wasm = "empty.wasm"
        "#;

        assert_eq!(refusal(text), ManifestError::NoParts);
    }

    #[test]
    fn two_parts_of_one_kind_with_one_id_are_refused() {
        let provider = OPENAI_MANIFEST
            .split("[[agents.provider]]")
            .nth(1)
            .expect("the provider half");
        let text = format!("{OPENAI_MANIFEST}\n[[agents.provider]]{provider}");

        assert!(matches!(
            refusal(&text),
            ManifestError::DuplicatePart { .. }
        ));
    }

    #[test]
    fn a_misspelt_field_is_refused() {
        let error =
            refusal(&edited(OPENAI_MANIFEST, "program = ", "progam = "));

        assert!(matches!(error, ManifestError::Shape(_)));
    }

    /// Spec 2026-11-23, Decision 10: accounts are no longer added by hand,
    /// so a provider part that offers it is refused as an unknown field.
    #[test]
    fn a_provider_that_offers_add_by_hand_is_refused() {
        let error = refusal(&edited(
            OPENAI_MANIFEST,
            "usage_page = ",
            "add_by_hand = true\nusage_page = ",
        ));

        assert!(matches!(error, ManifestError::Shape(_)), "{error:?}");
    }

    /// Issue 15: a subscription opens the usage page of its plan, a key
    /// or an organization the usage page of the provider's console.
    #[test]
    fn a_provider_may_name_the_usage_page_of_a_plan() {
        let with_plan = edited(
            OPENAI_MANIFEST,
            "usage_page = ",
            "plan_usage_page = \"https://chatgpt.com/codex/settings/usage\"\nusage_page = ",
        );

        let manifest = Manifest::parse(&with_plan).expect("valid");
        let without = Manifest::parse(OPENAI_MANIFEST).expect("valid");
        let error = refusal(&edited(
            &with_plan,
            "https://chatgpt.com/codex",
            "http://chatgpt.com/codex",
        ));

        assert_eq!(
            manifest.providers()[0].plan_usage_page(),
            Some("https://chatgpt.com/codex/settings/usage")
        );
        assert_eq!(without.providers()[0].plan_usage_page(), None);
        assert!(matches!(error, ManifestError::BadPart { .. }), "{error:?}");
    }

    /// Issue 06 of spec 2026-11-25-agents-review: a usage page opens on
    /// one click, so it is an `https` page with a host, read as the
    /// browser reads it.
    #[test]
    fn a_usage_page_that_is_no_https_page_with_a_host_is_refused() {
        for page in ["https://", "https://:443/usage", "file:///etc/passwd"] {
            let error = refusal(&edited(
                OPENAI_MANIFEST,
                "https://platform.openai.com/usage",
                page,
            ));

            assert!(
                matches!(&error, ManifestError::BadPart { reason, .. }
                    if reason.contains("not an https:// page")),
                "{page}: {error:?}"
            );
        }
    }

    /// Issue 06 of spec 2026-11-25-agents-review: "Open plugin repository"
    /// opens the repository on one click, so it is an `https` page with a
    /// host.
    #[test]
    fn a_repository_that_is_no_https_page_with_a_host_is_refused() {
        let bad = [
            "http://github.com/otty-shell/otty-plugin-openai",
            "file:///home/user/payload.desktop",
            "smb://server/share",
            "vscode://file/home/user/x",
            "-aCalculator",
            "https://",
        ];

        for repository in bad {
            let error = refusal(&edited(
                OPENAI_MANIFEST,
                "https://github.com/otty-shell/otty-plugin-openai",
                repository,
            ));

            assert_eq!(
                error,
                ManifestError::BadRepository(repository.to_string()),
                "{repository}"
            );
        }
    }

    #[test]
    fn a_plugin_may_name_no_repository() {
        let text = edited(
            OPENAI_MANIFEST,
            "repository = \"https://github.com/otty-shell/otty-plugin-openai\"\n",
            "",
        );

        let manifest = Manifest::parse(&text).expect("valid");

        assert_eq!(manifest.plugin().repository(), None);
    }

    /// Issue 23: a provider whose name in the LiteLLM price table is not
    /// its id gives that name.
    #[test]
    fn a_provider_may_name_the_name_the_price_table_knows_it_by() {
        let priced = edited(
            OPENAI_MANIFEST,
            "usage_page = ",
            "priced_as = \"example_ai\"\nusage_page = ",
        );

        let manifest = Manifest::parse(&priced).expect("valid");
        let without = Manifest::parse(OPENAI_MANIFEST).expect("valid");
        let error = refusal(&edited(&priced, "\"example_ai\"", "\" \""));

        assert_eq!(manifest.providers()[0].priced_as(), Some("example_ai"));
        assert_eq!(without.providers()[0].priced_as(), None);
        assert!(matches!(error, ManifestError::BadPart { .. }), "{error:?}");
    }

    #[test]
    fn a_provider_with_a_bad_host_is_refused() {
        let error = refusal(&edited(
            OPENAI_MANIFEST,
            r#""chatgpt.com"]"#,
            r#""https://chatgpt.com"]"#,
        ));

        assert!(matches!(error, ManifestError::BadHost { .. }));
    }

    /// Issue 32: OpenCode's installer puts the program in a folder the
    /// login shell may not have on its `PATH`.
    fn with_places_and_install(install: &str) -> String {
        edited(
            OPENCODE_MANIFEST,
            "program = \"opencode\"\n",
            &format!(
                "program = \"opencode\"\nprogram_places = \
                 [\"~/.opencode/bin/opencode\", \
                 \"{{XDG_DATA_HOME}}/opencode/bin/opencode\", \
                 \"/opt/opencode/bin/opencode\"]\n\n{install}\n"
            ),
        )
    }

    /// Issue 32: an agent part may name the places its official installer
    /// puts its program, from home, any variable or the root, and
    /// how to install it: a command, a page, or both.
    #[test]
    fn an_agent_part_may_name_the_places_and_the_install_of_its_program() {
        let text = with_places_and_install(
            "[agents.agent.install]\ncommand = [\"sh\", \"-c\", \"curl -fsSL \
             https://example.com/install | sh\"]\npage = \
             \"https://example.com/docs\"",
        );
        let page_only = with_places_and_install(
            "[agents.agent.install]\npage = \"https://example.com/docs\"",
        );

        let manifest = Manifest::parse(&text).expect("valid");
        let page_only = Manifest::parse(&page_only).expect("valid");
        let plain = Manifest::parse(OPENCODE_MANIFEST).expect("valid");

        let part = &manifest.agents()[0];
        let places: Vec<&str> = part
            .program_places()
            .iter()
            .map(ProgramPlace::as_str)
            .collect();
        assert_eq!(
            places,
            [
                "~/.opencode/bin/opencode",
                "{XDG_DATA_HOME}/opencode/bin/opencode",
                "/opt/opencode/bin/opencode"
            ]
        );
        let install = part.install().expect("an install");
        assert_eq!(
            install.command(),
            ["sh", "-c", "curl -fsSL https://example.com/install | sh"]
        );
        assert_eq!(install.page(), Some("https://example.com/docs"));
        let page_only = page_only.agents()[0].install().expect("an install");
        assert!(page_only.command().is_empty());
        assert_eq!(page_only.page(), Some("https://example.com/docs"));
        assert!(plain.agents()[0].program_places().is_empty());
        assert_eq!(plain.agents()[0].install(), None);
    }

    /// Issue 32: a program place is one file at a place OTTY can tell
    /// without asking the disk.
    #[test]
    fn a_program_place_that_is_not_one_plain_file_is_refused() {
        let bad = [
            (
                "~/.opencode/../bin/opencode",
                ProgramPlaceError::ParentFolder,
            ),
            ("bin/opencode", ProgramPlaceError::BadStart),
            ("~/.opencode/*/opencode", ProgramPlaceError::Pattern),
            ("{OPENCODE-HOME}/bin/opencode", ProgramPlaceError::BadStart),
            ("~/.opencode/bin/", ProgramPlaceError::NoFile),
        ];

        for (place, why) in bad {
            let text = edited(
                &with_places_and_install(""),
                "\"~/.opencode/bin/opencode\"",
                &format!("\"{place}\""),
            );

            let error = refusal(&text);

            assert_eq!(
                error,
                ManifestError::BadProgramPlace {
                    part: PartRef::agent("opencode"),
                    place: place.to_string(),
                    problem: why,
                },
                "{place}"
            );
        }
    }

    /// Issue 32: the install runs a program with its arguments in a tab
    /// the user sees, or opens an `https` page; it says at least one.
    #[test]
    fn an_install_with_no_way_or_a_bad_one_is_refused() {
        let bad_page =
            |page: &str| ProgramInstallError::BadPage(page.to_string());
        let bad = [
            ("[agents.agent.install]", ProgramInstallError::NoWay),
            (
                "[agents.agent.install]\ncommand = []",
                ProgramInstallError::NoWay,
            ),
            (
                "[agents.agent.install]\ncommand = [\"\"]",
                ProgramInstallError::EmptyProgram,
            ),
            (
                "[agents.agent.install]\npage = \"http://example.com/docs\"",
                bad_page("http://example.com/docs"),
            ),
            (
                "[agents.agent.install]\npage = \"https://\"",
                bad_page("https://"),
            ),
            (
                "[agents.agent.install]\npage = \"-aCalculator\"",
                bad_page("-aCalculator"),
            ),
        ];

        for (install, why) in bad {
            let error = refusal(&with_places_and_install(install));

            assert_eq!(
                error,
                ManifestError::BadInstall {
                    part: PartRef::agent("opencode"),
                    problem: why,
                },
                "{install}"
            );
        }

        let misspelt = refusal(&with_places_and_install(
            "[agents.agent.install]\npgae = \"https://example.com/docs\"",
        ));
        assert!(matches!(misspelt, ManifestError::Shape(_)), "{misspelt:?}");
    }
}
