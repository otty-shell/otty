//! Why the plugin process did not do what OTTY asked. It crosses the
//! channel: as the reason of a refused request, and inside the answer of a
//! start, a load, a compile or the removal of a compiled copy. The errors
//! of the engine, the loader and the manifest cross as values; a reason
//! of the system, such as an I/O error, can not cross as it is, so its
//! text is kept as data. The plugin process makes it; it lives here so the
//! installer reads it without the process (issue 17 of spec
//! 2026-11-27-agents-review-followups).

use otty_plugin_manifest::ManifestError;
use serde::{Deserialize, Serialize};

use crate::engine_error::EngineError;
use crate::load_error::LoadError;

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
    /// The engine could not be set up.
    #[error("{0}")]
    EngineSetup(EngineError),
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
    /// The plugin's manifest was refused.
    #[error("{0}")]
    Manifest(ManifestError),
    /// The engine did not load or compile the plugin.
    #[error("{0}")]
    Load(LoadError),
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

#[cfg(test)]
mod tests {
    use otty_plugin_manifest::{
        Contract, ContractVersion, PartRef, ProgramPlaceError,
    };

    use super::*;
    use crate::contract_error::ContractError;

    /// Issue 16 of spec 2026-11-27-agents-review-followups: the errors of
    /// the manifest, the loader and the engine cross the channel as
    /// values, and come back the same.
    #[test]
    fn the_typed_reasons_cross_the_channel_unchanged() {
        let reasons = [
            Refusal::EngineSetup(EngineError::Ticker("no thread".to_string())),
            Refusal::Manifest(ManifestError::BadProgramPlace {
                part: PartRef::agent("codex"),
                place: "../codex".to_string(),
                problem: ProgramPlaceError::ParentFolder,
            }),
            Refusal::Load(LoadError::Contracts(
                ContractError::NeedsNewerOtty {
                    contract: Contract::Provider,
                    version: ContractVersion::new(0, 2),
                },
            )),
            Refusal::Load(LoadError::RefusedImports(vec![
                "wasi:sockets/tcp".to_string(),
            ])),
        ];

        for reason in reasons {
            let json = serde_json::to_string(&reason).expect("json");
            let back: Refusal = serde_json::from_str(&json).expect("a refusal");

            assert_eq!(back, reason);
        }
    }

    #[test]
    fn a_typed_reason_reads_as_its_error() {
        let error = ManifestError::NoParts;

        assert_eq!(
            Refusal::Manifest(error.clone()).to_string(),
            error.to_string()
        );
    }
}
