//! Test helpers of this crate: made-up values, a mock agent, a fresh temp
//! folder, and a made-up home folder with the example test plugin of
//! `otty-plugin-host` loaded for it, run by a plugin process on threads of
//! the test.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use jiff::tz::TimeZone;
use mockall::mock;
use otty_agents::{
    Account, AccountKind, AccountUsage, Agent, AgentCommand, AgentEntry,
    AgentId, AgentSession, ApiPrices, ConfigFolder, Dollars, FoundIn,
    LaunchError, LocalNow, Profile, ProfileStatus, ProjectStats, ProviderId,
    SessionId, SessionStats, SourceError, Spend, TokenPrices,
};
use otty_plugin_host::agents::provider::{
    AccountUsage as PartUsage, Credits as PartCredits,
    ExtraUsage as PartExtraUsage, LimitWindow as PartWindow,
};
use otty_plugin_manifest::{Environment, Manifest};
use otty_plugin_process::RunningPlugin;
use otty_plugin_process::fixtures::in_thread_process;
use otty_plugin_types::PluginPart;

use crate::provider::{MockProviderPartCalls, PluginProvider};

/// The "now" of the tests: 2026-11-16T10:00:00Z, in seconds since 1970.
pub(crate) const NOW: u64 = 1_794_823_200;

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

mock! {
    /// A mock agent.
    ///
    /// It is written with `mock!` instead of `automock` on the trait
    /// because `mockall` needs a named lifetime for the reference inside
    /// the `Option` of `launch`, and clippy rejects that lifetime on the
    /// trait itself.
    pub(crate) Agent {}

    impl Agent for Agent {
        fn entry(&self) -> &AgentEntry;
        fn config_folder(&self) -> ConfigFolder;
        fn writes_cost(&self) -> bool;
        fn default_config_dir(&self) -> Option<PathBuf>;
        fn detect(&self, profile: &Profile) -> ProfileStatus;
        fn version(&self, profile: &Profile) -> Option<String>;
        fn launch<'a>(
            &self,
            profile: &Profile,
            session: Option<&'a SessionId>,
        ) -> Result<AgentCommand, LaunchError>;
        fn sessions(
            &self,
            profile: &Profile,
        ) -> Result<Vec<AgentSession>, SourceError>;
        fn spend(
            &self,
            profile: &Profile,
            now: &LocalNow,
            prices: &Arc<ApiPrices>,
        ) -> Result<Spend, SourceError>;
        fn session_stats(
            &self,
            profile: &Profile,
            session: &SessionId,
            now: &LocalNow,
            prices: &Arc<ApiPrices>,
        ) -> Result<SessionStats, SourceError>;
        fn project_stats(
            &self,
            profile: &Profile,
            folder: &Path,
            prices: &Arc<ApiPrices>,
        ) -> Result<ProjectStats, SourceError>;
    }
}

/// A fresh folder under the system temp folder, removed on drop.
///
/// Tests write their made-up config folders here and never touch the real
/// ones in the home folder.
pub(crate) struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn new() -> Self {
        let number = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let name =
            format!("otty-agents-plugins-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);

        std::fs::create_dir_all(&path).expect("create test dir");

        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A made-up home folder with the files of the example plugin's agent,
/// `~/.example-agent`, and the example test plugin of `otty-plugin-host`,
/// a test plugin based on the plugin template (issue 03), loaded for it
/// from its built copy.
pub(crate) struct TemplateHome {
    home: TempDir,
    cache: TempDir,
}

impl TemplateHome {
    /// The home folder.
    pub(crate) fn home(&self) -> &Path {
        self.home.path()
    }

    /// The default config folder of the made-up agent.
    pub(crate) fn folder(&self) -> PathBuf {
        self.home().join(".example-agent")
    }

    /// A home whose made-up agent holds a key for `dev@example.com` and
    /// wrote its version 1.4.2, with no session yet.
    pub(crate) fn new() -> Self {
        let home = Self {
            home: TempDir::new(),
            cache: TempDir::new(),
        };

        write_file(
            &home.folder().join("auth.json"),
            r#"{"api_key": "ex-made-up-key-0001", "email": "dev@example.com"}"#,
        );
        write_file(
            &home.folder().join("state.json"),
            r#"{"last_version": "1.4.2"}"#,
        );
        home
    }

    /// The default profile of the made-up agent.
    pub(crate) fn profile(&self) -> Profile {
        let agent = AgentId::new("example-agent");

        Profile::default_for(agent, "Example Agent", self.folder())
    }

    /// Writes the session file `name` of `folder` in the home folder with
    /// `lines`, last changed `changed` seconds after the epoch.
    pub(crate) fn write_session(
        &self,
        folder: &str,
        name: &str,
        lines: &[String],
        changed: u64,
    ) {
        let path = self.home().join(folder).join("sessions").join(name);

        write_file(&path, &format!("{}\n", lines.join("\n")));
        set_file_time(&path, at(changed));
    }

    /// The example plugin, loaded by a plugin process of its own for this
    /// home.
    pub(crate) fn plugin(&self) -> Arc<RunningPlugin> {
        self.plugin_with_manifest(&example_manifest())
    }

    /// The example plugin with the manifest `text`, such as
    /// [`example_manifest`] with a `starts` rule changed, loaded by a
    /// plugin process of its own for this home.
    pub(crate) fn plugin_with_manifest(
        &self,
        text: &str,
    ) -> Arc<RunningPlugin> {
        self.plugin_with_vars(text, &[])
    }

    /// The example plugin with the manifest `text` and the variables
    /// `vars` set, loaded by a plugin process of its own for this home.
    pub(crate) fn plugin_with_vars(
        &self,
        text: &str,
        vars: &[(&str, &Path)],
    ) -> Arc<RunningPlugin> {
        let copy = example_copy();
        let manifest = Manifest::parse(text).expect("a valid manifest");
        let wasm = std::fs::read(copy.join("example.wasm")).expect("the .wasm");
        let process = in_thread_process(self.cache.path());

        let env = vars.iter().fold(
            Environment::new(self.home().to_path_buf()),
            |env, (name, value)| {
                env.with_var(name, &value.display().to_string())
            },
        );
        let plugin = process
            .load_wasm(manifest, wasm, &env)
            .expect("the example");
        Arc::new(plugin)
    }
}

/// The manifest of the example test plugin.
pub(crate) fn example_manifest() -> String {
    std::fs::read_to_string(example_copy().join("otty-plugin.toml"))
        .expect("the example's manifest")
}

/// `text` with the first `from` replaced by `to`; `from` must be there.
pub(crate) fn edited(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the text holds {from:?}");

    text.replacen(from, to, 1)
}

/// The part `part` of the made-up plugin `example`.
pub(crate) fn made_up_part(part: &str) -> PluginPart {
    PluginPart::new("example", "Example", "0.1.0", "", part)
}

/// The `meta` record of a session of the template's made-up agent in the
/// project `cwd`.
pub(crate) fn meta_line(cwd: &str) -> String {
    format!(
        r#"{{"type":"meta","version":"1.4.2","cwd":"{cwd}","title":"Made up"}}"#
    )
}

/// An `answer` record of the template's made-up agent with the id `id`,
/// written `seconds` after the epoch, with 100 input tokens and `output`
/// output tokens.
pub(crate) fn answer_line(id: &str, seconds: u64, output: u64) -> String {
    let at_ms = seconds * 1000;

    format!(
        r#"{{"type":"answer","id":"{id}","at_ms":{at_ms},"model":"example-large","tokens":{{"input":100,"cached":0,"output":{output}}}}}"#
    )
}

/// `amount` whole dollars.
pub(crate) fn dollars(amount: u64) -> Dollars {
    Dollars::from_micro_dollars(amount * 1_000_000)
}

/// Prices per million tokens of input, cached input, input written to the
/// cache and output, each in micro-dollars: `1_250_000` is $1.25.
pub(crate) fn token_prices(
    input: u64,
    cached: u64,
    cache_written: u64,
    output: u64,
) -> TokenPrices {
    TokenPrices {
        input: Dollars::from_micro_dollars(input),
        cached: Dollars::from_micro_dollars(cached),
        cache_written: Dollars::from_micro_dollars(cache_written),
        output: Dollars::from_micro_dollars(output),
    }
}

/// An empty price list: no answer whose cost the agent did not write gets
/// a price.
pub(crate) fn no_prices() -> Arc<ApiPrices> {
    Arc::new(ApiPrices::default())
}

/// Writes `content` to `path`, creating the folders on the way.
pub(crate) fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create test folders");
    }

    std::fs::write(path, content).expect("write test file");
}

/// Writes a made-up program to `path` that only ends, which its owner
/// may run, creating the folders on the way.
#[cfg(unix)]
pub(crate) fn write_program(path: &Path) {
    use std::os::unix::fs::PermissionsExt;

    write_file(path, "#!/bin/sh\nexit 0\n");
    let permissions = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(path, permissions).expect("make it a program");
}

/// The time `seconds` after the epoch.
pub(crate) fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

/// The "now" of the tests, [`NOW`], in UTC.
pub(crate) fn utc_now() -> LocalNow {
    LocalNow::new(at(NOW), TimeZone::UTC)
}

/// Sets the time the file at `path` last changed.
pub(crate) fn set_file_time(path: &Path, time: SystemTime) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(time))
        .expect("set the file time");
}

/// A made-up Anthropic Console organization with the id `id`, read by the
/// made-up plugin `example`, found in the Claude Code profile
/// `/home/user/.claude`.
pub(crate) fn organization(id: &str) -> Account {
    Account::new(
        "example",
        ProviderId::new("anthropic"),
        format!("org:{id}"),
        "dev@example.com",
        AccountKind::Organization,
        vec![FoundIn::profile(
            AgentId::new("claude-code"),
            PathBuf::from("/home/user/.claude"),
        )],
    )
}

/// A made-up ChatGPT login with the account id `id`, read by the made-up
/// plugin `example`, found in the Codex profile `/home/user/.codex`.
pub(crate) fn chatgpt_login(id: &str) -> Account {
    Account::new(
        "example",
        ProviderId::new("openai"),
        format!("chatgpt:{id}"),
        "you@example.com",
        AccountKind::Subscription,
        vec![FoundIn::profile(
            AgentId::new("codex"),
            PathBuf::from("/home/user/.codex"),
        )],
    )
}

/// Usage a provider part answered with nothing in it.
pub(crate) fn empty_usage() -> PartUsage {
    PartUsage {
        windows: Vec::new(),
        credits: None,
        extra_usage: None,
        left: None,
        key_limit: None,
        spent_this_month: None,
        plan: None,
        recorded_at_ms: None,
        missing: Vec::new(),
    }
}

/// The usage `answer` of a part as OTTY takes it for `account`.
pub(crate) fn read_as(
    account: &Account,
    answer: PartUsage,
) -> Result<AccountUsage, SourceError> {
    let mut calls = MockProviderPartCalls::new();
    calls
        .expect_read_usage()
        .returning(move |_, _, _, _| Ok(answer.clone().into()));
    let provider = PluginProvider::made_up("example-cloud", &["coder"], calls);

    provider.read(account, &[], true, &no_prices()).into_usage()
}

/// A window of every model of `minutes`, used `percent_used`.
pub(crate) fn part_window(minutes: u32, percent_used: f64) -> PartWindow {
    PartWindow {
        length_minutes: Some(minutes),
        model: None,
        percent_used,
        resets_at_ms: None,
        reset_text: None,
    }
}

/// Credits of a subscription with `left` left.
pub(crate) fn part_credits(left: f64) -> PartCredits {
    PartCredits {
        left: Some(left),
        used: None,
        pool: None,
        renews_at_ms: None,
        is_unlimited: false,
    }
}

/// Extra usage of a subscription with `used` spent.
pub(crate) fn part_extra_usage(used: f64) -> PartExtraUsage {
    PartExtraUsage {
        used: Some(used),
        monthly_limit: Some(50.0),
        currency: None,
    }
}

/// The built example test plugin of `otty-plugin-host`, as an installed
/// plugin folder holds it.
fn example_copy() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/host/tests/fixtures/example")
}
