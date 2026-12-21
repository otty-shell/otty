//! The tool of the OTTY plugin registry, the repository
//! `otty-shell/plugins` (ADR 0002, point 2; issue 03 of spec
//! 2026-11-27-plugins-on-trust), and the format of its catalog,
//! `registry.json`, which OTTY reads.
//!
//! An author lists a plugin in one [`Entry`], `plugins/<id>.toml`: its
//! repository and every allowed version with the commit it is built from.
//! A pull request is checked with [`check_change`], which gives the new
//! versions, and [`check_manifest`], which reads the manifest at a
//! version's commit with the rules of `otty-plugin-manifest`. After the
//! merge, [`unreleased`] names the versions to build, [`collect`] keeps
//! what OTTY installs from a build with `SHA256SUMS` and `CONTRACTS`, and
//! [`build_index`] makes the [`Registry`] from the author files and the
//! releases. [`lock_diff`] tells the reviewer which crates changed.
//!
//! It works on local files only: the workflows do every git, build and
//! GitHub step and call the binary of this crate.

mod change;
mod collect;
mod entry;
mod files;
mod index;
mod license;
mod lock_diff;
mod manifest_match;
mod registry;
mod release_files;
#[cfg(test)]
mod testing;
mod unreleased;

pub use crate::change::{ChangeError, check_change};
pub use crate::collect::{CollectError, collect};
pub use crate::entry::{Entry, EntryError, EntryVersion, read_entries};
pub use crate::files::FileError;
pub use crate::index::{
    BuiltIndex, IndexError, LeftOutRelease, build_index, write_index,
};
pub use crate::license::is_open_source_license;
pub use crate::lock_diff::{
    LockChange, LockDiffError, lock_diff, lock_diff_markdown,
};
pub use crate::manifest_match::{ManifestMatchError, check_manifest};
pub use crate::registry::{
    Registry, RegistryError, RegistryPlugin, RegistryVersion, release_tag,
};
pub use crate::release_files::{
    CONTRACTS_FILE, ReleaseFilesError, SHA256SUMS_FILE, sha256_hex,
};
pub use crate::unreleased::{Unreleased, UnreleasedError, unreleased};
