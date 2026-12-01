//! What OTTY remembers for itself, one row of `app_value` per value, as
//! JSON. These rows are never exported. Each value belongs to a group of
//! tables and is written in that group's transaction.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{StateError, json_column};

/// The Found by OTTY report of Agents mode was shown once.
pub(crate) const FOUND_REPORT_SHOWN: &str = "agents.found_report_shown";
/// When the daily update check of the plugins last ran, in seconds since
/// 1970.
pub(crate) const LAST_UPDATE_CHECK: &str = "plugins.last_update_check";
/// The text of the last catalog of the plugin registry OTTY read,
/// `registry.json`, kept so the next start knows which plugin versions
/// are blocked even with no network.
pub(crate) const PLUGIN_CATALOG: &str = "plugins.catalog";
/// When that catalog was read, in seconds since 1970.
pub(crate) const PLUGIN_CATALOG_READ_AT: &str = "plugins.catalog_read_at";
/// When the kept list prices were fetched, in seconds since 1970.
pub(crate) const PRICES_FETCHED_AT: &str = "prices.fetched_at";
/// The pinned modes were saved once, so no row of `pinned_mode` means the
/// user unpinned every mode, not the first start.
pub(crate) const PINNED_MODES_SAVED: &str = "modes.pinned_saved";

/// The value kept under `key`, or `None` when none is.
pub(crate) fn read<T: DeserializeOwned>(
    connection: &Connection,
    key: &str,
) -> Result<Option<T>, StateError> {
    let mut statement =
        connection.prepare("SELECT value FROM app_value WHERE key = ?1")?;
    let text: Option<String> =
        statement.query_row([key], |row| row.get(0)).optional()?;

    let Some(text) = text else {
        return Ok(None);
    };
    let value = json_column("app_value", key, &text)?;

    Ok(Some(value))
}

/// Keep `value` under `key`, in place of the one kept before.
pub(crate) fn write<T: Serialize>(
    connection: &Connection,
    key: &str,
    value: &T,
) -> Result<(), StateError> {
    let text = serde_json::to_string(value)?;

    connection.execute(
        "INSERT INTO app_value (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        (key, text),
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use otty_app_testing::temp_dir::TempDir;

    use super::*;
    use crate::testing::store_in;

    #[test]
    fn a_value_is_read_back_and_replaced() {
        let folder = TempDir::new("state-app-value");
        let store = store_in(&folder);
        let connection = store.connection();

        let before: Option<u64> =
            read(&connection, LAST_UPDATE_CHECK).expect("read");
        write(&connection, LAST_UPDATE_CHECK, &1_763_600_000_u64)
            .expect("written");
        write(&connection, LAST_UPDATE_CHECK, &1_763_700_000_u64)
            .expect("written");
        let after: Option<u64> =
            read(&connection, LAST_UPDATE_CHECK).expect("read");

        assert_eq!(before, None);
        assert_eq!(after, Some(1_763_700_000));
    }
}
