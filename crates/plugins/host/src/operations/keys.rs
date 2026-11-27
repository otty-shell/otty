//! `keys.open`, the calls of a key handle, and
//! `files.read-json-with-keys`: a plugin gets handles for the key places
//! its called part declares, and learns of a key only what a handle tells.

use std::path::Path;

use otty_plugin_manifest::Permissions;
use wasmtime::component::Resource;

use crate::calls::CallState;
use crate::keys::{
    KeyHandle, KeySource, KeyText, permission_place, place_text,
    reachable_place, read_json_file, read_key, read_source, take_key_fields,
};
use crate::operations::real_path::reachable_file;
use crate::operations::v0_1::otty::host::keys::{
    JsonField, JsonWithKeys, KeyPlace,
};
use crate::operations::v0_1::otty::host::types::HostError;

/// The refusal of `has-prefix` for a text the part does not declare. It
/// does not repeat the text: the plugin knows what it asked.
const UNDECLARED_PREFIX: &str = "the prefix is not declared in the manifest";

/// A handle to the key at `place`, which the called part must declare.
/// The key is read once to tell that it is there, then dropped.
pub(crate) fn open(
    state: &mut CallState,
    place: KeyPlace,
) -> Result<Resource<KeyHandle>, HostError> {
    if !state.permissions().may_open_key(&permission_place(&place)) {
        return Err(HostError::NotAllowed(place_text(&place)));
    }

    let real = reachable_place(&place, state.permissions(), state.env())?;
    read_key(&real, state.plugin(), state.env(), state.outside())?;

    give_handle(state, place)
}

/// SHA-256 of the key of `key`, lowercase hex.
pub(crate) fn fingerprint(
    state: &mut CallState,
    key: &Resource<KeyHandle>,
) -> Result<String, HostError> {
    Ok(key_of(state, key)?.fingerprint())
}

/// Whether the key of `key` starts with `text`, which must be one of the
/// `key_prefixes` the called part declares (issue 02 of spec
/// 2026-11-25-agents-review). Any other text is refused before the key is
/// read, so a guess learns nothing of the key, not even whether it is
/// there.
pub(crate) fn has_prefix(
    state: &mut CallState,
    key: &Resource<KeyHandle>,
    text: &str,
) -> Result<bool, HostError> {
    if !state.permissions().may_check_key_prefix(text) {
        return Err(HostError::NotAllowed(UNDECLARED_PREFIX.to_string()));
    }

    Ok(key_of(state, key)?.has_prefix(text))
}

/// The claims of the JWT of `key`; none when it is not a JWT.
pub(crate) fn jwt_claims(
    state: &mut CallState,
    key: &Resource<KeyHandle>,
) -> Result<Option<String>, HostError> {
    Ok(key_of(state, key)?.jwt_claims())
}

/// Whether the user gave the key of `key` in OTTY, rather than OTTY
/// reading it from a place of an agent. The key is not read.
pub(crate) fn given_in_otty(
    state: &mut CallState,
    key: &Resource<KeyHandle>,
) -> Result<bool, HostError> {
    let handle = state
        .table()
        .get(key)
        .map_err(|_| HostError::Failed("no such key handle".to_string()))?;

    Ok(matches!(handle.source(), KeySource::Given(_)))
}

/// The key file `path` as JSON, the key fields the called part declares
/// replaced by `{"$key": n}`. The part must reach the file as written and
/// where it really is (issue 09 of spec 2026-11-25-agents-review).
pub(crate) fn read_json_with_keys(
    state: &mut CallState,
    path: &str,
) -> Result<JsonWithKeys, HostError> {
    let file = Path::new(path);
    let real = reachable_file(
        state.permissions(),
        state.env(),
        file,
        Permissions::may_read_with_keys,
    )?;

    let mut document = read_json_file(&real)?;
    let fields = state.permissions().key_fields(file);
    let pointers = take_key_fields(&mut document, &fields);

    let places = pointers.into_iter().map(|pointer| {
        KeyPlace::JsonField(JsonField {
            file: path.to_string(),
            pointer,
        })
    });
    let keys = give_handles(state, places)?;

    Ok(JsonWithKeys {
        json: document.to_string(),
        keys,
    })
}

/// Handles to the keys at `places`, given to the plugin.
pub(crate) fn give_handles(
    state: &mut CallState,
    places: impl IntoIterator<Item = KeyPlace>,
) -> Result<Vec<Resource<KeyHandle>>, HostError> {
    places
        .into_iter()
        .map(|place| give_handle(state, place))
        .collect()
}

/// The key of the handle `key`, read from its place now.
pub(crate) fn key_of(
    state: &mut CallState,
    key: &Resource<KeyHandle>,
) -> Result<KeyText, HostError> {
    let source = state
        .table()
        .get(key)
        .map_err(|_| HostError::Failed("no such key handle".to_string()))?
        .source()
        .clone();

    read_source(
        &source,
        state.plugin(),
        state.permissions(),
        state.env(),
        state.outside(),
    )
}

/// A handle to the key at `place`, given to the plugin.
pub(crate) fn give_handle(
    state: &mut CallState,
    place: KeyPlace,
) -> Result<Resource<KeyHandle>, HostError> {
    state
        .table()
        .push(KeyHandle::new(place))
        .map_err(|_| HostError::Failed("too many key handles".to_string()))
}

#[cfg(test)]
mod tests {
    use mockall::predicate::eq;
    use otty_plugin_manifest::{Environment, PartRef};
    use rusqlite::Connection;

    use super::*;
    use crate::https::MockHttpsSend;
    use crate::operations::v0_1::otty::host::keys::{
        KeyringEntry, SqliteField,
    };
    use crate::operations::v0_1::otty::host::sqlite::{self, Value};
    use crate::system_keyring::MockKeyringRead;
    use crate::testing::{TempDir, engine_with, in_call, load_keys_plugin};

    const KEY: &str = "ex-made-up-key";
    /// The fingerprint of [`KEY`], as `KeyFingerprint` of `otty-agents`
    /// gives it.
    const FINGERPRINT: &str =
        "27c8d30ec451e808415d2307396308459e728ccef0adc5a41908fccae8a2e1ae";
    /// A made-up JWT whose claims are an email and an expiry.
    const JWT: &str = "eyJhbGciOiJub25lIn0.eyJlbWFpbCI6ImRldkBleGFtcGxlLmNvbSIsImV4cCI6MTkwMDAwMDAwMH0.made-up-signature";

    /// A home folder with a key file and a database of the test agent.
    struct Home {
        folder: TempDir,
    }

    impl Home {
        fn path(&self, relative: &str) -> String {
            self.folder.path().join(relative).display().to_string()
        }

        fn new() -> Self {
            let folder = TempDir::new();
            let agent = folder.path().join(".test-agent");
            std::fs::create_dir_all(&agent).expect("the folder");
            std::fs::write(
                agent.join("auth.json"),
                format!(
                    r#"{{"work": {{"key": "{KEY}", "name": "Work"}}, "token": "{JWT}", "other": "ex-other"}}"#
                ),
            )
            .expect("the key file");
            let connection =
                Connection::open(agent.join("data.db")).expect("a database");
            connection
                .execute_batch(&format!(
                    "CREATE TABLE api_key (secret TEXT, other TEXT);
                     INSERT INTO api_key VALUES ('{KEY}', 'ex-other');
                     CREATE TABLE credential (value TEXT);
                     INSERT INTO credential VALUES
                         ('{{\"type\": \"api\", \"key\": \"{KEY}\"}}');"
                ))
                .expect("the database");

            Self { folder }
        }

        fn env(&self) -> Environment {
            Environment::new(self.folder.path().to_path_buf())
                .with_var("TEST_AGENT_KEY", KEY)
                .with_var("OTHER_KEY", "ex-other")
        }

        fn json_field(&self, pointer: &str) -> KeyPlace {
            KeyPlace::JsonField(JsonField {
                file: self.path(".test-agent/auth.json"),
                pointer: pointer.to_string(),
            })
        }

        fn sqlite_field(
            &self,
            table: &str,
            column: &str,
            pointer: Option<&str>,
        ) -> KeyPlace {
            KeyPlace::SqliteField(SqliteField {
                database: self.path(".test-agent/data.db"),
                table: table.to_string(),
                column: column.to_string(),
                row_id: 1,
                pointer: pointer.map(str::to_string),
            })
        }
    }

    fn keyring_place(user: &str, pointer: Option<&str>) -> KeyPlace {
        KeyPlace::Keyring(KeyringEntry {
            service: "test-agent".to_string(),
            user: user.to_string(),
            pointer: pointer.map(str::to_string),
        })
    }

    /// A keyring with the entry `work` holding [`KEY`] in a JSON field.
    fn keyring() -> MockKeyringRead {
        let mut keyring = MockKeyringRead::new();
        keyring
            .expect_password()
            .with(eq("test-agent"), eq("work"))
            .returning(|_, _| Ok(Some(format!(r#"{{"key": "{KEY}"}}"#))));

        keyring
    }

    /// What the plugin gets of the key at `place` as the test agent: the
    /// handle's place, which is all a handle holds, and the fingerprint of
    /// its key.
    fn opened(
        home: &Home,
        place: &KeyPlace,
        keyring_plugins: &[&str],
    ) -> Result<(KeyPlace, String), HostError> {
        let cache = TempDir::new();
        let engine = engine_with(&cache, MockHttpsSend::new(), keyring());
        engine.set_keyring_plugins(
            keyring_plugins
                .iter()
                .map(|plugin| plugin.to_string())
                .collect(),
        );
        let plugin = load_keys_plugin(&engine, &home.env());

        in_call(&plugin, &PartRef::agent("test-agent"), |state| {
            let handle = open(state, place.clone())?;
            let held =
                state.table().get(&handle).expect("held").source().clone();
            let KeySource::Place(held) = held else {
                panic!("a handle of a place: {held:?}");
            };

            Ok((held, fingerprint(state, &handle)?))
        })
    }

    #[test]
    fn a_plugin_gets_a_handle_never_the_text_from_every_kind_of_place() {
        let home = Home::new();
        let places = [
            home.json_field("/work/key"),
            KeyPlace::EnvVar("TEST_AGENT_KEY".to_string()),
            keyring_place("work", Some("/key")),
            home.sqlite_field("api_key", "secret", None),
            home.sqlite_field("credential", "value", Some("/key")),
        ];

        for place in places {
            let (held, fingerprint) =
                opened(&home, &place, &["test-plugin"]).expect("a handle");

            assert_eq!(format!("{held:?}"), format!("{place:?}"));
            assert!(!format!("{held:?}").contains(KEY));
            assert_eq!(fingerprint, FINGERPRINT, "{place:?}");
        }
    }

    #[test]
    fn a_query_gives_key_columns_and_json_key_fields_as_handles() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());
        let database = home.path(".test-agent/data.db");

        let (rows, fingerprints) =
            in_call(&plugin, &PartRef::agent("test-agent"), |state| {
                let mut query = |sql: &str| {
                    sqlite::Host::query(
                        state,
                        database.clone(),
                        sql.to_string(),
                        Vec::new(),
                    )
                    .expect("the rows")
                };
                let mut rows =
                    query("SELECT rowid, secret, other FROM api_key");
                rows.extend(query("SELECT rowid, value FROM credential"));

                let fingerprints: Vec<String> = rows
                    .iter()
                    .map(|row| {
                        let key = match &row[1] {
                            Value::Key(key) => key,
                            Value::JsonWithKeys(document) => &document.keys[0],
                            other => panic!("a key, not {other:?}"),
                        };

                        fingerprint(state, key).expect("a key")
                    })
                    .collect();

                (format!("{rows:?}"), fingerprints)
            });

        assert!(!rows.contains(KEY), "{rows}");
        assert!(
            rows.contains(r#"{\"key\":{\"$key\":0},\"type\":\"api\"}"#),
            "{rows}"
        );
        assert!(rows.contains("Text(\"ex-other\")"), "{rows}");
        assert_eq!(fingerprints, [FINGERPRINT, FINGERPRINT]);
    }

    #[test]
    fn a_key_place_the_part_does_not_declare_is_refused() {
        let home = Home::new();
        let places = [
            home.json_field("/other"),
            KeyPlace::EnvVar("OTHER_KEY".to_string()),
            keyring_place("other", None),
            home.sqlite_field("api_key", "other", None),
            home.sqlite_field("credential", "value", Some("/type")),
            KeyPlace::JsonField(JsonField {
                file: home.path(".other/auth.json"),
                pointer: "/work/key".to_string(),
            }),
        ];

        for place in places {
            let opened = opened(&home, &place, &["test-plugin"]);

            assert!(
                matches!(&opened, Err(HostError::NotAllowed(text)) if !text.contains(KEY)),
                "{place:?}: {opened:?}"
            );
        }
    }

    #[test]
    fn a_key_place_declared_only_by_another_part_is_refused() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());

        let opened =
            in_call(&plugin, &PartRef::provider("test-cloud"), |state| {
                (
                    open(state, home.json_field("/work/key")).map(|_| ()),
                    read_json_with_keys(
                        state,
                        &home.path(".test-agent/auth.json"),
                    )
                    .map(|_| ()),
                )
            });

        assert!(matches!(opened.0, Err(HostError::NotAllowed(_))));
        assert!(matches!(opened.1, Err(HostError::NotAllowed(_))));
    }

    #[test]
    fn a_keyring_key_is_refused_before_the_users_allow() {
        let home = Home::new();

        let opened = opened(&home, &keyring_place("work", Some("/key")), &[]);

        assert!(matches!(opened, Err(HostError::NotAllowed(_))));
    }

    /// Issue 07 of spec 2026-11-25-agents-review: the keyring allowance of
    /// another plugin gives this one no handle.
    #[test]
    fn a_keyring_key_is_refused_while_only_another_plugin_is_allowed() {
        let home = Home::new();

        let opened = opened(
            &home,
            &keyring_place("work", Some("/key")),
            &["other-plugin"],
        );

        assert!(matches!(opened, Err(HostError::NotAllowed(_))));
    }

    #[test]
    fn a_handle_tells_a_prefix_and_the_claims_of_a_jwt_only() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());

        let (claims, is_jwt, other_prefix, plain_claims) =
            in_call(&plugin, &PartRef::agent("test-agent"), |state| {
                let token =
                    open(state, home.json_field("/token")).expect("a handle");
                let key = open(state, home.json_field("/work/key"))
                    .expect("a handle");

                (
                    jwt_claims(state, &token),
                    has_prefix(state, &token, "eyJ"),
                    has_prefix(state, &token, "sk-"),
                    jwt_claims(state, &key),
                )
            });

        assert_eq!(
            claims.expect("the claims").as_deref(),
            Some(r#"{"email":"dev@example.com","exp":1900000000}"#)
        );
        assert!(is_jwt.expect("a prefix"));
        assert!(!other_prefix.expect("a prefix"));
        assert_eq!(plain_claims.expect("no claims"), None);
    }

    /// The answers of `has_prefix` for the key at `/work/key`, [`KEY`],
    /// to each text of `texts`, as the test agent.
    fn prefix_answers(
        home: &Home,
        texts: &[&str],
    ) -> Vec<Result<bool, HostError>> {
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());

        in_call(&plugin, &PartRef::agent("test-agent"), |state| {
            let key =
                open(state, home.json_field("/work/key")).expect("a handle");

            texts
                .iter()
                .map(|text| has_prefix(state, &key, text))
                .collect()
        })
    }

    /// Whether `answer` is the refusal of a prefix the part does not
    /// declare.
    fn is_undeclared(answer: &Result<bool, HostError>) -> bool {
        matches!(
            answer,
            Err(HostError::NotAllowed(text))
                if text == "the prefix is not declared in the manifest"
        )
    }

    /// Issue 02 of spec 2026-11-25-agents-review: a prefix the part lists
    /// in `key_prefixes` answers whether the key starts with it.
    #[test]
    fn a_declared_prefix_answers() {
        let home = Home::new();

        let answers = prefix_answers(&home, &["ex-made-", "sk-"]);

        assert!(matches!(answers[..], [Ok(true), Ok(false)]), "{answers:?}");
    }

    /// Issue 02: any other text is refused with a host error, not `false`,
    /// also for a key that is not at its place now.
    #[test]
    fn an_undeclared_prefix_is_an_error() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());

        let (found, missing) =
            in_call(&plugin, &PartRef::agent("test-agent"), |state| {
                let found = open(state, home.json_field("/work/key"))
                    .expect("a handle");
                let missing = state
                    .table()
                    .push(KeyHandle::new(home.json_field("/no/key")))
                    .expect("a handle");

                (
                    has_prefix(state, &found, "ex-made-up"),
                    has_prefix(state, &missing, "ex-"),
                )
            });

        assert!(is_undeclared(&found), "{found:?}");
        assert!(is_undeclared(&missing), "{missing:?}");
    }

    /// Issue 02: a part with no `key_prefixes` compares its keys with no
    /// prefix at all.
    #[test]
    fn a_part_with_no_prefixes_gets_an_error() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());
        let given_key = KeyText::new(KEY).expect("a filled key");

        let answer =
            in_call(&plugin, &PartRef::provider("test-cloud"), |state| {
                let given = state
                    .table()
                    .push(KeyHandle::of(KeySource::Given(given_key)))
                    .expect("a handle");

                has_prefix(state, &given, "ex-made-")
            });

        assert!(is_undeclared(&answer), "{answer:?}");
    }

    /// Issue 02: a plugin that guesses the key character by character,
    /// right or wrong, gets the same error each time, so it learns nothing
    /// of the key beyond its declared prefixes.
    #[test]
    fn guessing_a_key_character_by_character_gets_only_errors() {
        let home = Home::new();
        let declared = ["eyJ", "sk-", "ex-made-"];
        let right: Vec<&str> = (1..=KEY.len())
            .map(|length| &KEY[..length])
            .filter(|guess| !declared.contains(guess))
            .collect();
        let wrong: Vec<String> = ('a'..='z')
            .map(|letter| format!("ex-made-{letter}"))
            .collect();
        let mut guesses = right;
        guesses.extend(wrong.iter().map(String::as_str));

        let answers = prefix_answers(&home, &guesses);

        assert_eq!(answers.len(), guesses.len());
        assert!(answers.iter().all(is_undeclared), "{answers:?}");
    }

    /// Issue 26: a handle tells whether the user gave its key in OTTY,
    /// and nothing of the place an agent keeps it in.
    #[test]
    fn a_handle_tells_whether_its_key_was_given_in_otty() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());
        let given_key = KeyText::new(KEY).expect("a filled key");

        let (found, given) =
            in_call(&plugin, &PartRef::agent("test-agent"), |state| {
                let found = open(state, home.json_field("/work/key"))
                    .expect("a handle");
                let given = state
                    .table()
                    .push(KeyHandle::of(KeySource::Given(given_key)))
                    .expect("a handle");

                (given_in_otty(state, &found), given_in_otty(state, &given))
            });

        assert!(matches!(found, Ok(false)), "{found:?}");
        assert!(matches!(given, Ok(true)), "{given:?}");
    }

    #[test]
    fn a_key_file_comes_with_handles_in_place_of_its_keys() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());
        let auth = home.path(".test-agent/auth.json");

        let (json, fingerprints) =
            in_call(&plugin, &PartRef::agent("test-agent"), |state| {
                let document =
                    read_json_with_keys(state, &auth).expect("the file");
                let fingerprints: Vec<String> = document
                    .keys
                    .iter()
                    .map(|key| fingerprint(state, key).expect("a key"))
                    .collect();

                (document.json, fingerprints)
            });

        assert_eq!(
            json,
            r#"{"other":"ex-other","token":{"$key":0},"work":{"key":{"$key":1},"name":"Work"}}"#
        );
        assert!(!json.contains(KEY));
        assert_eq!(fingerprints.len(), 2);
        assert_eq!(fingerprints[1], FINGERPRINT);
    }

    #[test]
    fn a_missing_key_file_is_not_found() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());
        std::fs::remove_file(home.path(".test-agent/auth.json"))
            .expect("removed");

        let read = in_call(&plugin, &PartRef::agent("test-agent"), |state| {
            read_json_with_keys(state, &home.path(".test-agent/auth.json"))
                .map(|_| ())
        });

        assert!(matches!(read, Err(HostError::NotFound(_))));
    }

    /// `relative` in the home of `home` moved to `moved`, with a link
    /// to it left in its place.
    #[cfg(unix)]
    fn move_behind_a_link(home: &Home, relative: &str, moved: &str) {
        let place = home.folder.path().join(relative);
        let moved = home.folder.path().join(moved);
        std::fs::create_dir_all(moved.parent().expect("a parent"))
            .expect("the folder");
        std::fs::copy(&place, &moved).expect("copied");
        std::fs::remove_file(&place).expect("removed");
        std::os::unix::fs::symlink(&moved, &place).expect("a link");
    }

    /// Issue 09 of spec 2026-11-25-agents-review: the key file becomes a
    /// link to a file out of the part's place. It is read neither with
    /// its keys replaced nor for a new handle, and a handle given before
    /// reads nothing through it.
    #[cfg(unix)]
    #[test]
    fn a_key_file_that_is_a_link_out_of_its_place_is_refused() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());
        let auth = home.path(".test-agent/auth.json");
        move_behind_a_link(&home, ".test-agent/auth.json", ".ssh/auth.json");

        let (read, opened, used) =
            in_call(&plugin, &PartRef::agent("test-agent"), |state| {
                let given = state
                    .table()
                    .push(KeyHandle::new(home.json_field("/work/key")))
                    .expect("a handle");

                (
                    read_json_with_keys(state, &auth).map(|_| ()),
                    open(state, home.json_field("/work/key")).map(|_| ()),
                    fingerprint(state, &given),
                )
            });

        assert!(matches!(read, Err(HostError::NotAllowed(_))), "{read:?}");
        assert!(
            matches!(opened, Err(HostError::NotAllowed(_))),
            "{opened:?}"
        );
        assert!(matches!(used, Err(HostError::NotAllowed(_))), "{used:?}");
    }

    /// Issue 09: a key database that is a link out of the part's place
    /// gives no key, from a new handle or one given before.
    #[cfg(unix)]
    #[test]
    fn a_key_database_that_is_a_link_out_of_its_place_is_refused() {
        let home = Home::new();
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &home.env());
        move_behind_a_link(&home, ".test-agent/data.db", ".other/data.db");
        let place = home.sqlite_field("api_key", "secret", None);

        let (opened, used) =
            in_call(&plugin, &PartRef::agent("test-agent"), |state| {
                let given = state
                    .table()
                    .push(KeyHandle::new(place.clone()))
                    .expect("a handle");

                (
                    open(state, place.clone()).map(|_| ()),
                    fingerprint(state, &given),
                )
            });

        assert!(
            matches!(opened, Err(HostError::NotAllowed(_))),
            "{opened:?}"
        );
        assert!(matches!(used, Err(HostError::NotAllowed(_))), "{used:?}");
    }

    /// Issue 09: with a home folder that is a link, the key file is read
    /// as before: the link stays inside the part's place.
    #[cfg(unix)]
    #[test]
    fn a_key_file_through_a_home_folder_link_is_read() {
        let home = Home::new();
        let root = TempDir::new();
        let linked_home = root.path().join("home-link");
        std::os::unix::fs::symlink(home.folder.path(), &linked_home)
            .expect("a link");
        let env = Environment::new(linked_home.clone());
        let cache = TempDir::new();
        let engine =
            engine_with(&cache, MockHttpsSend::new(), MockKeyringRead::new());
        let plugin = load_keys_plugin(&engine, &env);
        let auth = linked_home
            .join(".test-agent/auth.json")
            .display()
            .to_string();
        let place = KeyPlace::JsonField(JsonField {
            file: auth.clone(),
            pointer: "/work/key".to_string(),
        });

        let (read, key) =
            in_call(&plugin, &PartRef::agent("test-agent"), |state| {
                let read = read_json_with_keys(state, &auth)
                    .map(|document| document.keys.len());
                let key = open(state, place)
                    .and_then(|handle| fingerprint(state, &handle));

                (read, key)
            });

        assert!(matches!(read, Ok(2)), "{read:?}");
        assert_eq!(key.expect("the key"), FINGERPRINT);
    }
}
