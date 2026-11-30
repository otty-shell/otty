//! The check and the compile of a plugin's `.wasm` against its manifest.
//! The app does it in the plugin process. Why it failed, a
//! [`CompilerError`], is a plain value of `otty-plugin-types`.

use std::path::Path;

use otty_plugin_manifest::Manifest;
use otty_plugin_types::CompilerError;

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
