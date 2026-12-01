//! Why OTTY starts the plugin process no more, as Plugins mode shows it
//! with Restart plugins (issue 01 of spec 2026-11-27-plugins-on-trust).

/// Why OTTY starts the plugin process no more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessStop {
    /// It stopped three times within five minutes with no plugin to
    /// blame; Restart plugins starts it again.
    TooOften,
    /// The binary on disk is another build than the OTTY that runs, as
    /// after an update; OTTY must be restarted.
    OttyUpdated,
}
