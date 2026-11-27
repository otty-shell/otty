//! Made-up keys: their handles, fingerprints and JWT claims, as OTTY
//! gives them.

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD_INDIFFERENT;
use otty_plugin_manifest::{KeyPlace as Place, Permissions};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::test_host::files::io_error;
use crate::test_host::real_path::reachable_file;
use crate::test_host::{HostState, keyring, sqlite};
use crate::{HostError, JsonField, Key, KeyPlace, SqliteField};

/// SHA-256 of `key` without the spaces around it, lowercase hex, as OTTY
/// computes it.
pub(super) fn fingerprint(key: &str) -> String {
    Sha256::digest(key.trim().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The claims of `token` when it is a JWT: its middle part, decoded.
pub(super) fn jwt_claims(token: &str) -> Option<String> {
    let mut parts = token.trim().split('.');
    let (Some(_), Some(payload), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };

    let bytes = URL_SAFE_NO_PAD_INDIFFERENT.decode(payload).ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;

    claims.is_object().then(|| claims.to_string())
}

/// A handle to the key at `place`, which the part must declare.
pub(super) fn open(
    state: &mut HostState,
    permissions: &Permissions,
    place: &KeyPlace,
) -> Result<Key, HostError> {
    if !permissions.may_open_key(&permission_place(place)) {
        return Err(HostError::NotAllowed(format!("{place:?}")));
    }

    let real = reachable_place(state, permissions, place)?;
    let value = read_at(state, &real)?;

    Ok(state.add_key(value))
}

/// The key at `place` as the host reads it right now; a place with no key
/// or a blank one is not found.
pub(super) fn read_at(
    state: &HostState,
    place: &KeyPlace,
) -> Result<String, HostError> {
    let value = match place {
        KeyPlace::JsonField(field) => {
            json_field(Path::new(&field.file), &field.pointer)?
        },
        KeyPlace::EnvVar(name) => state
            .var(name)
            .map(str::to_string)
            .ok_or_else(|| HostError::NotFound(name.clone()))?,
        KeyPlace::Keyring(entry) => keyring::key_text(state, entry)?,
        KeyPlace::SqliteField(field) => sqlite::key_field(field)?,
    };

    if value.trim().is_empty() {
        return Err(HostError::NotFound(format!("{place:?}")));
    }
    Ok(value)
}

/// `place` with its key file or key database where it really is, when the
/// part with `permissions` may open a key there both as written and as it
/// really is, as OTTY checks it (issue 09 of spec
/// 2026-11-25-agents-review). A variable or a keyring entry stays as it
/// is.
fn reachable_place(
    state: &HostState,
    permissions: &Permissions,
    place: &KeyPlace,
) -> Result<KeyPlace, HostError> {
    let env = state.environment();
    let may_open = |permissions: &Permissions, path: &Path| {
        permissions.may_open_key(&permission_place(&at_path(place, path)))
    };

    let path = match place {
        KeyPlace::JsonField(field) => Path::new(&field.file),
        KeyPlace::SqliteField(field) => Path::new(&field.database),
        _ => return Ok(place.clone()),
    };
    let real = reachable_file(permissions, &env, path, may_open)?;

    Ok(at_path(place, &real))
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

/// The text at `pointer` of the JSON file `file`.
fn json_field(file: &Path, pointer: &str) -> Result<String, HostError> {
    let text =
        fs::read_to_string(file).map_err(|error| io_error(&error, file))?;
    let document: Value = serde_json::from_str(&text).map_err(|_| {
        HostError::Failed(format!("{} is not JSON", file.display()))
    })?;

    document
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            HostError::NotFound(format!("{} {pointer}", file.display()))
        })
}

/// `place` as the permissions name it.
fn permission_place(place: &KeyPlace) -> Place {
    match place {
        KeyPlace::JsonField(field) => Place::JsonField {
            file: PathBuf::from(&field.file),
            pointer: field.pointer.clone(),
        },
        KeyPlace::EnvVar(name) => Place::EnvVar(name.clone()),
        KeyPlace::Keyring(entry) => Place::Keyring {
            service: entry.service.clone(),
            user: entry.user.clone(),
            field: entry.pointer.clone(),
        },
        KeyPlace::SqliteField(field) => Place::SqliteField {
            database: PathBuf::from(&field.database),
            table: field.table.clone(),
            column: field.column.clone(),
            pointer: field.pointer.clone(),
        },
    }
}
