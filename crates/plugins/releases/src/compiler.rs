//! The check and the compile of a plugin's `.wasm` against its manifest.
//! The app does it in the plugin process. Why it failed is a
//! [`CompilerError`], the reason as the engine or the process said it.

use std::path::Path;

use otty_plugin_manifest::Manifest;

/// Why the engine did not check and compile a plugin's `.wasm`, or did not
/// remove its compiled copy, as the engine or the plugin process said it.
/// The installer only shows the reason, so it keeps its text: the reason
/// crosses the plugin process.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{reason}")]
pub struct CompilerError {
    reason: String,
}

impl CompilerError {
    /// Why, in plain words.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// The error with the reason `reason`.
    ///
    /// ```
    /// use otty_plugin_releases::CompilerError;
    ///
    /// let error = CompilerError::new("the plugin process stopped");
    ///
    /// assert_eq!(error.to_string(), "the plugin process stopped");
    /// ```
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

/// Checks a plugin's `.wasm` and keeps its compiled copy in the cache.
///
/// It is a trait because the real one runs wasmtime's compiler, which
/// takes about a second per plugin: the install and update rules are
/// tested with a mock, and the real engine is tested once on the template
/// plugin.
#[cfg_attr(test, mockall::automock)]
pub trait PluginCompiler: Send {
    /// Checks that the component at `wasm` imports only what OTTY gives
    /// and exports the contracts of the manifest's parts, each in a
    /// version this OTTY knows, and compiles it into the cache.
    fn compile(
        &self,
        manifest: &Manifest,
        wasm: &Path,
    ) -> Result<(), CompilerError>;

    /// Removes the compiled copy of the `.wasm` whose SHA-256 is
    /// `wasm_sha256` from the cache.
    fn remove_compiled(&self, wasm_sha256: &str) -> Result<(), CompilerError>;
}
