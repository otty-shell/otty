//! Why the plugin engine did not load or compile a plugin. The plugin host
//! makes it; it crosses the plugin process and reaches the installer as it
//! is (issue 17 of spec 2026-11-27-agents-review-followups).

use serde::{Deserialize, Serialize};

use crate::contract_error::ContractError;

/// Why a plugin was not loaded, in plain words. A reason of wasmtime or
/// the system is kept as its text.
#[derive(
    Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize,
)]
pub enum LoadError {
    /// The `.wasm` file could not be read.
    #[error("The plugin's .wasm can not be read: {0}")]
    Read(String),
    /// The `.wasm` is not a component wasmtime can compile.
    #[error("The plugin's .wasm is not a component OTTY can run: {0}")]
    Compile(String),
    /// The component imports what OTTY does not give, by name.
    #[error("The plugin uses what OTTY does not give: {}", .0.join(", "))]
    RefusedImports(Vec<String>),
    /// The contracts the component exports do not fit the manifest's
    /// parts, or one needs a newer OTTY.
    #[error("{0}")]
    Contracts(#[from] ContractError),
    /// An allowed import is not one this OTTY gives.
    #[error("The plugin needs what this OTTY does not give: {0}")]
    Link(String),
    /// The plugin's log could not be set up.
    #[error("The plugin's log could not be set up: {0}")]
    Log(String),
}
