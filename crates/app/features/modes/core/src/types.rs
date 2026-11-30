use otty_app_domain::mode::Mode;

/// Most modes that can be pinned besides Terminal (spec Decision 2).
pub(crate) const MAX_PINNED: usize = 4;

/// Modes pinned on first start and whenever the saved ones cannot be read.
pub const DEFAULT_PINNED: [Mode; 2] = [Mode::Containers, Mode::Agents];
