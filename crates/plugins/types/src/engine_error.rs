//! Why the plugin engine could not be set up. The plugin host makes it;
//! it crosses the plugin process as it is (issue 17 of spec
//! 2026-11-27-agents-review-followups).

use serde::{Deserialize, Serialize};

/// Why the engine could not be set up. A reason of wasmtime or the system
/// is kept as its text.
#[derive(
    Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize,
)]
pub enum EngineError {
    /// wasmtime refused the settings, or WASI could not be linked.
    #[error("The plugin engine could not be set up: {0}")]
    Setup(String),
    /// The ticker thread could not start.
    #[error("The plugin engine's clock could not start: {0}")]
    Ticker(String),
}
