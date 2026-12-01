//! The largest files of a plugin OTTY takes: the manifest, the `.wasm` and
//! each icon. The installer refuses a larger file, and the registry's tool
//! refuses to publish one, so a version the registry lists always installs.

/// The largest manifest, `otty-plugin.toml`, OTTY reads.
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

/// The largest `.wasm` OTTY installs.
pub const MAX_WASM_BYTES: u64 = 20 * 1024 * 1024;

/// The largest icon OTTY keeps.
pub const MAX_ICON_BYTES: u64 = 16 * 1024;
