//! Key places: reading the key at one right before it is used, the JSON
//! files keys sit in, where a file or database place really is, and how
//! places are named in permissions and errors.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use otty_plugin_manifest::{
    Environment, KeyPlace as PermissionPlace, Permissions,
};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::keys::key_text::KeyText;
use crate::operations::real_path::reachable_file;
use crate::operations::v0_1::otty::host::keys::{
    JsonField, KeyPlace, KeyringEntry, SqliteField,
};
use crate::operations::v0_1::otty::host::types::HostError;
use crate::outside::Outside;

/// The most bytes of a JSON key file (spec "Host operations"): as much as
/// `files.read` gives, since a key file can also hold a long list, such
/// as the projects of Claude Code's `.claude.json`.
const MOST_KEY_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// The key at `place`, read now for a part of the plugin `plugin`.
/// Variables come from `env`, keyring entries from `outside` once the user
/// allowed that plugin to read the keyring.
pub(crate) fn read_key(
    place: &KeyPlace,
    plugin: &str,
    env: &Environment,
    outside: &Outside,
) -> Result<KeyText, HostError> {
    let text = match place {
        KeyPlace::JsonField(field) => {
            let file = PathBuf::from(&field.file);
            let document = read_json_file(&file)?;

            text_at(&document, &field.pointer)
        },
        KeyPlace::EnvVar(name) => env.var(name).map(str::to_string),
        KeyPlace::Keyring(entry) => keyring_text(entry, plugin, outside)?,
        KeyPlace::SqliteField(field) => sqlite_text(field)?,
    };

    text.as_deref()
        .and_then(KeyText::new)
        .ok_or_else(|| HostError::NotFound(place_text(place)))
}

/// `place` with its key file or key database where it really is, every
/// symlink resolved, when the part with `permissions` may open a key at
/// `place` both as written and as it really is, with the folders of `env`
/// (issue 09 of spec 2026-11-25-agents-review). A variable or a keyring
/// entry is no file and stays as it is.
pub(crate) fn reachable_place(
    place: &KeyPlace,
    permissions: &Permissions,
    env: &Environment,
) -> Result<KeyPlace, HostError> {
    let may_open = |permissions: &Permissions, path: &Path| {
        permissions.may_open_key(&permission_place(&at_path(place, path)))
    };

    match place {
        KeyPlace::JsonField(field) => {
            let file = Path::new(&field.file);
            let real = reachable_file(permissions, env, file, may_open)?;

            Ok(at_path(place, &real))
        },
        KeyPlace::SqliteField(field) => {
            let database = Path::new(&field.database);
            let real = reachable_file(permissions, env, database, may_open)?;

            Ok(at_path(place, &real))
        },
        _ => Ok(place.clone()),
    }
}

/// The JSON document of the key file `path`, at most 4 MiB.
pub(crate) fn read_json_file(path: &Path) -> Result<Value, HostError> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| {
            file.take(MOST_KEY_FILE_BYTES + 1).read_to_end(&mut bytes)
        })
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => {
                HostError::NotFound(path.display().to_string())
            },
            _ => HostError::Failed(format!("{}: {error}", path.display())),
        })?;

    if bytes.len() as u64 > MOST_KEY_FILE_BYTES {
        return Err(HostError::TooBig(format!(
            "{} is more than 4 MiB",
            path.display()
        )));
    }

    serde_json::from_slice(&bytes).map_err(|_| {
        HostError::Failed(format!("{} is not JSON", path.display()))
    })
}

/// `place` as the permissions name it.
pub(crate) fn permission_place(place: &KeyPlace) -> PermissionPlace {
    match place {
        KeyPlace::JsonField(field) => PermissionPlace::JsonField {
            file: PathBuf::from(&field.file),
            pointer: field.pointer.clone(),
        },
        KeyPlace::EnvVar(name) => PermissionPlace::EnvVar(name.clone()),
        KeyPlace::Keyring(entry) => PermissionPlace::Keyring {
            service: entry.service.clone(),
            user: entry.user.clone(),
            field: entry.pointer.clone(),
        },
        KeyPlace::SqliteField(field) => PermissionPlace::SqliteField {
            database: PathBuf::from(&field.database),
            table: field.table.clone(),
            column: field.column.clone(),
            pointer: field.pointer.clone(),
        },
    }
}

/// `place` in plain words, for an error: where the key is, never the key.
pub(crate) fn place_text(place: &KeyPlace) -> String {
    match place {
        KeyPlace::JsonField(field) => {
            format!("the field {} of {}", field.pointer, field.file)
        },
        KeyPlace::EnvVar(name) => format!("the variable {name}"),
        KeyPlace::Keyring(entry) => {
            let field = entry
                .pointer
                .as_ref()
                .map(|pointer| format!("the field {pointer} of "))
                .unwrap_or_default();

            format!("{field}the keyring entry {} {}", entry.service, entry.user)
        },
        KeyPlace::SqliteField(field) => {
            let json_field = field
                .pointer
                .as_ref()
                .map(|pointer| format!(" field {pointer}"))
                .unwrap_or_default();

            format!(
                "{}.{}{json_field} of row {} in {}",
                field.table, field.column, field.row_id, field.database
            )
        },
    }
}

/// `place` with its key file or key database at `path`; a place that is
/// no file stays as it is.
fn at_path(place: &KeyPlace, path: &Path) -> KeyPlace {
    let path = path.display().to_string();

    match place {
        KeyPlace::JsonField(field) => KeyPlace::JsonField(JsonField {
            file: path,
            pointer: field.pointer.clone(),
        }),
        KeyPlace::SqliteField(field) => KeyPlace::SqliteField(SqliteField {
            database: path,
            ..field.clone()
        }),
        _ => place.clone(),
    }
}

/// The text at `pointer` of `document`, when it is text.
fn text_at(document: &Value, pointer: &str) -> Option<String> {
    document
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// The text of a keyring entry, or of one JSON field of it, for a part of
/// the plugin `plugin`.
fn keyring_text(
    entry: &KeyringEntry,
    plugin: &str,
    outside: &Outside,
) -> Result<Option<String>, HostError> {
    let Some(text) =
        outside.keyring_entry(plugin, &entry.service, &entry.user)?
    else {
        return Ok(None);
    };
    let Some(pointer) = &entry.pointer else {
        return Ok(Some(text));
    };

    let document: Value = serde_json::from_str(&text).map_err(|_| {
        HostError::Failed(format!(
            "the keyring entry {} {} is not JSON",
            entry.service, entry.user
        ))
    })?;

    Ok(text_at(&document, pointer))
}

/// The text of a column of one row, or of one JSON field of it, read from
/// the database opened read-only.
fn sqlite_text(field: &SqliteField) -> Result<Option<String>, HostError> {
    let failed = |_: rusqlite::Error| {
        HostError::Failed(format!(
            "{}.{} of {} could not be read",
            field.table, field.column, field.database
        ))
    };
    let flags =
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection =
        Connection::open_with_flags(&field.database, flags).map_err(failed)?;
    connection
        .pragma_update(None, "query_only", true)
        .map_err(failed)?;

    let sql = format!(
        "SELECT {} FROM {} WHERE rowid = ?1",
        quoted(&field.column),
        quoted(&field.table)
    );
    let text: Option<String> =
        match connection.query_row(&sql, [field.row_id], |row| row.get(0)) {
            Ok(text) => text,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(error) => return Err(failed(error)),
        };

    let (Some(text), Some(pointer)) = (text.as_deref(), &field.pointer) else {
        return Ok(text);
    };
    let document: Value = serde_json::from_str(text).map_err(|_| {
        HostError::Failed(format!(
            "{}.{} of {} is not JSON",
            field.table, field.column, field.database
        ))
    })?;

    Ok(text_at(&document, pointer))
}

/// `name` as an SQL identifier in double quotes.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    use mockall::predicate::eq;

    use super::*;
    use crate::https::MockHttpsSend;
    use crate::system_keyring::MockKeyringRead;
    use crate::testing::TempDir;
    #[cfg(unix)]
    use crate::testing::{debug_err, files_permissions, write_file};

    const KEY: &str = "ex-made-up-key";

    fn outside(keyring: MockKeyringRead) -> Outside {
        Outside::new(Box::new(MockHttpsSend::new()), Box::new(keyring))
    }

    fn no_keyring() -> Outside {
        outside(MockKeyringRead::new())
    }

    fn env() -> Environment {
        Environment::new(PathBuf::from("/home/test-user"))
    }

    fn json_field(file: &Path, pointer: &str) -> KeyPlace {
        KeyPlace::JsonField(JsonField {
            file: file.display().to_string(),
            pointer: pointer.to_string(),
        })
    }

    fn sqlite_field(
        database: &Path,
        table: &str,
        column: &str,
        pointer: Option<&str>,
    ) -> KeyPlace {
        KeyPlace::SqliteField(SqliteField {
            database: database.display().to_string(),
            table: table.to_string(),
            column: column.to_string(),
            row_id: 1,
            pointer: pointer.map(str::to_string),
        })
    }

    /// A database with a key column and a JSON column holding a key.
    fn database(folder: &TempDir) -> PathBuf {
        let path = folder.path().join("data.db");
        let connection = Connection::open(&path).expect("a database");
        connection
            .execute_batch(&format!(
                "CREATE TABLE api_key (secret TEXT);
                 INSERT INTO api_key VALUES ('  {KEY}  ');
                 CREATE TABLE credential (value TEXT);
                 INSERT INTO credential VALUES
                     ('{{\"type\": \"api\", \"key\": \"{KEY}\"}}');"
            ))
            .expect("the fixture");

        path
    }

    #[test]
    fn a_key_is_read_from_a_field_of_a_json_file() {
        let folder = TempDir::new();
        let auth = folder.path().join("auth.json");
        std::fs::write(&auth, format!(r#"{{"work": {{"key": "{KEY}"}}}}"#))
            .expect("the file");

        let key = read_key(
            &json_field(&auth, "/work/key"),
            "example",
            &env(),
            &no_keyring(),
        );
        let missing = read_key(
            &json_field(&auth, "/home/key"),
            "example",
            &env(),
            &no_keyring(),
        );

        assert_eq!(key.expect("the key").as_str(), KEY);
        assert!(matches!(missing, Err(HostError::NotFound(_))));
    }

    /// Issue 13: a global config file with a long project list, such as
    /// Claude Code's `.claude.json`, is read up to 4 MiB.
    #[test]
    fn a_key_file_is_read_up_to_four_mib() {
        let folder = TempDir::new();
        let big = folder.path().join(".claude.json");
        let projects = "p".repeat(3 * 1024 * 1024);
        std::fs::write(
            &big,
            format!(r#"{{"projects": "{projects}", "key": "{KEY}"}}"#),
        )
        .expect("the file");
        let huge = folder.path().join("huge.json");
        let projects = "p".repeat(4 * 1024 * 1024);
        std::fs::write(&huge, format!(r#"{{"projects": "{projects}"}}"#))
            .expect("the file");

        let key = read_key(
            &json_field(&big, "/key"),
            "example",
            &env(),
            &no_keyring(),
        );
        let too_big = read_json_file(&huge);

        assert_eq!(key.expect("the key").as_str(), KEY);
        assert!(matches!(too_big, Err(HostError::TooBig(_))));
    }

    #[test]
    fn a_key_is_read_from_a_variable() {
        let env = env().with_var("MADE_UP_KEY", KEY);

        let key = read_key(
            &KeyPlace::EnvVar("MADE_UP_KEY".to_string()),
            "example",
            &env,
            &no_keyring(),
        );
        let missing = read_key(
            &KeyPlace::EnvVar("OTHER_KEY".to_string()),
            "example",
            &env,
            &no_keyring(),
        );

        assert_eq!(key.expect("the key").as_str(), KEY);
        assert!(matches!(missing, Err(HostError::NotFound(_))));
    }

    #[test]
    fn a_key_is_read_from_a_keyring_entry_once_allowed() {
        let mut keyring = MockKeyringRead::new();
        keyring
            .expect_password()
            .with(eq("made-up"), eq("work"))
            .returning(|_, _| Ok(Some(format!(r#"{{"key": "{KEY}"}}"#))));
        let outside = outside(keyring);
        let place = KeyPlace::Keyring(KeyringEntry {
            service: "made-up".to_string(),
            user: "work".to_string(),
            pointer: Some("/key".to_string()),
        });

        let before = read_key(&place, "example", &env(), &outside);
        outside.set_keyring_plugins(vec!["example".to_string()]);
        let after = read_key(&place, "example", &env(), &outside);
        let other = read_key(&place, "other", &env(), &outside);

        assert!(matches!(before, Err(HostError::NotAllowed(_))));
        assert_eq!(after.expect("the key").as_str(), KEY);
        assert!(matches!(other, Err(HostError::NotAllowed(_))));
    }

    #[test]
    fn a_key_is_read_from_a_column_and_from_a_field_of_a_json_column() {
        let folder = TempDir::new();
        let database = database(&folder);

        let column = read_key(
            &sqlite_field(&database, "api_key", "secret", None),
            "example",
            &env(),
            &no_keyring(),
        );
        let json_field = read_key(
            &sqlite_field(&database, "credential", "value", Some("/key")),
            "example",
            &env(),
            &no_keyring(),
        );
        let no_field = read_key(
            &sqlite_field(&database, "credential", "value", Some("/access")),
            "example",
            &env(),
            &no_keyring(),
        );

        assert_eq!(column.expect("the key").as_str(), KEY);
        assert_eq!(json_field.expect("the key").as_str(), KEY);
        assert!(matches!(no_field, Err(HostError::NotFound(_))));
    }

    #[test]
    fn an_error_names_the_place_and_never_the_key() {
        let folder = TempDir::new();
        let database = database(&folder);
        let places = [
            sqlite_field(&database, "credential", "value", Some("/missing")),
            sqlite_field(&database, "no_table", "value", None),
            KeyPlace::EnvVar("OTHER_KEY".to_string()),
        ];

        for place in places {
            let error = read_key(&place, "example", &env(), &no_keyring())
                .expect_err("no key there");

            let text = format!("{error:?}");
            assert!(!text.contains(KEY), "{text}");
        }
    }

    /// The place `place` as [`reachable_place`] gives it to the part
    /// `alpha` of the files test manifest, with `home` as the home folder.
    #[cfg(unix)]
    fn reached(home: &Path, place: &KeyPlace) -> Result<String, String> {
        let env = Environment::new(home.to_path_buf());
        let permissions = files_permissions("alpha", &env);

        debug_err(reachable_place(place, &permissions, &env))
            .map(|place| format!("{place:?}"))
    }

    /// Issue 09 of spec 2026-11-25-agents-review: a key file that is a
    /// link out of its declared place is refused, like any other read.
    #[cfg(unix)]
    #[test]
    fn a_key_file_linked_out_of_its_place_is_refused() {
        let home = TempDir::new();
        let secret = home.path().join(".ssh/auth.json");
        let link = home.path().join(".alpha/auth.json");
        write_file(&secret, format!(r#"{{"key": "{KEY}"}}"#).as_bytes());
        std::fs::create_dir_all(home.path().join(".alpha")).expect("folder");
        symlink(&secret, &link).expect("a link");

        let reached = reached(home.path(), &json_field(&link, "/key"));

        let refusal = HostError::NotAllowed(link.display().to_string());
        assert_eq!(reached, Err(format!("{refusal:?}")));
    }

    /// Issue 09: a key database that is a link out of its declared place
    /// is refused, and one that is a link inside it is read where it is.
    #[cfg(unix)]
    #[test]
    fn a_key_database_is_reached_only_through_a_link_inside_its_place() {
        let home = TempDir::new();
        let alpha = home.path().join(".alpha");
        std::fs::create_dir_all(&alpha).expect("folder");
        let real = alpha.join("data.db");
        Connection::open(&real).expect("a database");
        let other = home.path().join(".other/data.db");
        std::fs::create_dir_all(other.parent().expect("a parent"))
            .expect("folder");
        Connection::open(&other).expect("a database");
        symlink(&real, alpha.join("latest.db")).expect("a link");
        symlink(&other, alpha.join("outside.db")).expect("a link");
        let column = |database: &Path| {
            sqlite_field(database, "credential", "value", None)
        };

        let outside_link = alpha.join("outside.db");

        let inside = reached(home.path(), &column(&alpha.join("latest.db")));
        let outside = reached(home.path(), &column(&outside_link));

        let refusal = HostError::NotAllowed(outside_link.display().to_string());
        assert_eq!(inside, Ok(format!("{:?}", column(&real))));
        assert_eq!(outside, Err(format!("{refusal:?}")));
    }

    /// Issue 09: a home folder that is a link keeps its key places, and a
    /// variable is no file to resolve.
    #[cfg(unix)]
    #[test]
    fn a_key_file_through_a_home_folder_link_is_reached() {
        let root = TempDir::new();
        let real_home = root.path().join("var/home/user");
        let home = root.path().join("home-user");
        let file = real_home.join(".alpha/auth.json");
        write_file(&file, format!(r#"{{"key": "{KEY}"}}"#).as_bytes());
        symlink(&real_home, &home).expect("a link");
        let variable = KeyPlace::EnvVar("ALPHA_TOKEN".to_string());

        let through_link =
            reached(&home, &json_field(&home.join(".alpha/auth.json"), "/key"));
        let same_variable = reached(&home, &variable);

        assert_eq!(
            through_link,
            Ok(format!("{:?}", json_field(&file, "/key")))
        );
        assert_eq!(same_variable, Ok(format!("{variable:?}")));
    }
}
