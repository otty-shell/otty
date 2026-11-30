//! How the host serves the operations of `otty:host@0.1.0` to the part
//! being called. A plugin has full access: no operation checks what the
//! part may reach (ADR 0002).
//!
//! Every operation works. The bodies of files, lines and SQLite are
//! `otty-plugin-operations`, whose plain values are turned into the
//! bindings' types here; HTTP, the keyring and `files.remove` live in
//! modules next to this one; `programs` and `terminal` are served in
//! modules of their own.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use otty_plugin_operations::{
    QUERY_TIMEOUT, SqlValue, read_lines, read_small_file,
};

use crate::calls::CallState;
use crate::operations;
use crate::operations::local_offset::local_offset_minutes;
use crate::operations::v0_1::otty::host::files::{Batch, FileInfo};
use crate::operations::v0_1::otty::host::http::{Request, Response};
use crate::operations::v0_1::otty::host::log::Level;
use crate::operations::v0_1::otty::host::sqlite::{Param, Value};
use crate::operations::v0_1::otty::host::types::HostError;
use crate::operations::v0_1::otty::host::{
    clock, env, files, http, keyring, log, sqlite, types,
};
use crate::operations::{OperationError, remove};

impl types::Host for CallState {
    /// Every error of an operation reaches the part as its `host-error`;
    /// none traps.
    fn convert_host_error(
        &mut self,
        error: OperationError,
    ) -> wasmtime::Result<HostError> {
        Ok(HostError::from(error))
    }
}

impl files::Host for CallState {
    fn list(&mut self, glob: String) -> Result<Vec<FileInfo>, OperationError> {
        list_files(&glob)
    }

    fn read(
        &mut self,
        path: String,
        max_bytes: u32,
    ) -> Result<Vec<u8>, OperationError> {
        read_small_file(&path, max_bytes)
    }

    fn read_lines(
        &mut self,
        path: String,
        offset: u64,
        max_bytes: u32,
        markers: Vec<Vec<u8>>,
    ) -> Result<Batch, OperationError> {
        let batch =
            read_lines(self.zstd_cursor(), &path, offset, max_bytes, &markers)?;

        let (lines, next_offset, skipped, at_end) = batch.into_parts();

        Ok(Batch {
            lines,
            next_offset,
            skipped,
            at_end,
        })
    }

    fn remove(&mut self, path: String) -> Result<(), OperationError> {
        remove::remove(Path::new(&path))
    }
}

impl sqlite::Host for CallState {
    fn query(
        &mut self,
        database: String,
        sql: String,
        params: Vec<Param>,
    ) -> Result<Vec<Vec<Value>>, OperationError> {
        let params: Vec<SqlValue> = params.into_iter().map(sql_param).collect();

        let rows = otty_plugin_operations::query(
            &database,
            &sql,
            &params,
            QUERY_TIMEOUT,
        )?;

        Ok(rows
            .into_iter()
            .map(|row| row.into_iter().map(sql_value).collect())
            .collect())
    }
}

impl http::Host for CallState {
    fn send(&mut self, request: Request) -> Result<Response, OperationError> {
        operations::http::send(self, request)
    }
}

impl keyring::Host for CallState {
    fn read(
        &mut self,
        service: String,
        user: String,
    ) -> Result<Option<String>, OperationError> {
        operations::keyring::read(self, &service, &user)
    }
}

impl env::Host for CallState {
    fn var(&mut self, name: String) -> Option<String> {
        self.env().var(&name).map(str::to_string)
    }

    fn home(&mut self) -> String {
        self.env().home().display().to_string()
    }

    fn language(&mut self) -> String {
        self.outside().language()
    }
}

impl clock::Host for CallState {
    fn now_ms(&mut self) -> i64 {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();

        i64::try_from(since_epoch.as_millis()).unwrap_or(i64::MAX)
    }

    fn local_offset_minutes(&mut self, at_ms: i64) -> i32 {
        local_offset_minutes(at_ms)
    }
}

impl log::Host for CallState {
    fn write(&mut self, level: Level, text: String) {
        let level = match level {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        };

        self.log().push(format!("[{level}] {text}\n").as_bytes());
    }
}

/// The files whose paths match `glob`, as the bindings' file infos.
pub(crate) fn list_files(glob: &str) -> Result<Vec<FileInfo>, OperationError> {
    let found = otty_plugin_operations::list(glob)?;

    Ok(found
        .into_iter()
        .map(|info| {
            let (path, size, changed_ms) = info.into_parts();

            FileInfo {
                path,
                size,
                changed_ms,
            }
        })
        .collect())
}

fn sql_param(param: Param) -> SqlValue {
    match param {
        Param::Null => SqlValue::Null,
        Param::Integer(number) => SqlValue::Integer(number),
        Param::Real(number) => SqlValue::Real(number),
        Param::Text(text) => SqlValue::Text(text),
        Param::Blob(bytes) => SqlValue::Blob(bytes),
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
