//! SQLite fixture files, queried as OTTY queries them, with OTTY's own
//! operation of `otty-plugin-operations`: opened read-only, and a
//! statement that is not read-only and `ATTACH` are refused.

use otty_plugin_operations::{QUERY_TIMEOUT, SqlValue};

use crate::HostError;
use crate::sqlite::{Param, Value};

/// The rows of one read-only statement on `database`, with `params`
/// bound to its `?`s.
pub(super) fn query(
    database: &str,
    sql: &str,
    params: &[Param],
) -> Result<Vec<Vec<Value>>, HostError> {
    let params: Vec<SqlValue> = params.iter().map(sql_param).collect();

    let rows =
        otty_plugin_operations::query(database, sql, &params, QUERY_TIMEOUT)?;

    Ok(rows
        .into_iter()
        .map(|row| row.into_iter().map(sql_value).collect())
        .collect())
}

fn sql_param(param: &Param) -> SqlValue {
    match param {
        Param::Null => SqlValue::Null,
        Param::Integer(number) => SqlValue::Integer(*number),
        Param::Real(number) => SqlValue::Real(*number),
        Param::Text(text) => SqlValue::Text(text.clone()),
        Param::Blob(bytes) => SqlValue::Blob(bytes.clone()),
    }
}

fn sql_value(value: SqlValue) -> Value {
    match value {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(number) => Value::Integer(number),
        SqlValue::Real(number) => Value::Real(number),
        SqlValue::Text(text) => Value::Text(text),
        SqlValue::Blob(bytes) => Value::Blob(bytes),
    }
}
