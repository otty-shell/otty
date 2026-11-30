//! `sqlite.query`: one read-only statement on a SQLite database, opened
//! read-only while the agent may be writing to it.
//!
//! Four guards keep it read-only and short: the database is opened with
//! `SQLITE_OPEN_READ_ONLY` and `PRAGMA query_only`; a statement that is
//! not read-only is refused; an authorizer refuses `ATTACH`; the query is
//! interrupted after [`QUERY_TIMEOUT`].

use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::types::{Value as SqliteValue, ValueRef};
use rusqlite::{Connection, ErrorCode, OpenFlags};

use crate::OperationError;

/// The most rows one query gives (spec "Host operations").
pub const MOST_ROWS: usize = 50_000;

/// How long one query may run (spec "Host operations").
pub const QUERY_TIMEOUT: Duration = Duration::from_secs(10);

/// What the authorizer refused, shared with the closure SQLite calls, for
/// the error the plugin gets.
type Refused = Arc<Mutex<Option<String>>>;

/// One SQL value: a parameter bound to a `?` of a statement, or a value
/// of a row, as the WIT `param` and `value` of `otty:host/sqlite` hold it.
#[derive(Debug, Clone, PartialEq)]
pub enum SqlValue {
    /// `NULL`.
    Null,
    /// A whole number.
    Integer(i64),
    /// A floating point number.
    Real(f64),
    /// Text; text that is not UTF-8 is read with its bad bytes replaced.
    Text(String),
    /// Bytes.
    Blob(Vec<u8>),
}

/// Why reading the rows stopped; [`operation_error`] puts it in the words
/// the plugin gets.
#[derive(Debug, thiserror::Error)]
enum QueryError {
    /// The statement could change the database.
    #[error("the statement is not read-only")]
    NotReadOnly,
    /// The statement gives more than [`MOST_ROWS`] rows.
    #[error("the statement gives more than {MOST_ROWS} rows")]
    TooManyRows,
    /// SQLite refused or stopped the statement.
    #[error("{0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// The rows of one read-only statement `sql` on the database `database`,
/// with `params` bound to its `?`s; at most [`MOST_ROWS`], stopped after
/// `timeout`, such as [`QUERY_TIMEOUT`].
///
/// ```
/// use otty_plugin_operations::{OperationError, QUERY_TIMEOUT, query};
///
/// let missing =
///     query("/no/such/otty-agent.db", "SELECT 1", &[], QUERY_TIMEOUT);
///
/// assert!(matches!(missing, Err(OperationError::Failed(_))));
/// ```
pub fn query(
    database: &str,
    sql: &str,
    params: &[SqlValue],
    timeout: Duration,
) -> Result<Vec<Vec<SqlValue>>, OperationError> {
    let refused = Refused::default();

    let mut connection = open(Path::new(database))?;
    guard(&mut connection, &refused)?;
    let stop = interrupt_after(&connection, timeout);
    let rows = read_rows(&connection, sql, params);
    drop(stop);

    rows.map_err(|error| {
        operation_error(&error, &refused, database, sql, timeout)
    })
}

/// The database at `path`, read-only, with `query_only` on.
fn open(path: &Path) -> Result<Connection, OperationError> {
    let flags =
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(path, flags)
        .map_err(|error| failed(&error))?;

    connection
        .pragma_update(None, "query_only", true)
        .map_err(|error| failed(&error))?;

    Ok(connection)
}

/// Sets the authorizer of `connection`: it refuses `ATTACH`, noting it in
/// `refused`.
fn guard(
    connection: &mut Connection,
    refused: &Refused,
) -> Result<(), OperationError> {
    let refused = Arc::clone(refused);

    let hook = move |context: AuthContext<'_>| match context.action {
        AuthAction::Attach { .. } => {
            *lock(&refused) = Some("ATTACH".to_string());

            Authorization::Deny
        },
        _ => Authorization::Allow,
    };

    connection
        .authorizer(Some(hook))
        .map_err(|error| failed(&error))
}

/// A guard that interrupts the query on `connection` once `timeout`
/// passed; dropping it first lets the query be.
fn interrupt_after(
    connection: &Connection,
    timeout: Duration,
) -> mpsc::Sender<()> {
    let handle = connection.get_interrupt_handle();
    let (stop, stopped) = mpsc::channel::<()>();

    let spawned = thread::Builder::new()
        .name("otty-plugin-sqlite-timeout".to_string())
        .spawn(move || {
            if stopped.recv_timeout(timeout) == Err(RecvTimeoutError::Timeout) {
                handle.interrupt();
            }
        });
    if spawned.is_err() {
        log::warn!("the timeout of a plugin's SQLite query could not start");
    }

    stop
}

/// The rows of `sql`, refused when it is not read-only.
fn read_rows(
    connection: &Connection,
    sql: &str,
    params: &[SqlValue],
) -> Result<Vec<Vec<SqlValue>>, QueryError> {
    let mut statement = connection.prepare(sql)?;
    if !statement.readonly() {
        return Err(QueryError::NotReadOnly);
    }

    let columns = statement.column_count();
    let params = params.iter().map(sql_value);
    let mut rows = statement.query(rusqlite::params_from_iter(params))?;

    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        if found.len() >= MOST_ROWS {
            return Err(QueryError::TooManyRows);
        }

        let values = (0..columns)
            .map(|column| row.get_ref(column).map(value_of))
            .collect::<Result<Vec<_>, _>>()?;
        found.push(values);
    }

    Ok(found)
}

/// `error` as an operation error.
fn operation_error(
    error: &QueryError,
    refused: &Refused,
    database: &str,
    sql: &str,
    timeout: Duration,
) -> OperationError {
    let refused = lock(refused).take();

    match (error, refused) {
        (QueryError::NotReadOnly, _) => {
            OperationError::NotAllowed(format!("not read-only: {sql}"))
        },
        (QueryError::TooManyRows, _) => OperationError::TooBig(format!(
            "{sql} gives more than {MOST_ROWS} rows"
        )),
        (QueryError::Sqlite(_), Some(what)) => {
            OperationError::NotAllowed(format!("{what} of {database}"))
        },
        (QueryError::Sqlite(error), None)
            if error.sqlite_error_code()
                == Some(ErrorCode::OperationInterrupted) =>
        {
            OperationError::TimedOut(format!(
                "a query of {database} ran past {} s",
                timeout.as_secs_f32()
            ))
        },
        (QueryError::Sqlite(error), None) => failed(error),
    }
}

fn lock(refused: &Refused) -> std::sync::MutexGuard<'_, Option<String>> {
    refused.lock().unwrap_or_else(PoisonError::into_inner)
}

fn sql_value(param: &SqlValue) -> SqliteValue {
    match param {
        SqlValue::Null => SqliteValue::Null,
        SqlValue::Integer(number) => SqliteValue::Integer(*number),
        SqlValue::Real(number) => SqliteValue::Real(*number),
        SqlValue::Text(text) => SqliteValue::Text(text.clone()),
        SqlValue::Blob(bytes) => SqliteValue::Blob(bytes.clone()),
    }
}

fn value_of(value: ValueRef<'_>) -> SqlValue {
    match value {
        ValueRef::Null => SqlValue::Null,
        ValueRef::Integer(number) => SqlValue::Integer(number),
        ValueRef::Real(number) => SqlValue::Real(number),
        ValueRef::Text(text) => {
            SqlValue::Text(String::from_utf8_lossy(text).into_owned())
        },
        ValueRef::Blob(bytes) => SqlValue::Blob(bytes.to_vec()),
    }
}

fn failed(error: &rusqlite::Error) -> OperationError {
    OperationError::Failed(error.to_string())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::testing::{TempDir, debug_err};

    const KEY: &str = "ex-made-up-key";

    struct Home {
        dir: TempDir,
    }

    impl Home {
        fn path(&self, relative: &str) -> PathBuf {
            self.dir.path().join(relative)
        }

        /// A home folder with `.alpha/agent.db`: a `session` table and a
        /// `credential` table that holds a key.
        fn new() -> Self {
            let home = Self {
                dir: TempDir::new(),
            };

            std::fs::create_dir_all(home.path(".alpha")).expect("folder");
            home.write(&format!(
                "CREATE TABLE session (id INTEGER PRIMARY KEY, title TEXT, \
                 tokens INTEGER, cost REAL, data BLOB);
                 INSERT INTO session VALUES (1, 'Fix the cart', 1200, 0.5, x'0102');
                 INSERT INTO session VALUES (2, 'Notes', NULL, NULL, NULL);
                 CREATE TABLE credential (id INTEGER PRIMARY KEY, value TEXT);
                 INSERT INTO credential VALUES (1, '{KEY}');"
            ));

            home
        }

        /// Runs `sql` on the database, as the agent writing to it.
        fn write(&self, sql: &str) {
            let connection =
                Connection::open(self.path(".alpha/agent.db")).expect("open");

            connection.execute_batch(sql).expect("written");
        }

        fn query_with(
            &self,
            sql: &str,
            params: &[SqlValue],
            timeout: Duration,
        ) -> Result<Vec<Vec<SqlValue>>, String> {
            let database = self.path(".alpha/agent.db").display().to_string();

            debug_err(query(&database, sql, params, timeout))
        }

        fn query(&self, sql: &str) -> Result<Vec<Vec<SqlValue>>, String> {
            self.query_with(sql, &[], QUERY_TIMEOUT)
        }
    }

    /// `rows` in debug form, to compare.
    fn shown(rows: Result<Vec<Vec<SqlValue>>, String>) -> String {
        format!("{rows:?}")
    }

    fn rows_of(rows: Vec<Vec<SqlValue>>) -> String {
        shown(Ok(rows))
    }

    fn refused_with(
        rows: Result<Vec<Vec<SqlValue>>, String>,
        variant: &str,
        text: &str,
    ) -> bool {
        rows.is_err_and(|error| {
            error.starts_with(&format!("{variant}(")) && error.contains(text)
        })
    }

    #[test]
    fn a_select_gives_its_rows_with_bound_params() {
        let home = Home::new();

        let rows = home.query_with(
            "SELECT id, title, tokens, cost, data FROM session WHERE id >= ?1 \
             ORDER BY id",
            &[SqlValue::Integer(1)],
            QUERY_TIMEOUT,
        );

        let expected = vec![
            vec![
                SqlValue::Integer(1),
                SqlValue::Text("Fix the cart".to_string()),
                SqlValue::Integer(1200),
                SqlValue::Real(0.5),
                SqlValue::Blob(vec![1, 2]),
            ],
            vec![
                SqlValue::Integer(2),
                SqlValue::Text("Notes".to_string()),
                SqlValue::Null,
                SqlValue::Null,
                SqlValue::Null,
            ],
        ];
        assert_eq!(shown(rows), rows_of(expected));
    }

    /// Issue 02 of spec 2026-11-27-plugins-on-trust: a column that holds a
    /// key comes back as its text, as any other column.
    #[test]
    fn a_column_that_holds_a_key_comes_back_as_text() {
        let home = Home::new();

        let rows = home.query("SELECT id, value FROM credential");

        assert_eq!(
            shown(rows),
            rows_of(vec![vec![
                SqlValue::Integer(1),
                SqlValue::Text(KEY.to_string())
            ]])
        );
    }

    #[test]
    fn a_write_statement_is_refused_and_changes_nothing() {
        let home = Home::new();

        let delete = home.query("DELETE FROM session");
        let create = home.query("CREATE TABLE other (id INTEGER)");

        assert!(refused_with(delete, "NotAllowed", "not read-only"));
        assert!(refused_with(create, "NotAllowed", "not read-only"));
        let left = home.query("SELECT count(*) FROM session");
        assert_eq!(shown(left), rows_of(vec![vec![SqlValue::Integer(2)]]));
    }

    #[test]
    fn attach_is_refused() {
        let home = Home::new();
        let other = home.path(".alpha/other.db").display().to_string();

        let attach = home.query(&format!("ATTACH DATABASE '{other}' AS other"));

        assert!(refused_with(attach, "NotAllowed", "ATTACH"));
    }

    #[test]
    fn a_slow_query_stops() {
        let home = Home::new();

        let rows = home.query_with(
            "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n) \
             SELECT count(*) FROM n",
            &[],
            Duration::from_millis(100),
        );

        assert!(refused_with(rows, "TimedOut", "ran past"));
    }

    #[test]
    fn more_rows_than_the_most_is_too_big() {
        let home = Home::new();

        let rows = home.query(&format!(
            "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n \
             WHERE x < {}) SELECT x FROM n",
            MOST_ROWS + 1
        ));

        assert!(refused_with(rows, "TooBig", "rows"));
    }
}
