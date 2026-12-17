//! Helpers that the tests of several files share: made-up profiles,
//! accounts and sessions, and Agents mode with them read. The agents and
//! the registry of the tests and the times they use are here; each topic
//! has its own file.

mod accounts;
mod money;
mod profiles;
mod sessions;
mod view_models;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use iced::widget::svg;
use iced::{Point, Size};
use jiff::tz::TimeZone;
use otty_agents::{
    AgentEnv, AgentId, LogInWith, ProfileId, ProviderEntry, ProviderId,
    Registry,
};
use otty_app_domain::web_page::WebPage;
use otty_plugin_types::PluginPart;

pub(crate) use self::accounts::*;
pub(crate) use self::money::*;
pub(crate) use self::profiles::*;
pub(crate) use self::sessions::*;
pub(crate) use self::view_models::*;
use crate::model::EntryIcon;
use crate::state::AgentsState;
use crate::types::AgentList;
use crate::{AgentsCtx, AgentsIntent, AgentsOutcome};

/// The id of Claude Code.
pub(crate) fn claude_id() -> AgentId {
    AgentId::new("claude-code")
}

/// The id of Codex.
pub(crate) fn codex_id() -> AgentId {
    AgentId::new("codex")
}

/// The registry of the tests: the stand-ins of the agents of the official
/// plugins, and the provider parts of the official plugins.
pub(crate) fn registry() -> Arc<Registry> {
    Arc::new(test_registry())
}

/// The version of the agent the session files of the made-up profiles
/// name, so no read asks a program for it.
pub(crate) const SESSION_VERSION: &str = "1.0.0";

/// The real time on the computer's clock: the time the tests handle their
/// intents at, and the time of what they read "just now".
#[allow(
    clippy::disallowed_methods,
    reason = "the tests handle their intents at the real time, as the app does"
)]
pub(crate) fn real_now() -> SystemTime {
    SystemTime::now()
}

/// Reduce `intent` at [`real_now`], as Agents mode does, with
/// [`new_profile_id`] as the id of a profile it adds.
pub(crate) fn reduce(
    state: &mut AgentsState,
    intent: AgentsIntent,
) -> Vec<AgentsOutcome> {
    crate::reducer::reduce(state, intent, real_now(), new_profile_id())
}

/// The id the tests give a profile the Add profile dialog adds.
pub(crate) fn new_profile_id() -> ProfileId {
    ProfileId::new("new-profile")
}

/// The ctx of an intent handled at [`real_now`], with the pointer at the
/// top left corner of an empty main area, no pane of Terminal mode and no
/// shell told.
pub(crate) fn ctx() -> AgentsCtx<'static> {
    AgentsCtx {
        cursor: Point::ORIGIN,
        screen_size: Size::ZERO,
        has_local_pane: false,
        local_folder: None,
        shell: "",
        now: real_now(),
        new_profile_id: new_profile_id(),
    }
}

/// The time the tests look at the sessions from.
pub(crate) fn now() -> SystemTime {
    at(1_000_000)
}

/// The time `minutes` before [`now`].
pub(crate) fn minutes_ago(minutes: u64) -> SystemTime {
    now() - std::time::Duration::from_secs(minutes * 60)
}

/// The time `seconds` after 1970.
pub(crate) fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

/// Moscow: three hours east of UTC, with no summer time.
pub(crate) fn moscow() -> TimeZone {
    TimeZone::fixed(jiff::tz::offset(3))
}

/// Berlin: UTC+1 in winter and UTC+2 in summer, from the last Sunday of
/// March to the last Sunday of October. It is made from its POSIX rule, so
/// no test depends on the time zone files of the machine.
pub(crate) fn berlin() -> TimeZone {
    TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").expect("the rule of Berlin")
}

/// The agents of the tests: stand-ins for the agents of the official
/// plugins.
pub(crate) fn agents() -> AgentList {
    Arc::from(stand_in_agents())
}

/// No agents: no plugin with an agent part is installed, or every agent
/// part is off.
pub(crate) fn no_agents() -> AgentList {
    Arc::from(Vec::new())
}

/// [`agents`] as a list the registry is made from.
fn stand_in_agents() -> Vec<Box<dyn otty_agents::Agent>> {
    let home = env();

    vec![
        otty_agents::fixtures::claude_code_stand_in(home.home()),
        otty_agents::fixtures::codex_stand_in(home.home()),
    ]
}

/// [`registry`]: the entries of the stand-ins and the provider parts of
/// the Anthropic and OpenAI plugins and of two made-up plugins of a key
/// provider each, Tealcloud and Hopway.
fn test_registry() -> Registry {
    let entries = stand_in_agents()
        .iter()
        .map(|agent| agent.entry().clone())
        .collect();
    let agents = Registry::new(entries, Vec::new());
    let plugin_provider = |id: &str, name: &str, host: &str, page: &str| {
        let part = PluginPart::new(
            id,
            name,
            "0.1.0",
            format!("https://github.com/otty-shell/otty-plugin-{id}"),
            id,
        );

        ProviderEntry::new(ProviderId::new(id), name, part)
            .with_hosts([host])
            .with_usage_page(page)
    };

    let providers = vec![
        plugin_provider(
            "anthropic",
            "Anthropic",
            "anthropic.com",
            "https://console.anthropic.com/settings/usage",
        )
        .with_plan_usage_page("https://claude.ai/settings/usage")
        .with_log_in(LogInWith::new(claude_id(), "Claude Code")),
        plugin_provider(
            "openai",
            "OpenAI",
            "openai.com",
            "https://platform.openai.com/usage",
        )
        .with_plan_usage_page("https://chatgpt.com/codex/settings/usage")
        .with_log_in(LogInWith::new(codex_id(), "Codex")),
        plugin_provider(
            "tealcloud",
            "Tealcloud",
            "tealcloud.example",
            "https://platform.tealcloud.example/usage",
        ),
        plugin_provider(
            "hopway",
            "Hopway",
            "hopway.example",
            "https://hopway.example/activity",
        ),
    ];

    Registry::new(agents.agents().to_vec(), providers)
}

/// The environment of the tests: the home folder `/home/user`, no
/// variable of an agent.
pub(crate) fn env() -> AgentEnv {
    AgentEnv::new(PathBuf::from("/home/user"))
}

/// The page at `address`, an `https` page a plugin names.
pub(crate) fn web_page(address: &str) -> WebPage {
    WebPage::parse_plugin_page(address).expect("an https page")
}

/// The icon the built-in registry gives the agent `id`, such as `codex`.
pub(crate) fn agent_icon(id: &str) -> EntryIcon {
    let registry = registry();
    let entry = registry.agent(&AgentId::new(id));

    let icon = entry
        .and_then(|entry| entry.icon())
        .map(|icon| svg::Handle::from_memory(icon.to_vec()));

    EntryIcon::of(icon.as_ref(), id)
}

/// The icon the registry of the tests gives the provider `id`, such as
/// `openai`: a letter icon of its name for a provider a plugin serves.
pub(crate) fn provider_icon(id: &str) -> EntryIcon {
    let registry = registry();
    let entry = registry.provider(&ProviderId::new(id));
    let name = entry.map_or(id, |entry| entry.name());

    let icon = entry
        .and_then(|entry| entry.icon())
        .map(|icon| svg::Handle::from_memory(icon.to_vec()));

    EntryIcon::of(icon.as_ref(), name)
}

/// The registry of the tests without the Tealcloud entry, as when no
/// plugin serves Tealcloud.
pub(crate) fn registry_without_tealcloud() -> Arc<Registry> {
    Arc::new(test_registry().without_provider(&ProviderId::new("tealcloud")))
}

/// The registry of the tests without the Codex entry, as when the plugin
/// that serves Codex is broken.
pub(crate) fn registry_without_codex() -> Arc<Registry> {
    Arc::new(test_registry().without_agent(&codex_id()))
}

/// The registry of the tests with `entry`, the provider part of one more
/// plugin, after its own: two plugins then read what both serve (issues
/// 29 and 31).
pub(crate) fn registry_with(entry: ProviderEntry) -> Arc<Registry> {
    let registry = test_registry();
    let mut providers = registry.providers().to_vec();
    providers.push(entry);

    Arc::new(Registry::new(registry.agents().to_vec(), providers))
}

/// The registry of the tests whose Codex entry is what `change` makes
/// of it, such as one that says where its installer puts the program.
pub(crate) fn registry_with_codex(
    change: impl Fn(otty_agents::AgentEntry) -> otty_agents::AgentEntry,
) -> Arc<Registry> {
    let registry = test_registry();
    let agents = registry
        .agents()
        .iter()
        .map(|entry| match entry.id() == &codex_id() {
            true => change(entry.clone()),
            false => entry.clone(),
        })
        .collect();

    Arc::new(Registry::new(agents, registry.providers().to_vec()))
}
