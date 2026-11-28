//! Why a plugin part gave no answer, and the report the user copies for
//! the plugin's author (spec 2026-11-19-agent-plugins, "What the UI
//! shows"): it names the plugin, its version and repository, the part, the
//! call and the kind of error, never a value the part read. The kinds are
//! those of any domain; a domain turns what its parts answer they could
//! not read into a short tag of [`PluginFailureKind::CouldNotRead`].

use crate::plugin_part::PluginPart;

/// The kind of error of a call into a plugin part, without its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginFailureKind {
    /// The plugin trapped, used more than its memory, or could not start.
    Stopped,
    /// The call ran past its deadline and was stopped.
    TooSlow,
    /// The part is paused after three failed reads in a row, until Try
    /// again or a restart.
    Paused,
    /// The plugin made the plugin process stop: three times in a row, or
    /// once while it was loaded, so the plugin is paused (issue 01 of spec
    /// 2026-11-27-plugins-on-trust).
    CrashedProcess,
    /// OTTY could not reach the plugin process, or it stopped because of
    /// another plugin while the call ran; it starts again by itself.
    Unreachable,
    /// The part answered that it could not read, for the reason `0`, such
    /// as "host error: not found": a host operation refused, or a reason
    /// of the domain's contract.
    CouldNotRead(&'static str),
}

impl PluginFailureKind {
    /// The kind in plain English, as the log and the app write it.
    pub fn text(self) -> &'static str {
        match self {
            PluginFailureKind::Stopped => "the plugin stopped with an error",
            PluginFailureKind::TooSlow => "the plugin did not finish in time",
            PluginFailureKind::Paused => "paused after three failures in a row",
            PluginFailureKind::CrashedProcess => {
                "the plugin made the plugin process stop"
            },
            PluginFailureKind::Unreachable => {
                "OTTY could not reach the plugin process"
            },
            PluginFailureKind::CouldNotRead(_) => {
                "the plugin could not read what it needs"
            },
        }
    }
}

/// A read of a plugin part that gave no answer: the part, the call that
/// failed, such as `read-spend`, and the kind of error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginFailure {
    part: PluginPart,
    call: &'static str,
    kind: PluginFailureKind,
}

impl PluginFailure {
    /// The plugin part that failed.
    pub fn part(&self) -> &PluginPart {
        &self.part
    }

    /// The call that failed, as the contract names it, such as
    /// `read-spend`.
    pub fn call(&self) -> &'static str {
        self.call
    }

    /// The kind of error.
    pub fn kind(&self) -> PluginFailureKind {
        self.kind
    }

    /// The failure of the call `call` of `part`, of the kind `kind`.
    pub fn new(
        part: PluginPart,
        call: &'static str,
        kind: PluginFailureKind,
    ) -> Self {
        Self { part, call, kind }
    }

    /// The plain text report for the plugin's author: the plugin, its
    /// version and repository, the part, the call and the kind of error.
    /// It is in English and holds no key, token, path or text the part
    /// read.
    ///
    /// ```
    /// use otty_plugin_types::{PluginFailure, PluginFailureKind, PluginPart};
    ///
    /// let part = PluginPart::new(
    ///     "example",
    ///     "Example",
    ///     "0.4.0",
    ///     "https://github.com/otty-shell/otty-plugin-example",
    ///     "coder",
    /// );
    /// let failure =
    ///     PluginFailure::new(part, "read-spend", PluginFailureKind::TooSlow);
    ///
    /// assert!(failure.report().contains("Call: read-spend"));
    /// ```
    pub fn report(&self) -> String {
        let mut lines = vec![
            format!(
                "The plugin {} {} could not read.",
                self.part.name(),
                self.part.version()
            ),
            String::new(),
        ];
        lines.extend(self.part.report_lines());
        lines.push(format!("Call: {}", self.call));
        lines.push(match self.kind {
            PluginFailureKind::CouldNotRead(reason) => {
                format!("Error: {} ({reason})", self.kind.text())
            },
            _ => format!("Error: {}", self.kind.text()),
        });

        lines.join("\n")
    }
}
