//! `plugins.json`: what is installed, from where, with which file hashes,
//! and which parts are on (spec 2026-11-19-agent-plugins, "Install and
//! update flow", step 6). Each record is an `InstalledPlugin` of
//! `otty-plugin-types`. It is always written whole
//! through a temporary file, so a crash leaves the old file or the new
//! one, never half of one.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use otty_plugin_types::{DiskWork, InstallError, InstalledPlugin};
use serde::{Deserialize, Serialize};

/// The whole of `plugins.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PluginsFile {
    #[serde(default)]
    pub(crate) plugins: Vec<InstalledPlugin>,
    /// When the last daily update check ran, in seconds since 1970.
    #[serde(default)]
    pub(crate) last_update_check: Option<u64>,
}

impl PluginsFile {
    /// The file at `path`; an empty one when it does not exist yet.
    pub(crate) fn load(path: &Path) -> Result<Self, InstallError> {
        let text = match fs::read(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            },
            Err(error) => {
                return Err(InstallError::disk(
                    DiskWork::ReadPluginsFile,
                    &error,
                ));
            },
        };

        serde_json::from_slice(&text).map_err(|error| InstallError::Disk {
            doing: DiskWork::ReadPluginsFile,
            reason: error.to_string(),
        })
    }

    /// Writes the file whole to `path`: first to a temporary file next to
    /// it, flushed to the disk, then renamed over the old one.
    pub(crate) fn save(&self, path: &Path) -> Result<(), InstallError> {
        let text = serde_json::to_vec_pretty(self).map_err(|error| {
            InstallError::Disk {
                doing: DiskWork::WritePluginsFile,
                reason: error.to_string(),
            }
        })?;
        let disk = |error: std::io::Error| {
            InstallError::disk(DiskWork::WritePluginsFile, &error)
        };

        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(disk)?;
        }
        let temporary = temporary_path(path);
        let mut file = fs::File::create(&temporary).map_err(disk)?;
        file.write_all(&text).map_err(disk)?;
        file.sync_all().map_err(disk)?;
        drop(file);

        fs::rename(&temporary, path).map_err(disk)?;
        if let Some(folder) = path.parent()
            && let Ok(folder) = fs::File::open(folder)
        {
            let _ = folder.sync_all();
        }

        Ok(())
    }

    /// The installed plugin `id`.
    pub(crate) fn plugin(&self, id: &str) -> Option<&InstalledPlugin> {
        self.plugins.iter().find(|plugin| plugin.id() == id)
    }

    /// The installed plugin `id`, to change.
    pub(crate) fn plugin_mut(
        &mut self,
        id: &str,
    ) -> Option<&mut InstalledPlugin> {
        self.plugins.iter_mut().find(|plugin| plugin.id() == id)
    }
}

/// The temporary file `plugins.json` is written to before the rename.
fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");

    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use otty_plugin_types::fixtures::{example_manifest, installed};
    use otty_plugin_types::{FileHashes, Source};

    use super::*;
    use crate::testing::TempDir;

    fn one_plugin() -> PluginsFile {
        let source = Source::Release {
            url: "https://github.com/someone/example".to_string(),
        };
        let mut plugin = installed(&example_manifest("1.0.0"), source);
        let tag = plugin.tag().to_string();
        let wasm = plugin.wasm().to_string();
        plugin.record_hashes(&tag, FileHashes::from([(wasm, "ab".repeat(32))]));

        PluginsFile {
            plugins: vec![plugin],
            last_update_check: Some(1_763_600_000),
        }
    }

    #[test]
    fn the_file_reads_back_what_was_written() {
        let folder = TempDir::new();
        let path = folder.path().join("config/plugins.json");

        one_plugin().save(&path).expect("saved");
        let read = PluginsFile::load(&path).expect("read");

        assert_eq!(read, one_plugin());
        assert_eq!(
            read.plugins[0].wasm_sha256(),
            Some("ab".repeat(32).as_str())
        );
    }

    #[test]
    fn a_missing_file_is_an_empty_one() {
        let folder = TempDir::new();

        let read = PluginsFile::load(&folder.path().join("plugins.json"));

        assert_eq!(read, Ok(PluginsFile::default()));
    }

    #[test]
    fn the_file_survives_a_crash_mid_write() {
        let folder = TempDir::new();
        let path = folder.path().join("plugins.json");
        one_plugin().save(&path).expect("saved");

        // A crash while writing leaves a half-written temporary file next
        // to the old one; the old one is still whole.
        fs::write(temporary_path(&path), b"{\"plugins\": [{\"id\": \"exa")
            .expect("half a file");
        let after_crash = PluginsFile::load(&path).expect("read");
        // The next write replaces the half-written file.
        PluginsFile::default().save(&path).expect("saved again");

        assert_eq!(after_crash, one_plugin());
        assert_eq!(PluginsFile::load(&path), Ok(PluginsFile::default()));
        assert!(!temporary_path(&path).exists());
    }

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let folder = TempDir::new();
        let path = folder.path().join("plugins.json");
        one_plugin().save(&path).expect("saved");
        fs::create_dir(temporary_path(&path)).expect("a folder in the way");

        let failed = PluginsFile::default().save(&path);

        assert!(matches!(failed, Err(InstallError::Disk { .. })));
        assert_eq!(PluginsFile::load(&path), Ok(one_plugin()));
    }
}
