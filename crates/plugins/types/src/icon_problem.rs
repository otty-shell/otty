//! Why a plugin icon is refused (spec 2026-11-19-agent-plugins, "What a
//! plugin is"): the installer checks each icon, and the text of a refusal
//! is what Plugins mode shows.

use std::fmt;

/// The largest icon OTTY keeps.
pub const MAX_ICON_BYTES: u64 = 16 * 1024;

/// Why an icon is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconProblem {
    /// Larger than [`MAX_ICON_BYTES`].
    TooLarge,
    /// Not UTF-8 text.
    NotText,
    /// It holds a script or an event handler such as `onload`.
    Script,
    /// It holds an `<image>` or a `<foreignObject>`.
    EmbeddedContent,
    /// It links to something outside itself.
    ExternalLink(String),
    /// It does not parse as SVG.
    NotSvg(String),
}

impl fmt::Display for IconProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IconProblem::TooLarge => {
                write!(formatter, "is larger than {MAX_ICON_BYTES} bytes")
            },
            IconProblem::NotText => write!(formatter, "is not text"),
            IconProblem::Script => write!(formatter, "holds a script"),
            IconProblem::EmbeddedContent => {
                write!(formatter, "holds an embedded image or document")
            },
            IconProblem::ExternalLink(link) => {
                write!(formatter, "links to `{link}` outside itself")
            },
            IconProblem::NotSvg(reason) => {
                write!(formatter, "is not an SVG image: {reason}")
            },
        }
    }
}
