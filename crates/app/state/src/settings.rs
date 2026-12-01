//! The settings, one row of `setting` per setting: its key is the section
//! and the field of the settings' JSON, such as `terminal.shell`, and its
//! value is the field's JSON. Turning the fields into settings is the
//! settings feature's work ([`SettingsData::from_json`]), so a missing or
//! unknown setting keeps its default there.

use otty_app_settings::SettingsData;
use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::error::{StateError, json_column};

/// The table of the settings.
const TABLE: &str = "setting";

/// The saved settings, with `default_shell` for a missing shell; no row at
/// all is the first start.
pub(crate) fn read(
    connection: &Connection,
    default_shell: &str,
) -> Result<SettingsData, StateError> {
    let mut statement = connection.prepare("SELECT key, value FROM setting")?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    if rows.is_empty() {
        return Ok(SettingsData::defaults(default_shell));
    }

    let mut sections = Map::new();
    for (key, text) in rows {
        let Some((section, field)) = key.split_once('.') else {
            log::warn!("setting {key:?} has no section; skipped");
            continue;
        };
        let value: Value = json_column(TABLE, &key, &text)?;

        let fields = sections
            .entry(section)
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(fields) = fields {
            fields.insert(field.to_string(), value);
        }
    }

    Ok(SettingsData::from_json(
        &Value::Object(sections),
        default_shell,
    ))
}

/// Save `settings` in place of the saved rows.
pub(crate) fn write(
    connection: &Connection,
    settings: &SettingsData,
) -> Result<(), StateError> {
    let value = serde_json::to_value(settings)?;

    connection.execute("DELETE FROM setting", [])?;
    let mut insert = connection
        .prepare("INSERT INTO setting (key, value) VALUES (?1, ?2)")?;
    for (key, value) in rows_of(&value) {
        insert.execute((key, value.to_string()))?;
    }

    Ok(())
}

/// The rows of the settings' JSON `value`: each field of each section,
/// under the key `<section>.<field>`.
fn rows_of(value: &Value) -> Vec<(String, &Value)> {
    let Value::Object(sections) = value else {
        return Vec::new();
    };

    let mut rows = Vec::new();
    for (section, fields) in sections {
        let Value::Object(fields) = fields else {
            continue;
        };
        for (field, value) in fields {
            rows.push((format!("{section}.{field}"), value));
        }
    }

    rows
}

#[cfg(test)]
mod tests {
    use otty_app_i18n::Locale;
    use otty_app_settings::LanguageSetting;
    use otty_app_testing::temp_dir::TempDir;
    use otty_app_theme::theme::BuiltinTheme;

    use super::*;
    use crate::testing::store_in;

    const DEFAULT_SHELL: &str = "/usr/bin/otty-test-default-shell";

    #[test]
    fn saved_settings_are_read_back_the_same() {
        let folder = TempDir::new("state-settings");
        let store = store_in(&folder);
        let mut settings = SettingsData::defaults(DEFAULT_SHELL);
        settings.set_language(LanguageSetting::Fixed(Locale::ZhCn));
        settings.set_terminal_shell(String::from("/bin/zsh"));
        settings.set_terminal_editor(String::from("vim"));
        settings.set_equalize_panes(false);
        settings.set_theme(BuiltinTheme::OttyLight);

        store
            .write_settings(&settings)
            .expect("the settings are saved");
        let read = store
            .read_settings(DEFAULT_SHELL)
            .expect("the settings are read");

        assert_eq!(read, settings);
    }

    #[test]
    fn each_setting_is_a_row_of_its_own() {
        let folder = TempDir::new("state-settings-rows");
        let store = store_in(&folder);

        store
            .write_settings(&SettingsData::defaults("/bin/zsh"))
            .expect("the settings are saved");

        let connection = store.connection();
        let mut statement = connection
            .prepare("SELECT key, value FROM setting ORDER BY key")
            .expect("the query is prepared");
        let rows: Vec<(String, String)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("the rows are read")
            .collect::<Result<_, _>>()
            .expect("each row is read");
        let keys: Vec<&str> =
            rows.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "general.language",
                "terminal.editor",
                "terminal.equalize_panes",
                "terminal.shell",
                "theme.name",
            ]
        );
        assert!(rows.contains(&(
            String::from("terminal.shell"),
            String::from("\"/bin/zsh\"")
        )));
    }

    #[test]
    fn no_saved_setting_is_the_first_start() {
        let folder = TempDir::new("state-settings-missing");
        let store = store_in(&folder);

        let read = store
            .read_settings(DEFAULT_SHELL)
            .expect("the settings are read");

        assert_eq!(read, SettingsData::defaults(DEFAULT_SHELL));
    }

    /// A setting a later OTTY may add is skipped; the others are read.
    #[test]
    fn an_unknown_setting_is_skipped() {
        let folder = TempDir::new("state-settings-unknown");
        let store = store_in(&folder);
        store
            .write_settings(&SettingsData::defaults("/bin/zsh"))
            .expect("the settings are saved");
        store
            .connection()
            .execute(
                "INSERT INTO setting (key, value) VALUES ('terminal.font', '\"Mono\"'), ('loose', '1')",
                [],
            )
            .expect("unknown settings are added");

        let read = store
            .read_settings(DEFAULT_SHELL)
            .expect("the settings are read");

        assert_eq!(read, SettingsData::defaults("/bin/zsh"));
    }

    /// Review 5: a setting whose value the JSON reader refuses is a bad
    /// row that names the table and the key, as every other JSON column
    /// does. SQLite takes the value as JSON; it is only nested deeper than
    /// the reader goes.
    #[test]
    fn a_setting_that_can_not_be_read_names_its_table_and_key() {
        let folder = TempDir::new("state-settings-bad");
        let store = store_in(&folder);
        let too_deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        store
            .connection()
            .execute(
                "INSERT INTO setting (key, value) VALUES ('terminal.shell', ?1)",
                [too_deep],
            )
            .expect("a bad setting is added");

        let read = store.read_settings(DEFAULT_SHELL);

        assert!(
            matches!(
                &read,
                Err(StateError::BadRow { table: "setting", detail })
                    if detail.starts_with("terminal.shell: ")
            ),
            "{read:?}"
        );
    }
}
