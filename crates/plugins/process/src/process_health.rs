//! Whether the plugin process runs, as Plugins mode shows it: it may have
//! stopped too often, and wait for Restart plugins, or OTTY was updated
//! while it ran, and only a restart of OTTY runs the plugins again.

use std::sync::{Arc, Mutex, PoisonError};

use otty_plugin_types::ProcessStop;

/// The state of the plugin process, shared by OTTY's client and Plugins
/// mode. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct ProcessHealth {
    stop: Arc<Mutex<Option<ProcessStop>>>,
}

impl ProcessHealth {
    /// Why the process is started no more; `None` while it runs or may
    /// start.
    ///
    /// ```
    /// use otty_plugin_process::ProcessHealth;
    ///
    /// assert_eq!(ProcessHealth::default().stop(), None);
    /// ```
    pub fn stop(&self) -> Option<ProcessStop> {
        *self.stop.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets why the process is started no more, or that it may start.
    pub(crate) fn set_stop(&self, stop: Option<ProcessStop>) {
        *self.stop.lock().unwrap_or_else(PoisonError::into_inner) = stop;
    }

    /// A health that tells `stop`, for the tests of Plugins mode.
    #[cfg(any(test, feature = "fixtures"))]
    pub fn stopped(stop: ProcessStop) -> Self {
        let health = Self::default();
        health.set_stop(Some(stop));

        health
    }
}
