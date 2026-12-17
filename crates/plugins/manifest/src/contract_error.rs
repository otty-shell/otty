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
    /// A contract is exported in a version this OTTY does not support and
    /// that is not newer than the one it does: one of the 0.x ids of the
    /// contracts before v1, an earlier alpha or beta, or an id that is no
    /// contract version at all. Releases before the first announced one
    /// keep no backward compatibility (ADR 0002, point 4).
    #[error(
        "The .wasm is built for the `{contract}` contract `{version}`, but \
         this OTTY supports `{contract}` {supported} only"
    )]
    UnsupportedVersion {
        /// The contract.
        contract: Contract,
        /// The version as the export name writes it, such as `0.1.0`, or
        /// its name, such as `v1alpha1`.
        version: String,
        /// The version this OTTY supports.
        supported: ContractVersion,
    },
    /// A contract is exported in a version after the one this OTTY
    /// supports.
    #[error("Needs a newer OTTY ({contract} contract {version})")]
    NeedsNewerOtty {
        /// The contract.
        contract: Contract,
        /// The exported version: its name, such as `v2`, or the id as the
        /// export name writes it when it is no contract version, such as
        /// `1.1.0`.
        version: String,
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
