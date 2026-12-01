//! The store: the one connection to `state.db` for the whole run, behind a
//! `Mutex`, and one read and one write for each group of tables.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use otty_agents::FetchedPrices;
use otty_app_agents::AgentsSetup;
use otty_app_domain::mode::Mode;
use otty_app_quick_launch::QuickLaunchFile;
use otty_app_settings::SettingsData;
use otty_plugin_types::{InstalledPlugin, KeptCatalog};
use rusqlite::{Connection, Transaction};
use rusqlite_migration::Migrations;

use crate::error::StateError;
use crate::export_file::ExportFile;
use crate::migrations::MIGRATIONS;
use crate::opening::{self, OpenNotice};
use crate::transfer::{self, Imported};
use crate::{
    agents_setup, app_values, backup, pinned_modes, plugins, prices,
    quick_launches, settings,
};

/// The name of the database file in the app's data folder.
pub const STATE_FILE: &str = "state.db";
/// The name of the copy of the database kept at each clean exit, next to
/// it.
#[cfg(test)]
const BACKUP_FILE: &str = "state.db.backup";

/// Everything OTTY remembers, in `state.db`. The binary opens it once at
/// start and hands it to the io crates; two writes queue on its lock
/// instead of racing for the file. It is used from background works and
/// at start, never from the window's thread while the window runs.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
///
/// use otty_app_state::Store;
///
/// let store = Store::open(Path::new("/home/user/.local/share/otty"))?;
///
/// if let Some(notice) = store.notice() {
///     eprintln!("{notice}");
/// }
/// # Ok::<(), otty_app_state::StateError>(())
/// ```
#[derive(Debug)]
pub struct Store {
    connection: Mutex<Connection>,
    /// The database file; `None` for a database in memory.
    file: Option<PathBuf>,
    is_read_only: bool,
    notice: Option<OpenNotice>,
    /// The lock that keeps a second OTTY on the same folder to reading,
    /// held for the life of the store; `None` when this one only reads.
    _lock: Option<File>,
}

impl Store {
    /// What the user is told about the open, if anything: the database was
    /// made by a newer OTTY or is open in another one, or a damaged one was
    /// moved aside.
    pub fn notice(&self) -> Option<&OpenNotice> {
        self.notice.as_ref()
    }

    /// Whether the database was made by a newer OTTY or is open in another
    /// one: this one only reads it, and every write fails with
    /// [`StateError::ReadOnly`].
    pub fn is_read_only(&self) -> bool {
        self.is_read_only
    }

    /// Open `state.db` in `data_dir`, making the folder and the database
    /// when they are missing and bringing the schema up to date. A file
    /// that is no SQLite database or is damaged is moved aside and a new
    /// one made; a database of a newer OTTY, or one another OTTY has open,
    /// is opened read-only. Each is told by [`Store::notice`].
    pub fn open(data_dir: &Path) -> Result<Self, StateError> {
        Self::open_with(data_dir, &MIGRATIONS)
    }

    /// A new empty database in memory, with the whole schema: what is
    /// written is read back until the store is dropped, and then it is
    /// gone. The binary runs on it when `state.db` can not be opened, and
    /// the tests of the app use it so that they touch no file.
    ///
    /// # Example
    ///
    /// ```
    /// use otty_app_state::Store;
    ///
    /// let store = Store::in_memory();
    ///
    /// assert_eq!(store.read_pinned_modes()?, None);
    /// # Ok::<(), otty_app_state::StateError>(())
    /// ```
    pub fn in_memory() -> Self {
        // Only a lack of memory fails it: the schema steps are checked by
        // a test on an empty database in memory.
        let opened = opening::open_in_memory(&MIGRATIONS)
            .expect("an empty state database in memory should open");

        Self {
            connection: Mutex::new(opened.connection),
            file: None,
            is_read_only: opened.is_read_only,
            notice: opened.notice,
            _lock: opened.lock,
        }
    }

    /// Keep a copy of the database next to it, `state.db.backup`, in
    /// place of the copy kept before, as the binary does at a clean exit:
    /// a database found damaged at a later open comes back from it. A copy
    /// that fails keeps the one before. A database this OTTY only reads, of
    /// a newer OTTY or open in another one, and one in memory get no copy. It takes a few
    /// milliseconds at the size of OTTY's state.
    pub fn keep_backup(&self) -> Result<(), StateError> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if self.is_read_only {
            return Ok(());
        }

        let connection = self.lock();
        backup::keep(&connection, file)
    }

    /// The saved settings, with `default_shell` for a setting that is
    /// missing. No saved setting at all is the first start: the defaults.
    pub fn read_settings(
        &self,
        default_shell: &str,
    ) -> Result<SettingsData, StateError> {
        self.read(|connection| settings::read(connection, default_shell))
    }

    /// Save `settings` in place of the saved ones.
    pub fn write_settings(
        &self,
        settings: &SettingsData,
    ) -> Result<(), StateError> {
        self.write(|transaction| settings::write(transaction, settings))
    }

    /// The saved tree of launches; an empty tree when none was saved.
    pub fn read_quick_launches(&self) -> Result<QuickLaunchFile, StateError> {
        self.read(quick_launches::read)
    }

    /// Save `launches` in place of the saved tree.
    pub fn write_quick_launches(
        &self,
        launches: &QuickLaunchFile,
    ) -> Result<(), StateError> {
        self.write(|transaction| quick_launches::write(transaction, launches))
    }

    /// The pinned modes in their order, or `None` when they were never
    /// saved: the first start, which pins the defaults. A mode this OTTY
    /// does not know is skipped.
    pub fn read_pinned_modes(&self) -> Result<Option<Vec<Mode>>, StateError> {
        self.read(pinned_modes::read)
    }

    /// Save `pinned` in their order in place of the saved ones.
    pub fn write_pinned_modes(
        &self,
        pinned: &[Mode],
    ) -> Result<(), StateError> {
        self.write(|transaction| pinned_modes::write(transaction, pinned))
    }

    /// The installed plugins, in the order they were installed.
    pub fn read_plugins(&self) -> Result<Vec<InstalledPlugin>, StateError> {
        self.read(plugins::read)
    }

    /// Save `installed` as the installed plugins. A plugin that is no
    /// longer among them is removed with everything kept for it: its
    /// parts, hashes, accounts, given keys, own logins and keyring
    /// consent.
    pub fn write_plugins(
        &self,
        installed: &[InstalledPlugin],
    ) -> Result<(), StateError> {
        self.write(|transaction| plugins::write(transaction, installed))
    }

    /// When the last daily update check of the plugins ran, in seconds
    /// since 1970, or `None` before the first one.
    pub fn read_last_update_check(&self) -> Result<Option<u64>, StateError> {
        self.read(|connection| {
            app_values::read(connection, app_values::LAST_UPDATE_CHECK)
        })
    }

    /// Remember that the daily update check of the plugins ran at
    /// `seconds` since 1970.
    pub fn write_last_update_check(
        &self,
        seconds: u64,
    ) -> Result<(), StateError> {
        self.write(|transaction| {
            app_values::write(
                transaction,
                app_values::LAST_UPDATE_CHECK,
                &seconds,
            )
        })
    }

    /// The last catalog of the plugin registry OTTY read, with when, or
    /// `None` before the first read.
    pub fn read_plugin_catalog(
        &self,
    ) -> Result<Option<KeptCatalog>, StateError> {
        self.read(|connection| {
            let text: Option<String> =
                app_values::read(connection, app_values::PLUGIN_CATALOG)?;
            let read_at: Option<u64> = app_values::read(
                connection,
                app_values::PLUGIN_CATALOG_READ_AT,
            )?;

            Ok(text
                .zip(read_at)
                .map(|(text, read_at)| KeptCatalog::new(&text, read_at)))
        })
    }

    /// Keep `catalog` as the last catalog of the plugin registry read, in
    /// place of the one kept before.
    pub fn write_plugin_catalog(
        &self,
        catalog: &KeptCatalog,
    ) -> Result<(), StateError> {
        self.write(|transaction| {
            app_values::write(
                transaction,
                app_values::PLUGIN_CATALOG,
                &catalog.text(),
            )?;
            app_values::write(
                transaction,
                app_values::PLUGIN_CATALOG_READ_AT,
                &catalog.read_at(),
            )
        })
    }

    /// What Agents mode keeps: the profiles, the accounts and the choices
    /// of the mode.
    pub fn read_agents_setup(&self) -> Result<AgentsSetup, StateError> {
        self.read(agents_setup::read)
    }

    /// Save `saved` in place of what Agents mode kept. The rows of a
    /// plugin that is not installed are skipped, so a removal that lands
    /// between a read and this write does not fail it.
    pub fn write_agents_setup(
        &self,
        saved: &AgentsSetup,
    ) -> Result<(), StateError> {
        self.write(|transaction| agents_setup::write(transaction, saved))
    }

    /// The kept list prices with the time they were fetched, or `None`
    /// before the first fetch.
    pub fn read_prices(&self) -> Result<Option<FetchedPrices>, StateError> {
        self.read(prices::read)
    }

    /// Keep `fetched` in place of the kept prices.
    pub fn write_prices(
        &self,
        fetched: &FetchedPrices,
    ) -> Result<(), StateError> {
        self.write(|transaction| prices::write(transaction, fetched))
    }

    /// What Export of the Settings dialog writes: the saved settings (the
    /// defaults with `default_shell` when none were saved), the tree of
    /// launches and the pinned modes, read together (issue 09 of spec
    /// 2026-11-27-plugins-on-trust). What belongs to this computer, such
    /// as plugins and profiles, is not in it.
    pub fn export(
        &self,
        default_shell: &str,
    ) -> Result<ExportFile, StateError> {
        self.read(|connection| {
            // One read transaction: a save of another OTTY between the
            // reads can not mix two states in the file.
            let reading = connection.unchecked_transaction()?;
            let file = transfer::export(&reading, default_shell)?;
            reading.finish()?;

            Ok(file)
        })
    }

    /// Import `file` in one transaction: `settings`, which the settings
    /// feature took from the file ([`SettingsData::imported`]), replace the
    /// saved ones, and the pinned modes of the file replace the saved ones
    /// when it has some. An import that fails halfway changes nothing. The
    /// saved launches stay: the answer carries the file's for quick launch,
    /// which adds them in a new folder "Imported" and saves its tree.
    pub fn import(
        &self,
        file: &ExportFile,
        settings: &SettingsData,
    ) -> Result<Imported, StateError> {
        self.write(|transaction| transfer::import(transaction, file, settings))
    }

    /// Open `state.db` in `data_dir` with the schema steps `migrations`.
    pub(crate) fn open_with(
        data_dir: &Path,
        migrations: &Migrations<'_>,
    ) -> Result<Self, StateError> {
        let file = data_dir.join(STATE_FILE);
        let opened = opening::open(&file, migrations)?;

        Ok(Self {
            connection: Mutex::new(opened.connection),
            file: Some(file),
            is_read_only: opened.is_read_only,
            notice: opened.notice,
            _lock: opened.lock,
        })
    }

    /// Run `read` on the connection.
    fn read<T>(
        &self,
        read: impl FnOnce(&Connection) -> Result<T, StateError>,
    ) -> Result<T, StateError> {
        let connection = self.lock();

        read(&connection)
    }

    /// Run `write` in one transaction: all of it is saved, or nothing.
    fn write<T>(
        &self,
        write: impl FnOnce(&Transaction<'_>) -> Result<T, StateError>,
    ) -> Result<T, StateError> {
        if self.is_read_only {
            return Err(StateError::ReadOnly);
        }

        let mut connection = self.lock();
        let transaction = connection.transaction()?;

        let written = write(&transaction)?;
        transaction.commit()?;

        Ok(written)
    }

    /// The connection. A work that panicked while holding it left no
    /// half-done write behind, because its transaction rolled back when it
    /// was dropped, so the connection is used on.
    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
impl Store {
    /// The connection, for the tests that check the rows themselves.
    pub(crate) fn connection(&self) -> MutexGuard<'_, Connection> {
        self.lock()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use otty_app_testing::temp_dir::TempDir;
    use rusqlite_migration::M;

    use super::*;
    use crate::testing::{
        json_of, launches_with, local_launch, ssh_launch, store_in,
    };

    /// The settings with `shell` as the terminal shell.
    fn settings_with(shell: &str) -> SettingsData {
        let mut settings = SettingsData::defaults("/bin/sh");
        settings.set_terminal_shell(String::from(shell));
        settings
    }

    /// The version SQLite keeps in the file at `path`.
    fn version_of(path: &Path) -> i64 {
        let connection = Connection::open(path).expect("the file opens");
        connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("the version is read")
    }

    /// A store in memory starts as the first start, and keeps what is
    /// written while it is open.
    #[test]
    fn a_store_in_memory_reads_back_what_was_written() {
        let store = Store::in_memory();

        let first = store
            .read_settings("/bin/sh")
            .expect("the settings are read");
        store
            .write_settings(&settings_with("/bin/zsh"))
            .expect("the settings are saved");
        let settings = store
            .read_settings("/bin/sh")
            .expect("the settings are read");

        assert_eq!(first, SettingsData::defaults("/bin/sh"));
        assert_eq!(settings.terminal_shell(), "/bin/zsh");
        assert!(store.notice().is_none());
        assert!(!store.is_read_only());
    }

    #[test]
    fn a_new_folder_gets_a_new_database_with_nothing_to_tell() {
        let folder = TempDir::new("state-new");
        let data_dir = folder.path().join("otty");

        let store = Store::open(&data_dir).expect("the store opens");

        assert!(data_dir.join(STATE_FILE).is_file());
        assert!(store.notice().is_none());
        assert!(!store.is_read_only());
        assert_eq!(version_of(&data_dir.join(STATE_FILE)), 1);
    }

    #[test]
    fn the_database_is_opened_in_wal_mode_with_foreign_keys_on() {
        let folder = TempDir::new("state-pragmas");
        let store = store_in(&folder);

        let connection = store.connection();
        let journal: String = connection
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("the journal mode is read");
        let foreign_keys: i64 = connection
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .expect("the foreign keys switch is read");

        assert_eq!(journal, "wal");
        assert_eq!(foreign_keys, 1);
    }

    #[test]
    fn what_was_saved_is_read_after_the_store_opens_again() {
        let folder = TempDir::new("state-reopen");
        store_in(&folder)
            .write_settings(&settings_with("/bin/zsh"))
            .expect("the settings are saved");

        let store = store_in(&folder);
        let settings = store
            .read_settings("/bin/sh")
            .expect("the settings are read");

        assert_eq!(settings.terminal_shell(), "/bin/zsh");
    }

    /// The last launch breaks a check of the schema, so the write stops
    /// halfway: the tree saved before stays whole.
    #[test]
    fn a_write_that_fails_halfway_changes_nothing() {
        let folder = TempDir::new("state-failed-write");
        let store = store_in(&folder);
        let saved = launches_with(vec![local_launch("List", "ls")]);
        store
            .write_quick_launches(&saved)
            .expect("the tree is saved");
        let broken = launches_with(vec![
            local_launch("Top", "top"),
            ssh_launch("Server", 0, None),
        ]);

        let failed = store.write_quick_launches(&broken);

        let read = store.read_quick_launches().expect("the tree is read");
        assert!(matches!(failed, Err(StateError::Sqlite(_))), "{failed:?}");
        assert_eq!(json_of(&read), json_of(&saved));
    }

    #[test]
    fn a_database_of_a_newer_otty_is_read_but_not_written() {
        let folder = TempDir::new("state-newer");
        let path = folder.path().join(STATE_FILE);
        store_in(&folder)
            .write_settings(&settings_with("/bin/zsh"))
            .expect("the settings are saved");
        Connection::open(&path)
            .and_then(|connection| {
                connection.pragma_update(None, "user_version", 7)
            })
            .expect("a newer OTTY moved the version on");
        let before = fs::read(&path).expect("the file is read");

        let store = store_in(&folder);
        let failed = store.write_settings(&settings_with("/bin/fish"));
        let settings = store
            .read_settings("/bin/sh")
            .expect("the settings are read");

        assert!(store.is_read_only());
        assert!(matches!(
            store.notice(),
            Some(OpenNotice::MadeByNewerOtty {
                version: 7,
                known: 1
            })
        ));
        assert!(matches!(failed, Err(StateError::ReadOnly)));
        assert_eq!(settings.terminal_shell(), "/bin/zsh");
        assert_eq!(fs::read(&path).expect("the file is read"), before);
        assert_eq!(version_of(&path), 7);
    }

    #[test]
    fn a_damaged_file_is_moved_aside_and_a_new_database_works() {
        let folder = TempDir::new("state-damaged");
        let path = folder.path().join(STATE_FILE);
        fs::write(&path, "this is no database, only some text ".repeat(50))
            .expect("the damaged file is written");

        let store = store_in(&folder);
        let saved = store.write_settings(&settings_with("/bin/zsh"));
        let settings = store
            .read_settings("/bin/sh")
            .expect("the settings are read");

        let Some(OpenNotice::MovedAside {
            broken, restored, ..
        }) = store.notice()
        else {
            panic!("the user should be told: {:?}", store.notice());
        };
        assert_eq!(*restored, None, "no copy was kept, so the data is new");
        let broken_name = broken
            .file_name()
            .and_then(|name| name.to_str())
            .expect("the moved file has a name");
        assert!(broken_name.starts_with("state.db.broken-"), "{broken_name}");
        assert!(
            fs::read_to_string(broken)
                .expect("the moved file is kept")
                .starts_with("this is no database")
        );
        assert!(saved.is_ok(), "{saved:?}");
        assert_eq!(settings.terminal_shell(), "/bin/zsh");
    }

    /// The shell saved in the database file at `path`.
    fn shell_in(path: &Path) -> String {
        Connection::open(path)
            .and_then(|connection| {
                connection.query_row(
                    "SELECT value FROM setting WHERE key = 'terminal.shell'",
                    [],
                    |row| row.get(0),
                )
            })
            .expect("the shell is read")
    }

    /// A clean exit keeps a copy of the database next to it, in place of
    /// the copy of the exit before.
    #[test]
    fn a_clean_exit_keeps_a_copy_in_place_of_the_last_one() {
        let folder = TempDir::new("state-backup");
        let backup = folder.path().join(BACKUP_FILE);
        let store = store_in(&folder);
        store
            .write_settings(&settings_with("/bin/zsh"))
            .expect("the settings are saved");

        store.keep_backup().expect("the first copy is kept");
        let first = shell_in(&backup);
        store
            .write_settings(&settings_with("/bin/fish"))
            .expect("the settings are saved");
        store.keep_backup().expect("the second copy is kept");

        assert_eq!(first, "\"/bin/zsh\"");
        assert_eq!(shell_in(&backup), "\"/bin/fish\"");
        assert!(!folder.path().join("state.db.backup.tmp").exists());
    }

    /// A copy that can not be made keeps the copy made before.
    #[test]
    fn a_failed_copy_keeps_the_last_one() {
        let folder = TempDir::new("state-backup-failed");
        let backup = folder.path().join(BACKUP_FILE);
        let store = store_in(&folder);
        store
            .write_settings(&settings_with("/bin/zsh"))
            .expect("the settings are saved");
        store.keep_backup().expect("the first copy is kept");
        store
            .write_settings(&settings_with("/bin/fish"))
            .expect("the settings are saved");
        // A folder stands where the copy is written first.
        fs::create_dir(folder.path().join("state.db.backup.tmp"))
            .expect("a folder in the way");

        let failed = store.keep_backup();

        assert!(failed.is_err(), "{failed:?}");
        assert_eq!(shell_in(&backup), "\"/bin/zsh\"");
    }

    /// No copy is kept of a database of a newer OTTY, which this one only
    /// reads, or of a database in memory.
    #[test]
    fn no_copy_is_kept_of_a_read_only_or_a_memory_database() {
        let folder = TempDir::new("state-backup-none");
        let path = folder.path().join(STATE_FILE);
        store_in(&folder);
        Connection::open(&path)
            .and_then(|connection| {
                connection.pragma_update(None, "user_version", 7)
            })
            .expect("a newer OTTY moved the version on");
        let read_only = store_in(&folder);

        let kept = (read_only.keep_backup(), Store::in_memory().keep_backup());

        assert!(read_only.is_read_only());
        assert!(matches!(kept, (Ok(()), Ok(()))), "{kept:?}");
        assert!(!folder.path().join(BACKUP_FILE).exists());
    }

    /// Review 6: a second OTTY on the same folder only reads the database,
    /// so its whole-group writes can not erase what the first one saved;
    /// once the first is closed, a new open writes again.
    #[test]
    fn a_second_open_of_the_same_folder_is_read_only_and_says_so() {
        let folder = TempDir::new("state-second-open");
        let first = store_in(&folder);
        first
            .write_settings(&settings_with("/bin/zsh"))
            .expect("the settings are saved");

        let second = store_in(&folder);
        let failed = second.write_settings(&settings_with("/bin/fish"));
        let settings = second
            .read_settings("/bin/sh")
            .expect("the settings are read");

        assert!(second.is_read_only());
        assert_eq!(second.notice(), Some(&OpenNotice::OpenInAnotherOtty));
        assert!(matches!(failed, Err(StateError::ReadOnly)), "{failed:?}");
        assert_eq!(settings.terminal_shell(), "/bin/zsh");
        assert!(!first.is_read_only());

        drop(second);
        drop(first);
        let again = store_in(&folder);
        let saved = again.write_settings(&settings_with("/bin/fish"));

        assert!(!again.is_read_only());
        assert!(again.notice().is_none());
        assert!(saved.is_ok(), "{saved:?}");
    }

    /// Review 6: the second OTTY on a folder keeps no copy at its exit, so
    /// it does not write over the copy of the first one.
    #[test]
    fn a_read_only_store_makes_no_backup() {
        let folder = TempDir::new("state-second-backup");
        let _first = store_in(&folder);
        let second = store_in(&folder);

        let kept = second.keep_backup();

        assert!(kept.is_ok(), "{kept:?}");
        assert!(!folder.path().join(BACKUP_FILE).exists());
    }

    /// A damaged database with a good copy of the last clean exit opens
    /// with the copy's rows, and the user is told the data came back from
    /// it.
    #[test]
    fn a_damaged_database_comes_back_from_a_good_copy() {
        let folder = TempDir::new("state-restore");
        let path = folder.path().join(STATE_FILE);
        let store = store_in(&folder);
        store
            .write_settings(&settings_with("/bin/zsh"))
            .expect("the settings are saved");
        store.keep_backup().expect("the copy is kept");
        drop(store);
        fs::write(&path, "this is no database, only some text ".repeat(50))
            .expect("the damaged file is written");

        let store = store_in(&folder);
        let settings = store
            .read_settings("/bin/sh")
            .expect("the settings are read");

        let made_at = fs::metadata(folder.path().join(BACKUP_FILE))
            .and_then(|metadata| metadata.modified())
            .expect("the copy is still there");
        assert!(matches!(
            store.notice(),
            Some(OpenNotice::MovedAside { restored: Some(at), .. }) if *at == made_at
        ));
        assert_eq!(settings.terminal_shell(), "/bin/zsh");
        assert!(!store.is_read_only());
    }

    /// A damaged database whose copy is damaged too gives a new empty
    /// database.
    #[test]
    fn a_damaged_database_with_a_damaged_copy_starts_empty() {
        let folder = TempDir::new("state-restore-damaged");
        let damaged = "this is no database, only some text ".repeat(50);
        fs::write(folder.path().join(STATE_FILE), &damaged)
            .expect("the damaged file is written");
        fs::write(folder.path().join(BACKUP_FILE), &damaged)
            .expect("the damaged copy is written");

        let store = store_in(&folder);
        let settings = store
            .read_settings("/bin/sh")
            .expect("the settings are read");

        assert!(matches!(
            store.notice(),
            Some(OpenNotice::MovedAside { restored: None, .. })
        ));
        assert_eq!(settings, SettingsData::defaults("/bin/sh"));
    }

    /// A later step runs on a database with rows: a copy of the database
    /// before the step is kept, and only the last copy.
    #[test]
    fn a_copy_is_kept_before_a_step_runs_on_a_database_with_data() {
        let folder = TempDir::new("state-copy");
        store_in(&folder)
            .write_settings(&settings_with("/bin/zsh"))
            .expect("the settings are saved");
        let older_copy = folder.path().join("state.db.before-v1");
        fs::write(&older_copy, "an older copy").expect("an older copy");
        let first = include_str!("migrations/0001_first.sql");
        let steps = [M::up(first), M::up("CREATE TABLE later (id INTEGER);")];

        let store =
            Store::open_with(folder.path(), &Migrations::from_slice(&steps))
                .expect("the store opens");

        let copy = folder.path().join("state.db.before-v2");
        let kept = Connection::open(&copy).expect("the copy opens");
        let shell: String = kept
            .query_row(
                "SELECT value FROM setting WHERE key = 'terminal.shell'",
                [],
                |row| row.get(0),
            )
            .expect("the copy keeps the rows");
        let later_tables: i64 = kept
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name = 'later'",
                [],
                |row| row.get(0),
            )
            .expect("the copy's tables are listed");
        assert_eq!(shell, "\"/bin/zsh\"");
        assert_eq!(later_tables, 0);
        assert!(!older_copy.exists());
        assert!(!folder.path().join("state.db.before-v2.tmp").exists());
        assert!(store.notice().is_none());
    }

    #[test]
    fn no_copy_is_kept_for_a_new_database() {
        let folder = TempDir::new("state-no-copy");

        store_in(&folder);

        let copies: Vec<_> = fs::read_dir(folder.path())
            .expect("the folder is listed")
            .filter_map(Result::ok)
            .filter(|entry| {
                entry.file_name().to_string_lossy().contains("before-v")
            })
            .collect();
        assert!(copies.is_empty(), "{copies:?}");
    }
}
