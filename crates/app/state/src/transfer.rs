//! Export and import of the settings, the tree of launches and the pinned
//! modes (issue 09 of spec 2026-11-27-plugins-on-trust): the three groups
//! read together into the export file, and an import written in one
//! transaction, so an import that fails halfway changes nothing.

use otty_app_domain::mode::Mode;
use otty_app_quick_launch::QuickLaunchFile;
use otty_app_settings::SettingsData;
use rusqlite::Connection;

use crate::error::StateError;
use crate::export_file::ExportFile;
use crate::{pinned_modes, quick_launches, settings};

/// What an import saved besides the settings, for the window to show: the
/// tree of launches with those of the file in a new folder, and the pinned
/// modes of the file, `None` when the file had none and the pinned ones
/// stayed.
///
/// # Example
///
/// ```
/// use otty_app_settings::SettingsData;
/// use otty_app_state::{ExportFile, Store};
///
/// let store = Store::in_memory();
/// let file = ExportFile::from_json(r#"{ "version": 1 }"#)?;
///
/// let imported = store.import(&file, &SettingsData::defaults("/bin/sh"))?;
///
/// assert_eq!(imported.launches().launch_count(), 0);
/// assert_eq!(imported.pinned(), None);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct Imported {
    launches: QuickLaunchFile,
    pinned: Option<Vec<Mode>>,
}

impl Imported {
    /// The tree of launches saved: the user's own with the file's in a new
    /// folder.
    pub fn launches(&self) -> &QuickLaunchFile {
        &self.launches
    }

    /// The pinned modes saved, `None` when the file had none.
    pub fn pinned(&self) -> Option<&[Mode]> {
        self.pinned.as_deref()
    }

    /// The tree of launches and the pinned modes saved.
    pub fn into_parts(self) -> (QuickLaunchFile, Option<Vec<Mode>>) {
        (self.launches, self.pinned)
    }
}

/// The export file of what is saved: the settings, the defaults with
/// `default_shell` when none were saved, the tree of launches and the
/// pinned modes, read in one go.
pub(crate) fn export(
    connection: &Connection,
    default_shell: &str,
) -> Result<ExportFile, StateError> {
    let (settings, _) = settings::read(connection, default_shell)?.into_parts();
    let launches = quick_launches::read(connection)?;
    let pinned = pinned_modes::read(connection)?;

    ExportFile::new(&settings, launches, pinned.as_deref())
}

/// Import `file` in the transaction `connection`: save `settings`, which
/// the settings feature took from the file, add the launches of the file in
/// a new folder of the saved tree, and save the file's pinned modes in
/// place of the saved ones when it has some.
pub(crate) fn import(
    connection: &Connection,
    file: &ExportFile,
    settings: &SettingsData,
) -> Result<Imported, StateError> {
    let launches =
        quick_launches::read(connection)?.with_imported(file.quick_launches());
    let pinned = file.pinned_modes();

    settings::write(connection, settings)?;
    quick_launches::write(connection, &launches)?;
    if let Some(pinned) = &pinned {
        pinned_modes::write(connection, pinned)?;
    }

    Ok(Imported { launches, pinned })
}

#[cfg(test)]
mod tests {
    use otty_app_quick_launch::QuickLaunchNode;
    use otty_app_testing::temp_dir::TempDir;
    use otty_app_theme::theme::BuiltinTheme;

    use super::*;
    use crate::store::Store;
    use crate::testing::{
        folder, json_of, launches_with, local_launch, ssh_launch, store_in,
    };

    const DEFAULT_SHELL: &str = "/bin/sh";

    /// A store with saved settings (zsh, the light theme), a tree and
    /// pinned modes.
    fn store_with_everything(folder_name: &TempDir) -> Store {
        let store = store_in(folder_name);
        let mut settings = SettingsData::defaults("/bin/zsh");
        settings.set_theme(BuiltinTheme::OttyLight);
        settings.set_terminal_editor(String::from("hx"));
        store
            .write_settings(&settings)
            .expect("the settings are saved");
        store
            .write_quick_launches(&launches_with(vec![
                local_launch("List", "ls"),
                folder("Servers", true, vec![ssh_launch("Box", 22, None)]),
            ]))
            .expect("the tree is saved");
        store
            .write_pinned_modes(&[Mode::Plugins, Mode::Containers])
            .expect("the modes are saved");

        store
    }

    /// The settings saved in `store`.
    fn saved_settings(store: &Store) -> SettingsData {
        store
            .read_settings(DEFAULT_SHELL)
            .expect("the settings are read")
            .into_parts()
            .0
    }

    /// Import `file` into `store` as the settings feature does, with every
    /// shell found.
    fn import_into(store: &Store, file: &ExportFile) -> Imported {
        let settings = saved_settings(store)
            .imported(file.settings(), |_| true)
            .into_parts()
            .0;

        store.import(file, &settings).expect("the file is imported")
    }

    /// Issue 09: an export imported into an empty database gives the same
    /// settings, the same tree under "Imported" and the same pinned modes.
    #[test]
    fn export_then_import_into_an_empty_database_gives_the_same_state() {
        let from = TempDir::new("state-export-from");
        let to = TempDir::new("state-export-to");
        let source = store_with_everything(&from);
        let target = store_in(&to);

        let file = source.export(DEFAULT_SHELL).expect("the file is made");
        let text = file.to_json().expect("the file turns into text");
        let read = ExportFile::from_json(&text).expect("the file is read");
        let imported = import_into(&target, &read);

        let tree = target.read_quick_launches().expect("the tree is read");
        let source_tree =
            source.read_quick_launches().expect("the tree is read");
        let [QuickLaunchNode::Folder(under_imported)] = tree.root().children()
        else {
            panic!("the import should be one folder: {:?}", json_of(&tree));
        };
        assert_eq!(under_imported.title(), "Imported");
        assert_eq!(
            serde_json::to_value(under_imported.children())
                .expect("the children turn into JSON"),
            serde_json::to_value(source_tree.root().children())
                .expect("the children turn into JSON")
        );
        assert_eq!(saved_settings(&target), saved_settings(&source));
        assert_eq!(
            target.read_pinned_modes().expect("the modes are read"),
            Some(vec![Mode::Plugins, Mode::Containers])
        );
        assert_eq!(json_of(imported.launches()), json_of(&tree));
        assert_eq!(
            imported.pinned(),
            Some([Mode::Plugins, Mode::Containers].as_slice())
        );
    }

    /// Issue 09: the launches go in "Imported", and a second import gets
    /// "Imported (2)"; the user's own launches stay.
    #[test]
    fn a_second_import_gets_a_folder_of_its_own() {
        let from = TempDir::new("state-import-twice-from");
        let to = TempDir::new("state-import-twice-to");
        let file = store_with_everything(&from)
            .export(DEFAULT_SHELL)
            .expect("the file is made");
        let target = store_in(&to);
        target
            .write_quick_launches(&launches_with(vec![local_launch(
                "Top", "top",
            )]))
            .expect("the tree is saved");

        let _ = import_into(&target, &file);
        let _ = import_into(&target, &file);

        let tree = target.read_quick_launches().expect("the tree is read");
        let titles: Vec<&str> = tree
            .root()
            .children()
            .iter()
            .map(|node| match node {
                QuickLaunchNode::Folder(folder) => folder.title(),
                QuickLaunchNode::Command(launch) => launch.title(),
            })
            .collect();
        assert_eq!(titles, ["Top", "Imported", "Imported (2)"]);
    }

    /// Issue 09: the file's tree breaks a check of the schema (two
    /// launches of one title in one folder), so the import stops after the
    /// settings were written: nothing of it is kept.
    #[test]
    fn an_import_that_fails_halfway_changes_nothing() {
        let to = TempDir::new("state-import-broken");
        let target = store_with_everything(&to);
        let settings_before = saved_settings(&target);
        let tree_before =
            json_of(&target.read_quick_launches().expect("the tree is read"));
        let mut new_settings = SettingsData::defaults("/bin/bash");
        new_settings.set_theme(BuiltinTheme::OttyDark);
        let broken = ExportFile::new(
            &new_settings,
            launches_with(vec![
                local_launch("Twice", "ls"),
                local_launch("Twice", "top"),
            ]),
            Some(&[Mode::Agents]),
        )
        .expect("the file is made");

        let failed = target.import(&broken, &new_settings);

        assert!(failed.is_err());
        assert_eq!(saved_settings(&target), settings_before);
        assert_eq!(
            json_of(&target.read_quick_launches().expect("the tree is read")),
            tree_before
        );
        assert_eq!(
            target.read_pinned_modes().expect("the modes are read"),
            Some(vec![Mode::Plugins, Mode::Containers])
        );
    }

    /// Pinned modes never saved are not in the file, and its import keeps
    /// the pinned ones.
    #[test]
    fn a_file_without_pinned_modes_keeps_the_pinned_ones() {
        let from = TempDir::new("state-export-no-modes");
        let to = TempDir::new("state-import-no-modes");
        let file = store_in(&from)
            .export(DEFAULT_SHELL)
            .expect("the file is made");
        let target = store_with_everything(&to);

        let imported = import_into(&target, &file);

        assert_eq!(file.pinned_modes(), None);
        assert_eq!(imported.pinned(), None);
        assert_eq!(
            target.read_pinned_modes().expect("the modes are read"),
            Some(vec![Mode::Plugins, Mode::Containers])
        );
    }
}
