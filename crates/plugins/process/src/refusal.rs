//! Why the plugin process did not do what OTTY asked. It crosses the
//! channel: as the reason of a refused request, and inside the answer of a
//! start, a load, a compile or the removal of a compiled copy. The errors
//! of the engine and of the manifest do not cross the channel, so their
//! text is kept as data.

use serde::{Deserialize, Serialize};

/// Why the plugin process did not do a request of OTTY's.
#[derive(
    Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize,
)]
pub enum Refusal {
    /// A request came before OTTY set the engine up.
    #[error("the plugin process has not set its engine up")]
    NoEngine,
    /// OTTY asked to set the engine up once more.
    #[error("the engine is set up already")]
    EngineSetUpAlready,
    /// The engine could not be set up, with the engine's reason.
    #[error("{0}")]
    EngineSetup(String),
    /// The process does not know the request.
    #[error("an unknown request")]
    UnknownRequest,
    /// No plugin is loaded under OTTY's number.
    #[error("the plugin {0} is not loaded")]
    NotLoaded(u64),
    /// The thread of the call's batch ended.
    #[error("the batch of calls stopped")]
    BatchStopped,
    /// The thread that loads the plugins ended.
    #[error("the loader of the plugins stopped")]
    LoaderStopped,
    /// No thread could start for the request, with the system's reason.
    #[error("no thread for the request: {0}")]
    NoThread(String),
    /// A host operation panicked, with the panic's message.
    #[error("a host operation panicked: {0}")]
    Panicked(String),
    /// The plugin's manifest was refused, with the manifest's reason.
    #[error("{0}")]
    Manifest(String),
    /// The engine did not load or compile the plugin, with its reason.
    #[error("{0}")]
    Load(String),
    /// The compiled copy of a `.wasm` was not removed from the cache, with
    /// the system's reason.
    #[error("{0}")]
    RemoveCompiled(String),
    /// What the request gives could not be put into JSON, with why.
    #[error("{0}")]
    NotJson(String),
    /// The answer, this many bytes of JSON, is too large for a frame.
    #[error("the answer of {0} bytes is too large")]
    TooLarge(usize),
    /// The answer could not be written as JSON, with why.
    #[error("the answer can not be written: {0}")]
    Unwritable(String),
}
