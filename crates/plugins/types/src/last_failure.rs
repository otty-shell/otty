//! The last call of a plugin part that failed, kept for the part's card
//! in Plugins mode (issue 19), where plugin authors look.

use std::time::SystemTime;

use crate::plugin_failure::PluginFailure;

/// The last call of a plugin part that failed: the call and the kind of
/// error, never a value, a key or session text, and when it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastFailure {
    failure: PluginFailure,
    at: SystemTime,
}

impl LastFailure {
    /// The failure: the part, the call and the kind, with the report for
    /// the plugin's author.
    pub fn failure(&self) -> &PluginFailure {
        &self.failure
    }

    /// When it failed.
    pub fn at(&self) -> SystemTime {
        self.at
    }

    /// The call `failure`, which failed at `at`: as a part's health keeps
    /// it, and as a snapshot of it for Plugins mode copies it.
    ///
    /// ```
    /// use std::time::SystemTime;
    ///
    /// use otty_plugin_types::{
    ///     LastFailure, PluginFailure, PluginFailureKind, PluginPart,
    /// };
    ///
    /// let part = PluginPart::new("example", "Example", "0.1.0", "", "coder");
    /// let failure =
    ///     PluginFailure::new(part, "read-usage", PluginFailureKind::TooSlow);
    ///
    /// let last = LastFailure::new(failure, SystemTime::UNIX_EPOCH);
    ///
    /// assert_eq!(last.at(), SystemTime::UNIX_EPOCH);
    /// ```
    pub fn new(failure: PluginFailure, at: SystemTime) -> Self {
        Self { failure, at }
    }
}
