//! The files of an installed plugin, read back at every load (issue 23
//! of spec 2026-11-25-agents-review): its manifest and its `.wasm` must be
//! the very files OTTY installed, by the SHA-256 it recorded in
//! `plugins.json` for the installed tag. Agents mode loads the plugin from
//! the bytes read here and Plugins mode lists the manifest read here, so
//! nothing reads a file again after its check.
//!
//! The permissions the user granted are recorded at the same moment as the
//! hashes, from the same manifest: a manifest that matches its hash asks
//! for exactly what was granted, so they need no comparison of their own.

use std::path::Path;

use otty_plugin_manifest::{Manifest, ManifestError};

use crate::error::InstallError;
use crate::package::{
    MANIFEST_FILE, MAX_MANIFEST_BYTES, MAX_WASM_BYTES, read_limited, sha256_hex,
};
use crate::plugins_file::InstalledPlugin;

/// The manifest and the bytes of the `.wasm` of an installed plugin, each
/// the file OTTY installed.
///
/// ```no_run
/// use std::path::Path;
///
/// use otty_plugin_releases::{InstalledFiles, InstalledPlugin};
///
/// fn load(folder: &Path, plugin: &InstalledPlugin) {
///     match InstalledFiles::read(folder, plugin) {
///         Ok(files) => println!("{}", files.manifest().plugin().name()),
///         Err(error) => println!("not loaded: {error}"),
///     }
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledFiles {
    manifest: Manifest,
    wasm: Vec<u8>,
}

impl InstalledFiles {
    /// The manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The manifest and the `.wasm` of `plugin` in `folder`, the folder
    /// of its installed version. Each file must have the SHA-256 recorded
    /// for the installed tag; a file that differs, or a tag with no hash
    /// recorded, is [`InstalledFilesError::Changed`]. Any refusal leaves a
    /// warning in the log that names the plugin and why, such as the file
    /// that differs.
    pub fn read(
        folder: &Path,
        plugin: &InstalledPlugin,
    ) -> Result<Self, InstalledFilesError> {
        let read = read_files(folder, plugin);

        if let Err(error) = &read {
            log::warn!("the plugin {} is not loaded: {error}", plugin.id());
        }
        read
    }

    /// The manifest and the bytes of the `.wasm`.
    pub fn into_parts(self) -> (Manifest, Vec<u8>) {
        (self.manifest, self.wasm)
    }
}

/// Why the files of an installed plugin were not read. The plugin is not
/// loaded and Plugins mode shows it broken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstalledFilesError {
    /// A file could not be read, as when the folder is gone.
    #[error("{reason}")]
    Unreadable {
        /// The file name.
        file: String,
        /// Why, in plain words.
        reason: String,
    },
    /// The manifest OTTY installed is not one this OTTY reads, such as
    /// "unknown field `api`".
    #[error("{0}")]
    Manifest(String),
    /// A file is not the one OTTY installed: it changed outside OTTY.
    #[error("The file `{file}` changed after OTTY installed it")]
    Changed {
        /// The file name.
        file: String,
    },
}

/// The manifest and the `.wasm` of `plugin` in `folder`, each checked
/// against its recorded hash before the manifest is parsed.
fn read_files(
    folder: &Path,
    plugin: &InstalledPlugin,
) -> Result<InstalledFiles, InstalledFilesError> {
    let manifest =
        read_checked(folder, plugin, MANIFEST_FILE, MAX_MANIFEST_BYTES)?;
    let wasm = read_checked(folder, plugin, plugin.wasm(), MAX_WASM_BYTES)?;

    let manifest = parse(&manifest)?;

    Ok(InstalledFiles { manifest, wasm })
}

/// The bytes of the file `name` of `plugin` in `folder`, at most `limit`,
/// when they have the SHA-256 recorded for the installed tag.
fn read_checked(
    folder: &Path,
    plugin: &InstalledPlugin,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, InstalledFilesError> {
    let read = read_limited(folder, name, limit);

    let changed = || InstalledFilesError::Changed {
        file: name.to_string(),
    };

    let bytes = match read {
        Ok(bytes) => bytes,
        // OTTY installs no file over its limit.
        Err(InstallError::TooLarge { .. }) => return Err(changed()),
        Err(error) => {
            return Err(InstalledFilesError::Unreadable {
                file: name.to_string(),
                reason: error.to_string(),
            });
        },
    };

    let recorded = plugin
        .hashes()
        .get(plugin.tag())
        .and_then(|hashes| hashes.get(name));
    if recorded != Some(&sha256_hex(&bytes)) {
        return Err(changed());
    }

    Ok(bytes)
}

/// The manifest in `bytes`, or the reason of the parser, such as "unknown
/// field `api`".
fn parse(bytes: &[u8]) -> Result<Manifest, InstalledFilesError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        InstalledFilesError::Manifest("it is not UTF-8 text".to_string())
    })?;

    Manifest::parse(text).map_err(|error| {
        InstalledFilesError::Manifest(match error {
            ManifestError::Shape(reason) => reason,
            other => other.to_string(),
        })
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::installer::Installer;
    use crate::package::MANIFEST_FILE;
    use crate::plugins_file::InstalledPlugin;
    use crate::testing::{
        FakeGithub, TempDir, example_files, example_wasm, rebuilt_wasm,
        test_installer, write_folder,
    };

    /// An installer in `data` with the example plugin installed from the
    /// local folder `local`, and the folder of its installed version.
    fn installed_example(
        data: &TempDir,
        local: &TempDir,
    ) -> (Installer, PathBuf) {
        write_folder(local.path(), &example_files("0.1.0"));
        let mut installer = test_installer(data.path(), &FakeGithub::new());
        let plan = installer.find_local(local.path()).expect("a plan");
        installer.install(&plan).expect("installed");

        let folder = installer.folder_of(record(&installer));
        (installer, folder)
    }

    fn record(installer: &Installer) -> &InstalledPlugin {
        installer.plugin("example").expect("installed")
    }

    fn change(file: &Path, bytes: &[u8]) {
        std::fs::write(file, bytes).expect("a changed file");
    }

    /// Issue 23 of spec 2026-11-25-agents-review: the files OTTY installed
    /// read back as they are: the manifest and the bytes of the `.wasm`.
    #[test]
    fn the_files_otty_installed_read() {
        let data = TempDir::new();
        let local = TempDir::new();
        let (installer, folder) = installed_example(&data, &local);

        let files =
            InstalledFiles::read(&folder, record(&installer)).expect("read");

        assert_eq!(files.manifest().plugin().id(), "example");
        let (_, wasm) = files.into_parts();
        assert_eq!(wasm, example_wasm());
    }

    /// Issue 23: a manifest changed after the install, as by a program
    /// that widens its permissions, is refused: the plugin is not loaded.
    #[test]
    fn a_changed_manifest_is_refused() {
        let data = TempDir::new();
        let local = TempDir::new();
        let (installer, folder) = installed_example(&data, &local);
        let manifest = folder.join(MANIFEST_FILE);
        let text = std::fs::read_to_string(&manifest).expect("the manifest");
        change(&manifest, format!("{text}\n# changed\n").as_bytes());

        let read = InstalledFiles::read(&folder, record(&installer));

        assert_eq!(
            read.err(),
            Some(InstalledFilesError::Changed {
                file: MANIFEST_FILE.to_string()
            })
        );
    }

    /// Issue 23: a `.wasm` changed after the install is refused.
    #[test]
    fn a_changed_wasm_is_refused() {
        let data = TempDir::new();
        let local = TempDir::new();
        let (installer, folder) = installed_example(&data, &local);
        change(&folder.join("example.wasm"), &rebuilt_wasm());

        let read = InstalledFiles::read(&folder, record(&installer));

        assert_eq!(
            read.err(),
            Some(InstalledFilesError::Changed {
                file: "example.wasm".to_string()
            })
        );
    }

    /// Issue 23: Reload of a local plugin records the hashes of the files
    /// it copied, so the rebuilt plugin reads after it.
    #[test]
    fn a_local_plugin_reads_after_reload() {
        let data = TempDir::new();
        let local = TempDir::new();
        let (mut installer, _) = installed_example(&data, &local);
        change(&local.path().join("example.wasm"), &rebuilt_wasm());

        installer.reload_local("example").expect("reloaded");
        let folder = installer.folder_of(record(&installer));
        let read = InstalledFiles::read(&folder, record(&installer));

        let (_, wasm) = read.expect("read").into_parts();
        assert_eq!(wasm, rebuilt_wasm());
    }

    /// Issue 23: a plugin with no hashes recorded for its installed tag is
    /// not trusted: its files count as changed.
    #[test]
    fn a_plugin_without_recorded_hashes_is_refused() {
        let data = TempDir::new();
        let local = TempDir::new();
        let (installer, folder) = installed_example(&data, &local);
        let mut plugin = record(&installer).clone();
        plugin.hashes.clear();

        let read = InstalledFiles::read(&folder, &plugin);

        assert_eq!(
            read.err(),
            Some(InstalledFilesError::Changed {
                file: MANIFEST_FILE.to_string()
            })
        );
    }

    /// A manifest OTTY recorded that this OTTY no longer reads, such as
    /// one with `[api]`, says why; a missing file says it can not be read.
    #[test]
    fn a_recorded_manifest_that_does_not_parse_says_why() {
        let data = TempDir::new();
        let local = TempDir::new();
        let (installer, folder) = installed_example(&data, &local);
        let manifest = folder.join(MANIFEST_FILE);
        let text = std::fs::read_to_string(&manifest).expect("the manifest");
        let old = format!("{text}\n[api]\nlanguage = \"0.1\"\n");
        change(&manifest, old.as_bytes());
        let mut plugin = record(&installer).clone();
        plugin.hashes.insert(
            plugin.tag.clone(),
            crate::package::hashes_of(&std::collections::BTreeMap::from([
                (MANIFEST_FILE.to_string(), old.into_bytes()),
                ("example.wasm".to_string(), example_wasm()),
            ])),
        );

        let unparsed = InstalledFiles::read(&folder, &plugin);
        let missing = InstalledFiles::read(&data.path().join("gone"), &plugin);

        assert!(
            matches!(&unparsed, Err(InstalledFilesError::Manifest(reason)) if reason.contains("unknown field `api`")),
            "{unparsed:?}"
        );
        assert!(
            matches!(&missing, Err(InstalledFilesError::Unreadable { file, .. }) if file == MANIFEST_FILE),
            "{missing:?}"
        );
    }

    /// The fixture of other crates records the hashes of a folder as an
    /// install of it does.
    #[test]
    fn the_fixture_of_a_folder_reads() {
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));

        let plugin = crate::fixtures::installed_in(local.path());

        assert!(InstalledFiles::read(local.path(), &plugin).is_ok());
    }
}
