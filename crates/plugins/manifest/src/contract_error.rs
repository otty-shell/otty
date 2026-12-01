//! Why the contracts a plugin's `.wasm` exports are refused. The host and
//! the installer read them from the `.wasm`; the value crosses the plugin
//! process as it is (issue 17 of spec
//! 2026-11-27-agents-review-followups), and the installer tells "Needs a
//! newer OTTY" from it.

use serde::{Deserialize, Serialize};

use crate::contract::{Contract, ContractVersion};
use crate::part::{PartKind, PartRef};

/// Why the contracts a plugin's `.wasm` exports are refused, in plain
/// words for Plugins mode.
#[derive(
    Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize,
)]
pub enum ContractError {
    /// The bytes are not a component, with the parser's reason.
    #[error("The plugin's .wasm can not be read as a component: {0}")]
    Unreadable(String),
    /// One contract is exported in two versions.
    #[error("The .wasm exports the `{0}` contract twice")]
    ExportedTwice(Contract),
    /// A contract is exported with a version that is not semver.
    #[error(
        "The .wasm exports the `{contract}` contract as `{version}`, which \
         is not a version such as 0.1.0"
    )]
    BadExportVersion {
        /// The contract.
        contract: Contract,
        /// The version as the export name writes it.
        version: String,
    },
    /// A contract is exported in a version this OTTY does not know.
    #[error("Needs a newer OTTY ({contract} contract {version})")]
    NeedsNewerOtty {
        /// The contract.
        contract: Contract,
        /// The exported version, without its patch.
        version: ContractVersion,
    },
    /// A part's contract is not exported.
    #[error(
        "The {0} needs the `{key}` contract, but the .wasm does not export it",
        key = .0.kind().key()
    )]
    PartWithoutContract(PartRef),
    /// A contract of a kind of part is exported, but no part of that kind
    /// is declared.
    #[error(
        "The .wasm exports the `{key}` contract, but the plugin has no {0} part",
        key = .0.key()
    )]
    ContractWithoutPart(PartKind),
}
