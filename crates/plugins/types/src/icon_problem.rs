//! Why a plugin icon is refused (spec 2026-11-19-agent-plugins, "What a
//! plugin is"): the installer checks each icon, and the text of a refusal
//! is what Plugins mode shows.

/// The largest icon OTTY keeps.
pub const MAX_ICON_BYTES: u64 = 16 * 1024;

/// Why an icon is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IconProblem {
    /// Larger than [`MAX_ICON_BYTES`].
    #[error("is larger than {MAX_ICON_BYTES} bytes")]
    TooLarge,
    /// Not UTF-8 text.
    #[error("is not text")]
    NotText,
    /// It holds a script or an event handler such as `onload`.
    #[error("holds a script")]
    Script,
    /// It holds an `<image>` or a `<foreignObject>`.
    #[error("holds an embedded image or document")]
    EmbeddedContent,
    /// It links to something outside itself.
    #[error("links to `{0}` outside itself")]
    ExternalLink(String),
    /// It does not parse as SVG.
    #[error("is not an SVG image: {0}")]
    NotSvg(String),
}
