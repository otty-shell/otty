//! The messages between OTTY and the plugin process. Both sides are one
//! build of one binary, so they are plain Rust types with `serde`, with no
//! schema of their own.
//!
//! OTTY sends a [`ToProcess`]: a request number and a [`Request`], such as
//! a call of the contract into one part ([`Request::Call`]). The process
//! sends [`FromProcess`]: the answer with the same number, and events,
//! such as a line of a plugin's log or a question about a price. The
//! fields are plain values with nothing to keep, so they are public.

use std::path::PathBuf;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use otty_plugin_host::agents::agent::{PlaceItem, Profile};
use otty_plugin_host::agents::prices::{ModelPrice, ProviderRef};
use otty_plugin_host::agents::provider::{Account, DayRange, LoginFolder};
use otty_plugin_host::{CallKind, Environment, LoadKind, PartRef};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The build of OTTY and of the plugin process, which must be the same:
/// the protocol version, bumped by hand with each change of these
/// messages, the version of this crate and the git commit it was built
/// from (`unknown` outside a git checkout). A process started from a
/// binary that was updated meanwhile is another build, and exits. It has
/// no time in it, so a build can be reproduced.
pub const BUILD_ID: &str = concat!(
    "protocol-2/",
    env!("CARGO_PKG_VERSION"),
    "/",
    env!("OTTY_PLUGIN_BUILD_COMMIT")
);

/// One message from OTTY: the request and its number, which the answer
/// carries back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToProcess {
    /// The request number, unique for the run of OTTY.
    pub id: u64,
    /// What OTTY asks.
    pub request: Request,
}

/// What OTTY asks the plugin process. A plugin is named by the number
/// OTTY gave it when it loaded it, so two loads of the same plugin, as
/// while the installed plugins change, never mix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Request {
    /// Sets the engine up; the first request of every process. It names
    /// OTTY's [`BUILD_ID`], which the process checks against its own.
    Start {
        /// How the engine is set up.
        setup: EngineSetup,
        /// OTTY's build.
        build: String,
    },
    /// The plugins, by id, that may read the keyring entries they
    /// declare.
    SetKeyringPlugins(Vec<String>),
    /// The language of OTTY's interface, such as `ru`.
    SetLanguage(String),
    /// Checks and compiles a plugin into the cache, as an install does:
    /// the manifest's text and the path of its `.wasm`.
    Compile {
        /// The text of `otty-plugin.toml`.
        manifest: String,
        /// The `.wasm` of the plugin.
        wasm: PathBuf,
    },
    /// Removes the compiled copy of a `.wasm` from the cache.
    RemoveCompiled {
        /// The SHA-256 of the `.wasm`, lowercase hex.
        wasm_sha256: String,
    },
    /// Loads a plugin under the number `plugin`.
    Load {
        /// The number OTTY names the plugin by from now on.
        plugin: u64,
        /// The text of `otty-plugin.toml`.
        manifest: String,
        /// The bytes of the `.wasm` OTTY checked against its hash.
        wasm: Bytes,
        /// The home folder and the variables the parts see.
        env: PluginEnv,
    },
    /// Forgets a plugin OTTY no longer uses.
    Unload {
        /// The plugin.
        plugin: u64,
    },
    /// OTTY found a program of the plugin at `path`, or the shell finds
    /// it by its name (`None`).
    SetProgramPath {
        /// The plugin.
        plugin: u64,
        /// The program's name.
        program: String,
        /// Where OTTY found it.
        path: Option<PathBuf>,
    },
    /// How OTTY starts the program `program` of the plugin.
    ProgramToStart {
        /// The plugin.
        plugin: u64,
        /// The program's name.
        program: String,
    },
    /// Checks a command a part returned against its `starts` rules.
    CheckStart {
        /// The plugin.
        plugin: u64,
        /// The part that returned it.
        part: PartRef,
        /// The program, by its name or full path.
        program: String,
        /// Its arguments.
        args: Vec<String>,
        /// The names of the variables it sets.
        vars: Vec<String>,
    },
    /// Whether a `read` mask of the part holds the whole folder.
    ReadsWholeFolder {
        /// The plugin.
        plugin: u64,
        /// The part.
        part: PartRef,
        /// The folder.
        folder: PathBuf,
    },
    /// The files of a glob the part may read, as `files.list` gives them.
    ListFiles {
        /// The plugin.
        plugin: u64,
        /// The part.
        part: PartRef,
        /// The glob.
        glob: String,
    },
    /// Tells the plugin the language changed to `tag`.
    LanguageChanged {
        /// The plugin.
        plugin: u64,
        /// The language, such as `ru`.
        tag: String,
    },
    /// One call of the contract into a part, in a batch of calls that
    /// share one instance of the plugin.
    Call {
        /// The batch.
        batch: BatchRef,
        /// The call.
        call: PartCall,
    },
    /// The batch `batch` made its last call.
    EndBatch {
        /// The batch's number.
        batch: u64,
    },
    /// The price the process asked with [`FromProcess::PriceAsked`].
    PriceAnswer {
        /// The question's number.
        ask: u64,
        /// The price; `None` when OTTY's list has none.
        price: Option<ModelPrice>,
    },
}

impl Request {
    /// The kind of the request, whose deadline OTTY watches it with: a
    /// call has the kind of its contract function; a load, a compile and
    /// a listing of files read as much as a reading call; the rest are
    /// quick.
    pub fn kind(&self) -> CallKind {
        match self {
            Request::Call { call, .. } => call.kind(),
            Request::Load { .. }
            | Request::Compile { .. }
            | Request::ListFiles { .. } => CallKind::Reading,
            _ => CallKind::Quick,
        }
    }

    /// The number of the plugin the request is for, if it is for one.
    pub fn plugin(&self) -> Option<u64> {
        match self {
            Request::Load { plugin, .. }
            | Request::Unload { plugin }
            | Request::SetProgramPath { plugin, .. }
            | Request::ProgramToStart { plugin, .. }
            | Request::CheckStart { plugin, .. }
            | Request::ReadsWholeFolder { plugin, .. }
            | Request::ListFiles { plugin, .. }
            | Request::LanguageChanged { plugin, .. } => Some(*plugin),
            Request::Call { batch, .. } => Some(batch.plugin),
            _ => None,
        }
    }
}

/// How the engine of the process is set up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineSetup {
    /// The folder the compiled plugins are kept in.
    pub compiled_folder: PathBuf,
    /// The user's login shell, which starts the plugins' programs.
    pub shell: String,
    /// The folder a program in a hidden terminal runs in.
    pub terminal_folder: PathBuf,
}

/// The batch of calls a call belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchRef {
    /// The batch's number; the first call of a number opens the batch.
    pub id: u64,
    /// The plugin.
    pub plugin: u64,
    /// The part the calls are for.
    pub part: PartRef,
    /// Whether the calls may start programs and hidden terminals.
    pub starts_programs: bool,
}

/// One call of a contract, by its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PartCall {
    /// A call of the agent contract.
    Agent(AgentCall),
    /// A call of the provider contract.
    Provider(ProviderCall),
}

impl PartCall {
    /// The kind of the call, which sets its deadline.
    pub fn kind(&self) -> CallKind {
        match self {
            PartCall::Agent(
                AgentCall::ReadSessions { .. } | AgentCall::ReadAnswers { .. },
            ) => CallKind::Reading,
            PartCall::Agent(_)
            | PartCall::Provider(ProviderCall::LogIn { .. }) => CallKind::Quick,
            PartCall::Provider(_) => CallKind::Numbers,
        }
    }
}

/// The calls of the agent contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AgentCall {
    /// `profiles`.
    Profiles,
    /// `detect`.
    Detect {
        /// The profile.
        profile: Profile,
    },
    /// `version`.
    Version {
        /// The profile.
        profile: Profile,
    },
    /// `session-places`.
    SessionPlaces {
        /// The profile.
        profile: Profile,
    },
    /// `read-sessions`.
    ReadSessions {
        /// The profile.
        profile: Profile,
        /// The file or database.
        item: PlaceItem,
    },
    /// `spend-places`.
    SpendPlaces {
        /// The profile.
        profile: Profile,
    },
    /// `read-answers`; the part asks OTTY its prices while it reads.
    ReadAnswers {
        /// The profile.
        profile: Profile,
        /// The file or database.
        item: PlaceItem,
    },
    /// `launch`.
    Launch {
        /// The profile.
        profile: Profile,
        /// The session to continue, if any.
        session: Option<String>,
    },
}

/// The calls of the provider contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ProviderCall {
    /// `accounts`.
    Accounts {
        /// The login folders.
        folders: Vec<LoginFolder>,
    },
    /// `numbers`; the part may ask OTTY its prices while it reads.
    Numbers {
        /// The account.
        account: Account,
        /// The keys the user gave, each with its slot.
        given: Vec<GivenKey>,
    },
    /// `read-bill`.
    ReadBill {
        /// The account.
        account: Account,
        /// The keys the user gave, each with its slot.
        given: Vec<GivenKey>,
        /// The days of the bill.
        days: DayRange,
    },
    /// `log-in`.
    LogIn {
        /// OTTY's own login folder.
        folder: String,
    },
}

/// A key the user gave in OTTY, with the slot of the need that asked for
/// it. The key goes to the plugin process, which gives the part only a
/// handle to it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GivenKey {
    /// The slot.
    pub slot: String,
    /// The key.
    pub key: String,
}

impl std::fmt::Debug for GivenKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GivenKey")
            .field("slot", &self.slot)
            .field("key", &"hidden")
            .finish()
    }
}

/// The home folder, the variables and OTTY's own folders the parts of a
/// plugin see, as [`Environment`] holds them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginEnv {
    /// The home folder.
    pub home: PathBuf,
    /// The variables that are set, by name.
    pub vars: Vec<(String, String)>,
    /// OTTY's own folders, which no part reaches.
    pub otty_folders: Vec<PathBuf>,
}

impl PluginEnv {
    /// The environment these values make.
    pub fn to_environment(&self) -> Environment {
        let env =
            self.vars.iter().fold(
                Environment::new(self.home.clone()),
                |env, (name, value)| env.with_var(name, value),
            );

        self.otty_folders
            .iter()
            .fold(env, |env, folder| env.with_otty_folder(folder.clone()))
    }

    /// The values of `env`.
    pub fn of(env: &Environment) -> Self {
        Self {
            home: env.home().to_path_buf(),
            vars: env
                .vars()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            otty_folders: env.otty_folders().to_vec(),
        }
    }
}

/// What the process answers a load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadAnswer {
    /// Whether the component was compiled now or read from the cache.
    pub load_kind: LoadKind,
    /// Whether the plugin exports the language receiver.
    pub has_language_receiver: bool,
}

/// Bytes, such as a `.wasm` or what a plugin wrote to its log, in base64
/// in the JSON.
#[derive(Clone, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl std::fmt::Debug for Bytes {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Bytes({} bytes)", self.0.len())
    }
}

impl Serialize for Bytes {
    fn serialize<S: Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;

        STANDARD
            .decode(text)
            .map(Bytes)
            .map_err(serde::de::Error::custom)
    }
}

/// One message from the plugin process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FromProcess {
    /// The process began the request `id`: took it off its loop, or
    /// started it on its thread. OTTY's deadline of the request runs from
    /// now.
    Began {
        /// The request number.
        id: u64,
    },
    /// OTTY is another build than the process, which exits with
    /// [`VERSION_MISMATCH_EXIT`](crate::VERSION_MISMATCH_EXIT).
    Mismatch {
        /// The build of the process.
        process_build: String,
    },
    /// The answer of the request `id`: the JSON of what the request gives,
    /// such as `Result<ProfileStatus, CallError>` for a `detect`.
    Answer {
        /// The request number.
        id: u64,
        /// The answer.
        value: serde_json::Value,
    },
    /// The request `id` could not be answered at all, such as a call of a
    /// plugin that is not loaded or one whose host operation panicked.
    Refused {
        /// The request number.
        id: u64,
        /// Why, in plain words.
        reason: String,
    },
    /// While the call `id` runs, its part asks OTTY the price of a model;
    /// OTTY answers with [`Request::PriceAnswer`].
    PriceAsked {
        /// The number of the running call.
        id: u64,
        /// The question's number.
        ask: u64,
        /// The model.
        model: String,
        /// Who served it.
        provider: Option<ProviderRef>,
    },
    /// A host operation of the call `id` is about to wait, at most
    /// `up_to`, such as a program run with its time limit: OTTY gives the
    /// call that much more time, before the wait begins.
    Waiting {
        /// The number of the running call.
        id: u64,
        /// The longest the operation may wait.
        up_to: Duration,
    },
    /// The plugin `plugin` wrote `bytes` to its log.
    Log {
        /// The plugin.
        plugin: u64,
        /// What it wrote.
        bytes: Bytes,
    },
}

#[cfg(test)]
mod tests {
    use otty_plugin_host::FileInfo;
    use otty_plugin_host::agents::agent::PlaceKind;

    use super::*;
    use crate::frame::{read_frame, write_frame};

    fn profile() -> Profile {
        Profile {
            agent: "example-agent".to_string(),
            folder: "/home/user/.example-agent".to_string(),
            is_default: true,
        }
    }

    /// Every request crosses the channel as it was sent, with its number.
    #[test]
    fn a_call_crosses_the_channel_unchanged() {
        let sent = ToProcess {
            id: 7,
            request: Request::Call {
                batch: BatchRef {
                    id: 3,
                    plugin: 1,
                    part: PartRef::agent("example-agent"),
                    starts_programs: false,
                },
                call: PartCall::Agent(AgentCall::ReadSessions {
                    profile: profile(),
                    item: PlaceItem {
                        file: FileInfo {
                            path: "/home/user/.example-agent/s1.jsonl".into(),
                            size: 12,
                            changed_ms: 1_000,
                        },
                        kind: PlaceKind::Files,
                    },
                }),
            },
        };
        let mut channel = Vec::new();

        write_frame(&mut channel, &sent).expect("written");
        let read: Option<ToProcess> =
            read_frame(&mut channel.as_slice()).expect("read");

        assert_eq!(read, Some(sent));
    }

    #[test]
    fn the_bytes_of_a_wasm_go_as_base64() {
        let wasm = Bytes(b"\0asm".to_vec());

        let json = serde_json::to_string(&wasm).expect("json");
        let back: Bytes = serde_json::from_str(&json).expect("bytes");

        assert_eq!(json, "\"AGFzbQ==\"");
        assert_eq!(back, wasm);
    }

    #[test]
    fn the_environment_of_the_parts_crosses_whole() {
        let env = Environment::new(PathBuf::from("/home/user"))
            .with_var("CODEX_HOME", "/data/codex")
            .with_otty_folder("/home/user/.config/otty");

        let crossed = PluginEnv::of(&env).to_environment();

        assert_eq!(crossed, env);
    }

    /// A given key never shows in the log.
    #[test]
    fn a_given_key_is_hidden_in_debug_output() {
        let given = GivenKey {
            slot: "admin".to_string(),
            key: "ex-made-up-key".to_string(),
        };

        assert!(!format!("{given:?}").contains("ex-made-up-key"));
    }

    #[test]
    fn a_reading_call_has_the_reading_deadline() {
        let read = Request::Call {
            batch: BatchRef {
                id: 1,
                plugin: 2,
                part: PartRef::agent("example-agent"),
                starts_programs: true,
            },
            call: PartCall::Agent(AgentCall::Detect { profile: profile() }),
        };
        let log_in = PartCall::Provider(ProviderCall::LogIn {
            folder: "/f".into(),
        });

        assert_eq!(read.kind(), CallKind::Quick);
        assert_eq!(read.plugin(), Some(2));
        assert_eq!(log_in.kind(), CallKind::Quick);
        assert_eq!(
            Request::SetLanguage("ru".to_string()).kind(),
            CallKind::Quick
        );
        assert_eq!(Request::SetLanguage("ru".to_string()).plugin(), None);
    }
}
