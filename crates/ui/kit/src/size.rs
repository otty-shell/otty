//! Fixed heights and widths so every widget lines up, in logical pixels.

/// `control-sm`: compact icon buttons in headers.
pub const CONTROL_SM: f32 = 24.0;
/// `control-md`: toolbar buttons, small buttons.
pub const CONTROL_MD: f32 = 28.0;
/// `control-lg`: form inputs and form buttons.
pub const CONTROL_LG: f32 = 34.0;
/// `row`: list, tree and session rows; menu items.
pub const ROW: f32 = 30.0;
/// Height of the header row of a data table (`.ot-table th { height: 32px }`).
pub const TABLE_HEADER: f32 = 32.0;
/// Height of a body row of a data table (`.ot-table td { height: 34px }`).
pub const TABLE_ROW: f32 = 34.0;
/// `tab`: top tab strip height.
pub const TAB: f32 = 34.0;
/// `titlebar`: window title bar.
pub const TITLEBAR: f32 = 38.0;
/// `statusbar`: status bar.
pub const STATUSBAR: f32 = 24.0;
/// Diameter of a target dot (`.ot-dot`).
pub const DOT: f32 = 7.0;
/// Height of a session group label (`.ot-group { height: 28px }`).
pub const GROUP: f32 = 28.0;
/// Left padding of a session row under its group label, so its title lines
/// up with the group name: padding, dot and gap (`padding-left: 23px`).
pub const SESSION_INDENT: f32 =
    crate::spacing::SPACE_3 + DOT + crate::spacing::SPACE_3;
/// Width of the chevron half of a split button (`width: 18px`).
pub const SPLIT_CHEVRON: f32 = 18.0;
/// Gap between items of the status bar (`.ot-statusbar { gap: 18px }`).
pub const STATUS_GAP: f32 = 18.0;
/// Height of a button inside the status bar (`.ot-status-btn`).
pub const STATUS_BUTTON: f32 = 20.0;
/// `rail`: widget rail width.
pub const RAIL: f32 = 48.0;
/// `rail-button`: rail button height.
pub const RAIL_BUTTON: f32 = 44.0;
/// `panel`: default left panel width; resizable.
pub const PANEL: f32 = 260.0;
/// Tree indent: extra left offset for each nesting level in a tree, as in
/// VS Code (`workbench.tree.indent`).
pub const TREE_INDENT: f32 = 8.0;
/// Logo height in the title bar.
pub const LOGO: f32 = 20.0;
/// Maximum width of a form page.
pub const FORM: f32 = 720.0;
/// Smallest width of a screen of the main area, side padding included. In less
/// room `ScreenArea` keeps this width and scrolls sideways. There is one number
/// for all screens, set by the one that needs the most, the Run container form:
/// 520 px of content and `space-7` side padding on each side. The widest row of
/// that form that can not give way is Restart, 367 px in Russian. At this width
/// a volume row leaves its two inputs 156 px each, the longest SELinux switch
/// (316 px in Russian) leaves its hint 196 px, and the footer keeps its hint
/// beside Cancel and Run on one or two lines.
pub const SCREEN_MIN: f32 = 520.0 + 2.0 * crate::spacing::SPACE_7;
/// Width of the 1px `line` rule between panes, panels and under the title bar.
pub const LINE: f32 = 1.0;
/// Width of the invisible zone beside a split line that the pointer can drag:
/// right of a vertical line, below a horizontal one. The other side stays free
/// because thin scrollbars sit there, right up to the line.
pub const SPLIT_GRAB: f32 = 4.0;
/// Width of a modal dialog.
pub const DIALOG: f32 = 420.0;
/// Width of a modal dialog that holds a whole form, such as Settings: a row
/// keeps its name and description beside a control as wide as a theme
/// selector.
pub const DIALOG_WIDE: f32 = 640.0;
/// Height of a pane header (`.pane-head { height: 30px }`).
pub const PANE_HEADER: f32 = 30.0;
/// Width of the title bar search button (`.tb-search { width: 480px }`).
pub const TITLE_SEARCH_WIDTH: f32 = 480.0;
/// Height of the title bar search button (`.tb-search { height: 26px }`).
pub const TITLE_SEARCH_HEIGHT: f32 = 26.0;
/// Height of an action tile on the empty card (`.big-action`).
pub const ACTION_TILE: f32 = 44.0;
/// Height of the floating note pill (`height: 30px` in the focus screen).
pub const FLOATING_NOTE: f32 = 30.0;
/// Width of the empty card (`.empty-card { width: 460px }`).
pub const EMPTY_CARD: f32 = 460.0;
/// Width of the logo slot on the empty card (`width: 72px`).
pub const EMPTY_LOGO_WIDTH: f32 = 72.0;
/// Height of the logo slot on the empty card (`height: 52px`).
pub const EMPTY_LOGO_HEIGHT: f32 = 52.0;
/// Width of the command palette (`.ot-palette { width: 560px }`).
pub const PALETTE: f32 = 560.0;
/// Height of the command palette input row (`.ot-palette-input`).
pub const PALETTE_INPUT: f32 = 40.0;
/// Height of a command palette entry (`.ot-palette-item`).
pub const PALETTE_ITEM: f32 = 32.0;
/// Width of a mode tab in the mode switcher (`.mode-tab { width: 30px }`).
pub const MODE_TAB_WIDTH: f32 = 30.0;
/// Height of a mode tab in the mode switcher (`.mode-tab { height: 26px }`).
pub const MODE_TAB_HEIGHT: f32 = 26.0;
/// Edge of the icon tile in a mode menu row (`.mm-ico { width: 22px }`).
pub const MODE_ICON_TILE: f32 = 22.0;
/// Width of the All modes menu (the `.mm` popover is 300px wide).
pub const MODE_MENU: f32 = 300.0;
/// Width of the key column of a key-value list (`.ot-insp-kv` columns).
pub const KEY_VALUE_KEY: f32 = 96.0;
/// Width below which a key-value list stacks each value under its key. It is
/// the key column, the gap and about 160px for values, so a two-column list
/// never leaves a value narrower than that.
pub const KEY_VALUE_STACK_BELOW: f32 = KEY_VALUE_KEY + 8.0 + 160.0;
/// Smallest width of the search field of a toolbar over a table; it shrinks
/// to it before any button moves into the toolbar's "⋯" menu.
pub const TABLE_SEARCH_MIN: f32 = 140.0;
/// Width of the search field of a toolbar over a table when there is room,
/// enough for a typed `key:value` (`width: 320px`).
pub const TABLE_SEARCH_MAX: f32 = 320.0;
/// Height of an inspector tab(`.ot-insp-tabs button { height: 30px }`).
pub const INSPECTOR_TAB: f32 = 30.0;
