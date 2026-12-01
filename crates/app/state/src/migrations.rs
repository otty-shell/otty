//! The schema steps of `state.db`, kept by `rusqlite_migration` in
//! `PRAGMA user_version`, and the copy kept before a step runs on a
//! database with data.
//!
//! Steps are only added: a step that has landed on the branch is never
//! edited, or a database made with it no longer matches the code. Every new
//! step comes with a test of its own: a database at the version before it,
//! with rows, keeps those rows after the step.
//!
//! The steps run before the store turns foreign keys on, so a step that
//! makes a table anew, copies the rows and drops the old one (SQLite's way
//! for a change of a type, a key or a check) does not cascade; such a step
//! asks for `PRAGMA foreign_key_check` after it with
//! [`M::foreign_key_check`].

use std::fs;
use std::path::Path;

use rusqlite::Connection;
use rusqlite_migration::{M, MigrationDefinitionError, Migrations};

use crate::backup;
use crate::error::StateError;
use crate::opening::with_suffix;

/// The schema steps, in order. The version of a database is the number of
/// steps that ran on it. A `static`, not a `const` as in the crate's
/// documentation: a step can hold a hook, which a `const` can not drop.
static STEPS: [M<'static>; 1] =
    [M::up(include_str!("migrations/0001_first.sql"))];

/// The schema steps as `rusqlite_migration` runs them.
pub(crate) static MIGRATIONS: Migrations<'static> =
    Migrations::from_slice(&STEPS);

/// How the steps ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Steps {
    /// The schema is up to date.
    Done,
    /// The database is past the last step this OTTY knows, at `version`;
    /// nothing was run or written.
    TooNew {
        /// The schema version of the database.
        version: usize,
        /// The last schema version this OTTY knows.
        known: usize,
    },
}

/// Run the missing steps of `migrations` on `connection` to the database
/// `file`, whose schema version is `version`. Before a step runs on a
/// database that has a schema, a copy of it is kept next to it.
pub(crate) fn run_steps(
    connection: &mut Connection,
    file: &Path,
    version: usize,
    migrations: &Migrations<'_>,
) -> Result<Steps, StateError> {
    let pending = migrations.pending_migrations(connection)?;
    let known = version.saturating_add_signed(pending as isize);

    if pending > 0 && version > 0 {
        keep_copy(connection, file, known)?;
    }

    match migrations.to_latest(connection) {
        // What rusqlite_migration gives for a version past the last step,
        // before it runs or writes anything.
        Err(rusqlite_migration::Error::MigrationDefinition(
            MigrationDefinitionError::DatabaseTooFarAhead,
        )) => Ok(Steps::TooNew { version, known }),
        ran => {
            ran?;
            Ok(Steps::Done)
        },
    }
}

/// Keep a copy of the database before the steps up to `target` run, as
/// `<file>.before-v<target>`, in place of the copies kept before.
fn keep_copy(
    connection: &Connection,
    file: &Path,
    target: usize,
) -> Result<(), StateError> {
    let prefix = with_suffix(file, ".before-v");
    let copy = with_suffix(&prefix, &format!("{target}"));

    remove_copies(&prefix)?;
    backup::copy_into(connection, &copy)?;

    log::info!(
        "kept a copy before schema version {target} in {}",
        copy.display()
    );
    Ok(())
}

/// Remove the copies kept next to the database, whose paths start with
/// `prefix`.
fn remove_copies(prefix: &Path) -> Result<(), StateError> {
    let (Some(folder), Some(prefix)) = (prefix.parent(), prefix.file_name())
    else {
        return Ok(());
    };
    let prefix = prefix.to_string_lossy();
    let failed = |path: &Path| {
        let path = path.to_path_buf();
        move |source| StateError::File { path, source }
    };

    for entry in fs::read_dir(folder).map_err(failed(folder))? {
        let path = entry.map_err(failed(folder))?.path();
        let is_copy = path.file_name().is_some_and(|name| {
            name.to_string_lossy().starts_with(prefix.as_ref())
        });
        if is_copy {
            fs::remove_file(&path).map_err(failed(&path))?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every step runs on an empty database.
    #[test]
    fn every_step_runs_on_an_empty_database() {
        assert_eq!(MIGRATIONS.validate(), Ok(()));
    }
}
