//! The file of Export and Import in the Settings dialog (issue 09 of spec
//! 2026-11-27-plugins-on-trust): one JSON file with the settings, the tree
//! of launches and the pinned modes, which the user can read, keep in
//! dotfiles and carry to another computer. What belongs to one computer
//! (plugins, profiles, accounts, given keys, own logins) is not in it.
//!
//! The file has a `version`: a later OTTY reads the files of an earlier
//! one, and this OTTY refuses a file of a later format.

use otty_app_domain::mode::Mode;
use otty_app_quick_launch::QuickLaunchFile;
use otty_app_settings::SettingsData;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::error::StateError;
use crate::pinned_modes;

/// The version of the format this OTTY writes and reads.
const FORMAT_VERSION: u32 = 1;

/// Only the version of a file, read before the rest, so that a file of a
/// later format is refused by its version and not by a field it changed.
#[derive(Deserialize)]
struct Versioned {
    version: u32,
}

/// The settings, the tree of launches and the pinned modes, as the export
/// file keeps them.
///
/// # Example
///
/// ```
/// use otty_app_state::{ExportFile, ExportFileError};
///
/// let newer = r#"{ "version": 2, "settings": {} }"#;
///
/// assert!(matches!(
///     ExportFile::from_json(newer),
///     Err(ExportFileError::NewerVersion(2))
/// ));
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportFile {
    version: u32,
    /// The settings' JSON, by section and field, as the settings feature
    /// writes it; [`SettingsData::imported`] reads it.
    #[serde(default)]
    settings: Value,
    #[serde(default)]
    quick_launches: QuickLaunchFile,
    /// The pinned modes by their stored names; absent when they were never
    /// saved, so an import keeps the pinned ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pinned_modes: Option<Vec<String>>,
}

impl ExportFile {
    /// The settings' JSON of the file, by section and field.
    pub fn settings(&self) -> &Value {
        &self.settings
    }

    /// The tree of launches of the file.
    pub fn quick_launches(&self) -> &QuickLaunchFile {
        &self.quick_launches
    }

    /// The pinned modes of the file in their order, a mode this OTTY does
    /// not know left out; `None` when the file has none.
    pub fn pinned_modes(&self) -> Option<Vec<Mode>> {
        let names = self.pinned_modes.as_ref()?;

        Some(pinned_modes::modes_of(names))
    }

    /// The file with `settings`, the tree `launches` and the pinned modes
    /// `pinned`, `None` when they were never saved.
    pub(crate) fn new(
        settings: &SettingsData,
        launches: QuickLaunchFile,
        pinned: Option<&[Mode]>,
    ) -> Result<Self, StateError> {
        let settings = serde_json::to_value(settings)?;
        let pinned_modes = pinned.map(|pinned| {
            pinned
                .iter()
                .map(|mode| mode.storage_name().to_string())
                .collect()
        });

        Ok(Self {
            version: FORMAT_VERSION,
            settings,
            quick_launches: launches,
            pinned_modes,
        })
    }

    /// Read the file from its `text`. A file of a later format is refused
    /// by its version; text that is no export file is refused with what
    /// the JSON reader said; a tree of launches with two of one name in
    /// one folder, or with a launch over SSH on port 0, which could never
    /// be saved, is refused by that name.
    pub fn from_json(text: &str) -> Result<Self, ExportFileError> {
        let versioned: Versioned =
            serde_json::from_str(text).map_err(|error| {
                ExportFileError::NotExportFile(format!("{error}"))
            })?;
        if versioned.version > FORMAT_VERSION {
            return Err(ExportFileError::NewerVersion(versioned.version));
        }

        let file: Self = serde_json::from_str(text).map_err(|error| {
            ExportFileError::NotExportFile(format!("{error}"))
        })?;
        if let Some(title) = file.quick_launches.clashing_title() {
            return Err(ExportFileError::ClashingTitle(title.to_string()));
        }
        if let Some(title) = file.quick_launches.launch_on_port_zero() {
            return Err(ExportFileError::PortZero(title.to_string()));
        }

        Ok(file)
    }

    /// The text of the file: JSON, indented so that a person can read it
    /// and keep it in dotfiles.
    pub fn to_json(&self) -> Result<String, StateError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// Why a file could not be read as an export file.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExportFileError {
    /// The file was written by a later OTTY in this version of the format,
    /// which this one does not read.
    #[error(
        "the file is in format {0}, made by a newer OTTY; this one reads format {FORMAT_VERSION}"
    )]
    NewerVersion(u32),
    /// The text is no export file, with what the JSON reader said.
    #[error("the file is no OTTY export file: {0}")]
    NotExportFile(String),
    /// Two launches or folders of one folder of the file have this name.
    #[error(
        "two launches or folders of one folder in the file are named {0:?}"
    )]
    ClashingTitle(String),
    /// The launch of this name connects over SSH on port 0, which is no
    /// port.
    #[error("the launch {0:?} in the file connects over SSH on port 0")]
    PortZero(String),
}

#[cfg(test)]
mod tests {
    use otty_app_theme::theme::BuiltinTheme;

    use super::*;
    use crate::testing::{
        folder, json_of, launches_with, local_launch, ssh_launch,
    };

    /// The settings of the tests: zsh and the light theme.
    fn settings() -> SettingsData {
        let mut settings = SettingsData::defaults("/bin/zsh");
        settings.set_theme(BuiltinTheme::OttyLight);

        settings
    }

    #[test]
    fn a_file_is_read_back_from_its_text() {
        let launches = launches_with(vec![local_launch("List", "ls")]);
        let pinned = [Mode::Plugins, Mode::Agents];
        let file =
            ExportFile::new(&settings(), launches.clone(), Some(&pinned))
                .expect("the file is made");

        let text = file.to_json().expect("the file turns into text");
        let read = ExportFile::from_json(&text).expect("the file is read");

        assert!(text.contains("\"version\": 1"));
        assert_eq!(
            SettingsData::from_json(read.settings(), "/bin/sh"),
            settings()
        );
        assert_eq!(json_of(read.quick_launches()), json_of(&launches));
        assert_eq!(read.pinned_modes(), Some(pinned.to_vec()));
    }

    /// Issue 09: a file of a newer format is refused, whatever it holds.
    #[test]
    fn a_file_of_a_newer_format_is_refused() {
        let text = r#"{ "version": 2, "settings": "something new" }"#;

        let read = ExportFile::from_json(text);

        assert!(matches!(read, Err(ExportFileError::NewerVersion(2))));
    }

    #[test]
    fn text_that_is_no_export_file_is_refused() {
        for text in ["not JSON", "{}", r#"{ "version": "one" }"#] {
            let read = ExportFile::from_json(text);

            assert!(
                matches!(read, Err(ExportFileError::NotExportFile(_))),
                "{text}: {read:?}"
            );
        }
    }

    /// Review 5: a file whose tree has two launches of one name in one
    /// folder, as after an edit by hand, could never be saved, so it is
    /// refused before anything of it is taken.
    #[test]
    fn a_file_with_two_launches_of_one_name_in_a_folder_is_refused() {
        let launches = launches_with(vec![
            local_launch("Twice", "ls"),
            local_launch("Twice", "top"),
        ]);
        let text = ExportFile::new(&settings(), launches, None)
            .expect("the file is made")
            .to_json()
            .expect("the file turns into text");

        let read = ExportFile::from_json(&text);

        assert_eq!(
            read.err(),
            Some(ExportFileError::ClashingTitle(String::from("Twice")))
        );
    }

    /// Review 8: state.db keeps SSH ports from 1 to 65535, so a file with
    /// a launch on port 0, as after an edit by hand, could never be saved
    /// and is refused before anything of it is taken.
    #[test]
    fn a_file_with_an_ssh_launch_on_port_zero_is_refused() {
        let launches = launches_with(vec![folder(
            "servers",
            false,
            vec![ssh_launch("router", 0, None)],
        )]);
        let text = ExportFile::new(&settings(), launches, None)
            .expect("the file is made")
            .to_json()
            .expect("the file turns into text");

        let read = ExportFile::from_json(&text);

        assert_eq!(
            read.err(),
            Some(ExportFileError::PortZero(String::from("router")))
        );
    }

    /// A file of a later OTTY of the same format may name a mode this one
    /// does not know: it is left out. A file with no pinned modes keeps
    /// the user's.
    #[test]
    fn an_unknown_mode_is_left_out_and_no_modes_is_none() {
        let with_unknown = r#"{
            "version": 1,
            "pinned_modes": ["weather", "agents"]
        }"#;
        let without = r#"{ "version": 1 }"#;

        let unknown = ExportFile::from_json(with_unknown)
            .expect("the file is read")
            .pinned_modes();
        let none = ExportFile::from_json(without)
            .expect("the file is read")
            .pinned_modes();

        assert_eq!(unknown, Some(vec![Mode::Agents]));
        assert_eq!(none, None);
    }
}
