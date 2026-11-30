//! The files of an installed plugin, read back at every load (issue 23
//! of spec 2026-11-25-agents-review): its manifest and its `.wasm` must be
//! the very files OTTY installed, by the SHA-256 it recorded with the
//! record of the plugin for the installed tag. Plugins mode lists the manifest
//! read here and hands it on to the load, which reads only the `.wasm`
//! again here; Agents mode loads the plugin from those bytes, so nothing
//! reads a file again after its check. The icons of the parts are read
//! here too, each checked the same way.

use std::path::Path;

use otty_plugin_manifest::{Manifest, ManifestError};
use otty_plugin_types::{
    InstallError, InstalledFilesError, InstalledPlugin, MAX_ICON_BYTES,
};

use crate::package::{
    MANIFEST_FILE, MAX_MANIFEST_BYTES, MAX_WASM_BYTES, read_limited, sha256_hex,
};

/// The manifest and the bytes of the `.wasm` of an installed plugin, each
/// the file OTTY installed.
///
/// ```no_run
/// use std::path::Path;
///
/// use otty_plugin_releases::InstalledFiles;
/// use otty_plugin_types::InstalledPlugin;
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

    /// The bytes of the `.wasm` of `plugin` in `folder` alone, checked as
    /// [`InstalledFiles::read`] checks them: for a load whose manifest was
    /// read and checked before, as Plugins mode lists it. A refusal leaves
    /// a warning in the log, as there.
    pub fn read_wasm(
        folder: &Path,
        plugin: &InstalledPlugin,
    ) -> Result<Vec<u8>, InstalledFilesError> {
        let read = read_checked(folder, plugin, plugin.wasm(), MAX_WASM_BYTES);

        if let Err(error) = &read {
            log::warn!("the plugin {} is not loaded: {error}", plugin.id());
        }
        read
    }

    /// The SVG of the icon `name` of `plugin` in `folder`, checked against
    /// its recorded hash as [`InstalledFiles::read`] checks the manifest,
    /// and at most the icon limit. A refusal leaves a warning in the log
    /// that names the plugin and the icon; the part shows no icon then.
    pub fn read_icon(
        folder: &Path,
        plugin: &InstalledPlugin,
        name: &str,
    ) -> Result<Vec<u8>, InstalledFilesError> {
        let read = read_checked(folder, plugin, name, MAX_ICON_BYTES);

        if let Err(error) = &read {
            log::warn!(
                "the icon {name} of the plugin {} is not shown: {error}",
                plugin.id()
            );
        }
        read
    }

    /// The manifest and the bytes of the `.wasm`.
    pub fn into_parts(self) -> (Manifest, Vec<u8>) {
        (self.manifest, self.wasm)
    }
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

/// The manifest in `bytes`, or why the parser refused it.
fn parse(bytes: &[u8]) -> Result<Manifest, InstalledFilesError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        InstalledFilesError::Manifest(ManifestError::Shape(
            "it is not UTF-8 text".to_string(),
        ))
    })?;

    Manifest::parse(text).map_err(InstalledFilesError::Manifest)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use otty_plugin_types::FileHashes;

    use super::*;
    use crate::installer::Installer;
    use crate::package::MANIFEST_FILE;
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
        let mut installer = test_installer(data, &FakeGithub::new());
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

    /// Issue 23: a manifest changed after the install, as by another
    /// program, is refused: the plugin is not loaded.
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
        let tag = plugin.tag().to_string();
        plugin.record_hashes(&tag, FileHashes::new());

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
        let tag = plugin.tag().to_string();
        plugin.record_hashes(
            &tag,
            crate::package::hashes_of(&std::collections::BTreeMap::from([
                (MANIFEST_FILE.to_string(), old.into_bytes()),
                ("example.wasm".to_string(), example_wasm()),
            ])),
        );

        let unparsed = InstalledFiles::read(&folder, &plugin);
        let missing = InstalledFiles::read(&data.path().join("gone"), &plugin);

        assert!(
            matches!(&unparsed, Err(error @ InstalledFilesError::Manifest(_)) if error.to_string().contains("unknown field `api`")),
            "{unparsed:?}"
        );
        assert!(
            matches!(&missing, Err(InstalledFilesError::Unreadable { file, .. }) if file == MANIFEST_FILE),
            "{missing:?}"
        );
    }

    /// Issue 08 of spec 2026-11-27-agents-review-followups: a load whose
    /// manifest was read and checked before reads only the `.wasm`, which
    /// must still be the file OTTY installed.
    #[test]
    fn the_wasm_alone_reads_when_it_is_the_file_otty_installed() {
        let data = TempDir::new();
        let local = TempDir::new();
        let (installer, folder) = installed_example(&data, &local);
        let manifest = folder.join(MANIFEST_FILE);
        let text = std::fs::read_to_string(&manifest).expect("the manifest");

        let before = InstalledFiles::read_wasm(&folder, record(&installer));
        change(&manifest, format!("{text}\n# changed\n").as_bytes());
        let manifest_changed =
            InstalledFiles::read_wasm(&folder, record(&installer));
        change(&folder.join("example.wasm"), &rebuilt_wasm());
        let wasm_changed =
            InstalledFiles::read_wasm(&folder, record(&installer));

        assert_eq!(before, Ok(example_wasm()));
        assert_eq!(manifest_changed, Ok(example_wasm()));
        assert_eq!(
            wasm_changed,
            Err(InstalledFilesError::Changed {
                file: "example.wasm".to_string()
            })
        );
    }

    /// An icon reads only while it is the file OTTY installed: one changed
    /// after the install, or grown over the icon limit, counts as changed.
    #[test]
    fn an_icon_reads_only_while_it_is_the_file_otty_installed() {
        let data = TempDir::new();
        let local = TempDir::new();
        let (installer, folder) = installed_example(&data, &local);
        let icon = folder.join("example-agent.svg");
        let installed_icon = std::fs::read(&icon).expect("the icon");
        let changed = || {
            Err(InstalledFilesError::Changed {
                file: "example-agent.svg".to_string(),
            })
        };

        let before = InstalledFiles::read_icon(
            &folder,
            record(&installer),
            "example-agent.svg",
        );
        change(&icon, b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
        let edited = InstalledFiles::read_icon(
            &folder,
            record(&installer),
            "example-agent.svg",
        );
        let too_large =
            vec![b' '; otty_plugin_types::MAX_ICON_BYTES as usize + 1];
        change(&icon, &too_large);
        let grown = InstalledFiles::read_icon(
            &folder,
            record(&installer),
            "example-agent.svg",
        );

        assert_eq!(before, Ok(installed_icon));
        assert_eq!(edited, changed());
        assert_eq!(grown, changed());
    }

    /// The fixture of other crates records the hashes of a folder as an
    /// install of it does, its icons too.
    #[test]
    fn the_fixture_of_a_folder_reads() {
        let local = TempDir::new();
        write_folder(local.path(), &example_files("0.1.0"));

        let plugin = crate::fixtures::installed_in(local.path());

        assert!(InstalledFiles::read(local.path(), &plugin).is_ok());
        assert!(
            InstalledFiles::read_icon(
                local.path(),
                &plugin,
                "example-cloud.svg"
            )
            .is_ok()
        );
    }
}
