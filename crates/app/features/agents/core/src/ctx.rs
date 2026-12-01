use std::path::Path;
use std::time::SystemTime;

use iced::{Point, Size};
use otty_agents::ProfileId;

/// What the agents feature reads from outside while it reduces: where the
/// pointer is and how big the main area is, so a menu opens at the pointer
/// and stays inside the main area; whether Terminal mode has a pane to
/// continue a session in a split; the folder of that pane, where the New
/// session dialog opens; the user's shell, which a command shown or copied
/// is written for; the time on the computer's clock, which tells what is
/// fresh and which the ages count up to; and a new random id, which a
/// profile the user adds gets. The binary builds it from the frame, the
/// terminal, the shell session, the clock and the system's randomness
/// before every intent. It borrows the folder and the shell from the
/// binary: the state copies them only when they changed, not on every
/// hover.
///
/// # Example
///
/// ```
/// use std::time::SystemTime;
///
/// use iced::{Point, Size};
/// use otty_agents::ProfileId;
/// use otty_app_agents::AgentsCtx;
///
/// let ctx = AgentsCtx {
///     cursor: Point::new(120.0, 300.0),
///     screen_size: Size::new(1200.0, 800.0),
///     has_local_pane: false,
///     local_folder: None,
///     shell: "/bin/zsh",
///     now: SystemTime::now(),
///     new_profile_id: ProfileId::new("6f0c1e2a"),
/// };
///
/// assert_eq!(ctx.cursor.x, 120.0);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct AgentsCtx<'a> {
    /// The last pointer position, measured from the top-left corner of the
    /// main area.
    pub cursor: Point,
    /// The size of the main area.
    pub screen_size: Size,
    /// Whether the tab in front of Terminal mode is a terminal tab on this
    /// computer with a focused pane: Continue in a split splits that pane.
    pub has_local_pane: bool,
    /// The folder of the focused pane of the tab in front, when that tab
    /// runs on this computer and the folder is known: the folder Files
    /// follows.
    pub local_folder: Option<&'a Path>,
    /// The path of the user's shell, such as `/usr/bin/fish`: a command
    /// the mode shows or copies is quoted for it.
    pub shell: &'a str,
    /// The time the intent is handled at.
    pub now: SystemTime,
    /// A new id no profile has: the id of a profile the Add profile
    /// dialog opened by this intent adds. The feature makes no random id
    /// itself.
    pub new_profile_id: ProfileId,
}
