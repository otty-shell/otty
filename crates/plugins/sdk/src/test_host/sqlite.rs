//! SQLite fixture files, opened read-only as OTTY opens them, queried
//! with OTTY's rules: a statement that is not read-only and `ATTACH` are
//! refused.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{Connection, OpenFlags};

use crate::HostError;
use crate::sqlite::{Param, Value};

/// The most rows one query gives (spec "Host operations").
const MOST_ROWS: usize = 50_000;

/// What the authorizer refused, shared with the closure SQLite calls.
type Refused = Arc<Mutex<Option<String>>>;

/// The rows of one read-only `SELECT` on `database`.
pub(super) fn query(
    database: &str,
    sql: &str,
    params: &[Param],
) -> Result<Vec<Vec<Value>>, HostError> {
    let refused = Refused::default();
    let error_of = |error: rusqlite::Error| match lock(&refused).take() {
        Some(what) => HostError::NotAllowed(format!("{what} of {database}")),
        None => failed(error),
    };

    let mut connection = open(Path::new(database))?;
    guard(&mut connection, &refused)?;
    let statement = connection.prepare(sql).map_err(error_of)?;
    if !statement.readonly() {
        return Err(HostError::NotAllowed(format!("not read-only: {sql}")));
    }
    drop(statement);

    read_rows(&connection, sql, params)
}

pub(super) fn failed(error: rusqlite::Error) -> HostError {
    HostError::Failed(error.to_string())
}

/// Sets the authorizer of `connection`: it refuses `ATTACH`, noting it in
/// `refused`.
fn guard(
    connection: &mut Connection,
    refused: &Refused,
) -> Result<(), HostError> {
    let refused = Arc::clone(refused);

    let hook = move |context: AuthContext<'_>| match context.action {
        AuthAction::Attach { .. } => {
            *lock(&refused) = Some("ATTACH".to_string());

            Authorization::Deny
        },
        _ => Authorization::Allow,
    };

    connection.authorizer(Some(hook)).map_err(failed)
}

/// The rows of `sql`, at most [`MOST_ROWS`].
fn read_rows(
    connection: &Connection,
    sql: &str,
    params: &[Param],
) -> Result<Vec<Vec<Value>>, HostError> {
    let mut statement = connection.prepare(sql).map_err(failed)?;
    let columns = statement.column_count();
    let params = params.iter().map(sql_value);
    let mut rows = statement
        .query(rusqlite::params_from_iter(params))
        .map_err(failed)?;

    let mut found = Vec::new();
    while let Some(row) = rows.next().map_err(failed)? {
        if found.len() >= MOST_ROWS {
            return Err(HostError::TooBig(format!("{sql} gives more rows")));
        }
        let values = (0..columns)
            .map(|column| row.get_ref(column).map(value_of))
            .collect::<Result<Vec<_>, _>>()
            .map_err(failed)?;

        found.push(values);
    }

    Ok(found)
}

fn lock(refused: &Refused) -> MutexGuard<'_, Option<String>> {
    refused.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open(path: &Path) -> Result<Connection, HostError> {
    let flags =
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection =
        Connection::open_with_flags(path, flags).map_err(failed)?;
    connection
        .pragma_update(None, "query_only", true)
        .map_err(failed)?;

    Ok(connection)
}

fn sql_value(param: &Param) -> SqlValue {
    match param {
        Param::Null => SqlValue::Null,
        Param::Integer(number) => SqlValue::Integer(*number),
        Param::Real(number) => SqlValue::Real(*number),
        Param::Text(text) => SqlValue::Text(text.clone()),
        Param::Blob(bytes) => SqlValue::Blob(bytes.clone()),
    }
}

fn value_of(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => Value::Integer(number),
        ValueRef::Real(number) => Value::Real(number),
        ValueRef::Text(text) => {
            Value::Text(String::from_utf8_lossy(text).into_owned())
        },
        ValueRef::Blob(bytes) => Value::Blob(bytes.to_vec()),
    }
}
