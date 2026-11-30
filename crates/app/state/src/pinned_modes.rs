//! The pinned modes, a row of `pinned_mode` for each in its place. The
//! value `modes.pinned_saved` of `app_value` tells a user who unpinned
//! every mode from the first start, when the defaults are pinned.

use otty_app_domain::mode::Mode;
use rusqlite::Connection;

use crate::app_values::{self, PINNED_MODES_SAVED};
use crate::error::StateError;

/// The pinned modes in their order, or `None` when they were never saved.
/// A mode this OTTY does not know is skipped.
pub(crate) fn read(
    connection: &Connection,
) -> Result<Option<Vec<Mode>>, StateError> {
    let is_saved: Option<bool> =
        app_values::read(connection, PINNED_MODES_SAVED)?;
    if is_saved.is_none() {
        return Ok(None);
    }

    let mut statement =
        connection.prepare("SELECT mode FROM pinned_mode ORDER BY position")?;
    let names = statement
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Some(modes_of(&names)))
}

/// The modes saved under `names`, in their order; a name this OTTY does
/// not know, as from a later OTTY, is skipped with a warning.
pub(crate) fn modes_of(names: &[String]) -> Vec<Mode> {
    names
        .iter()
        .filter_map(|name| {
            let mode = Mode::from_storage_name(name);
            if mode.is_none() {
                log::warn!("pinned mode {name:?} is unknown; skipped");
            }
            mode
        })
        .collect()
}

/// Save `pinned` in their order in place of the saved ones.
pub(crate) fn write(
    connection: &Connection,
    pinned: &[Mode],
) -> Result<(), StateError> {
    connection.execute("DELETE FROM pinned_mode", [])?;

    let mut insert = connection
        .prepare("INSERT INTO pinned_mode (mode, position) VALUES (?1, ?2)")?;
    for (position, mode) in (0_i64..).zip(pinned) {
        insert.execute((mode.storage_name(), position))?;
    }
    app_values::write(connection, PINNED_MODES_SAVED, &true)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::store_in;

    #[test]
    fn pinned_modes_are_read_back_in_their_order() {
        let folder = TempDir::new("state-modes");
        let store = store_in(&folder);
        let pinned = [Mode::Plugins, Mode::Containers, Mode::Agents];

        store
            .write_pinned_modes(&pinned)
            .expect("the modes are saved");
        let read = store.read_pinned_modes().expect("the modes are read");

        assert_eq!(read, Some(pinned.to_vec()));
    }

    #[test]
    fn modes_never_saved_are_none_and_every_mode_unpinned_is_empty() {
        let folder = TempDir::new("state-modes-none");
        let store = store_in(&folder);

        let never = store.read_pinned_modes().expect("the modes are read");
        store
            .write_pinned_modes(&[Mode::Agents])
            .expect("the modes are saved");
        store.write_pinned_modes(&[]).expect("the modes are saved");
        let unpinned = store.read_pinned_modes().expect("the modes are read");

        assert_eq!(never, None);
        assert_eq!(unpinned, Some(Vec::new()));
    }

    #[test]
    fn a_mode_this_otty_does_not_know_is_skipped() {
        let folder = TempDir::new("state-modes-unknown");
        let store = store_in(&folder);
        store
            .write_pinned_modes(&[Mode::Containers, Mode::Agents])
            .expect("the modes are saved");
        store
            .connection()
            .execute(
                "INSERT INTO pinned_mode (mode, position) VALUES ('weather', 1)",
                [],
            )
            .expect("an unknown mode is added");

        let read = store.read_pinned_modes().expect("the modes are read");

        assert_eq!(read, Some(vec![Mode::Containers, Mode::Agents]));
    }
}
