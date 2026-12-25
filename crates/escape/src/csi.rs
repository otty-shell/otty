use log::debug;
use otty_vte::CsiParam;

use crate::attributes::CharacterAttribute;
use crate::color::{Color, StdColor, parse_sgr_color};
use crate::cursor::{CursorShape, CursorStyle};
use crate::keyboard::{
    KeyboardMode, KeyboardModeApplyBehavior, ModifyOtherKeysState,
};
use crate::mode::{ClearMode, LineClearMode, Mode, PrivateMode, TabClearMode};
use crate::parser::ParserState;
use crate::{Action, EscapeActor, NamedPrivateMode};

#[inline]
pub(crate) fn perform<A: EscapeActor>(
    actor: &mut A,
    state: &mut ParserState,
    raw_params: &[CsiParam],
    params_truncated: bool,
    byte: u8,
) {
    if params_truncated {
        return unexpected(raw_params, byte);
    }

    let fallback = || unexpected(raw_params, byte);

    use CsiParam::*;

    match (byte, raw_params) {
        // DECSET (CSI ? Pm h) and SM (CSI Pm h)
        (b'h', params) => handle_set_mode(actor, params, fallback),
        // DECRST (CSI ? Pm l) and RM (CSI Pm l)
        (b'l', params) => handle_reset_mode(actor, params, fallback),
        // xterm modifyOtherKeys state report.
        (b'm', [P(b'?'), Integer(4), ..]) => {
            actor.handle(Action::ReportModifyOtherKeysState)
        },
        // xterm modifyOtherKeys state set.
        (b'm', [P(b'>'), Integer(4), _, mode, ..]) => {
            handle_set_xterm_modify_other_keys_state(actor, mode, fallback)
        },
        // Private forms, such as a reset of modifyOtherKeys, are no style.
        (b'm', [P(b'<' | b'=' | b'>' | b'?'), ..]) => fallback(),
        // SGR (CSI Pm m) Reset
        (b'm', []) => actor.handle(Action::SGR(CharacterAttribute::Reset)),
        // SGR (CSI Pm m) Set
        (b'm', params) => handle_set_sgr_attribute(actor, params, fallback),
        // DECSTR (CSI ! p)
        (b'p', [P(b'!')]) => {
            actor.end_sync();
            actor.handle(Action::SoftReset);
        },
        (b'p', params) => handle_report_mode(actor, params, fallback),
        // DECRQM (CSI [ ? ] Ps $ p): [https://vt100.net/docs/vt510-rm/DECRQM.html]
        // DECSCUSR (CSI Ps SP q)
        (b'q', params) => handle_set_cursor_style(actor, params, fallback),
        // SCORC (CSI u)
        (b'u', []) => actor.handle(Action::RestoreCursorPosition),
        // Handle Kitty keyboard protocol: [https://sw.kovidgoyal.net/kitty/keyboard-protocol]
        (b'u', params) => handle_keyboard_mode(actor, params, fallback),
        // DECST8C (CSI ? 5 W)
        (b'W', [P(b'?'), Integer(5)]) => actor.handle(Action::SetTabs(8)),
        // ICH (CSI Ps @)
        (b'@', params) => handle_insert_blank(actor, params, fallback),
        // CUU (CSI Ps A)
        (b'A', params) => handle_cursor_up(actor, params, fallback),
        // CUD (CSI Ps B)
        (b'B', params) => handle_cursor_down(actor, params, fallback),
        // VPR (CSI Ps e)
        (b'e', params) => {
            handle_vertical_position_relative(actor, params, fallback)
        },
        // REP (CSI Ps b)
        (b'b', params) => {
            handle_repeat_preceding_character(actor, state, params, fallback)
        },
        // CUF (CSI Ps C)
        (b'C', params) => handle_cursor_forward(actor, params, fallback),
        // HPR (CSI Ps a)
        (b'a', params) => handle_cursor_forward(actor, params, fallback),
        // DA1/DA2 (CSI Ps c)
        (b'c', params) => handle_identify_terminal(actor, params, fallback),
        // CUB (CSI Ps D)
        (b'D', params) => handle_cursor_backward(actor, params, fallback),
        // VPA (CSI Ps d)
        (b'd', params) => {
            handle_vertical_position_absolute(actor, params, fallback)
        },
        // CNL (CSI Ps E)
        (b'E', params) => handle_cursor_next_line(actor, params, fallback),
        // CPL (CSI Ps F)
        (b'F', params) => handle_cursor_preceding_line(actor, params, fallback),
        // CHA (CSI Ps G)
        (b'G', params) => {
            handle_cursor_horizontal_absolute(actor, params, fallback)
        },
        // HPA (CSI Ps `)
        (b'`', params) => {
            handle_character_position_absolute(actor, params, fallback)
        },
        // TBC (CSI Ps g)
        (b'g', params) => handle_tab_clear(actor, params, fallback),
        // CUP (CSI Ps ; Ps H)
        (b'H', params) => {
            handle_horizontal_and_vertical_position(actor, params, fallback)
        },
        // HVP (CSI Ps ; Ps f)
        (b'f', params) => {
            handle_horizontal_and_vertical_position(actor, params, fallback)
        },
        // CHT (CSI Ps I)
        (b'I', params) => {
            handle_cursor_horizontal_tabulation(actor, params, fallback)
        },
        // ED (CSI Ps J)
        (b'J', params) => handle_erase_display(actor, params, fallback),
        // EL (CSI Ps K)
        (b'K', params) => handle_erase_line(actor, params, fallback),
        // IL (CSI Ps L)
        (b'L', params) => handle_insert_line(actor, params, fallback),
        // DL (CSI Ps M)
        (b'M', params) => handle_delete_line(actor, params, fallback),
        // DSR (CSI Ps n)
        (b'n', params) => handle_device_status_report(actor, params, fallback),
        // DCH (CSI Ps P)
        (b'P', params) => handle_delete_character(actor, params, fallback),
        // DECSTBM (CSI Ps ; Ps r)
        (b'r', params) => handle_set_scrolling_region(actor, params, fallback),
        // SU (CSI Ps S)
        (b'S', params) => handle_scroll_up(actor, params, fallback),
        // SCOSC (CSI s)
        (b's', ..) => actor.handle(Action::SaveCursorPosition),
        // SD (CSI Ps T)
        (b'T', params) => handle_scroll_down(actor, params, fallback),
        // Window manipulation (CSI Ps t) sequences.
        (b't', params) => handle_window_manipulation(actor, params, fallback),
        // ECH (CSI Ps X)
        (b'X', params) => handle_erase_characters(actor, params, fallback),
        // CBT (CSI Ps Z)
        (b'Z', params) => {
            handle_cursor_backward_tabulation(actor, params, fallback)
        },
        _ => fallback(),
    }
}

fn handle_set_mode<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [P(b'?'), rest @ ..] => {
            for param in rest {
                match param.as_integer() {
                    Some(mode) => {
                        let mode = PrivateMode::from_raw(mode as u16);
                        if mode
                            == PrivateMode::Named(NamedPrivateMode::SyncUpdate)
                        {
                            actor.begin_sync();
                        }

                        actor.handle(Action::SetPrivateMode(mode));
                    },
                    None => fallback(),
                }
            }
        },
        params => {
            for param in params {
                match param.as_integer() {
                    Some(mode) => {
                        let mode = Mode::from_raw(mode as u16);
                        actor.handle(Action::SetMode(mode));
                    },
                    None => fallback(),
                }
            }
        },
    }
}

fn handle_reset_mode<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [P(b'?'), rest @ ..] => {
            for param in rest {
                match param.as_integer() {
                    Some(mode) => {
                        let mode = PrivateMode::from_raw(mode as u16);
                        if mode
                            == PrivateMode::Named(NamedPrivateMode::SyncUpdate)
                        {
                            actor.end_sync();
                        }

                        actor.handle(Action::UnsetPrivateMode(mode));
                    },
                    None => fallback(),
                }
            }
        },
        params => {
            for param in params {
                match param.as_integer() {
                    Some(mode) => {
                        let mode = Mode::from_raw(mode as u16);
                        actor.handle(Action::UnsetMode(mode));
                    },
                    None => fallback(),
                }
            }
        },
    }
}

fn handle_report_mode<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [P(b'$')] => actor.handle(Action::ReportMode(Mode::from_raw(0))),
        [Integer(mode), P(b'$')] => {
            actor.handle(Action::ReportMode(Mode::from_raw(*mode as u16)));
        },
        [P(b'?'), P(b'$')] => {
            actor.handle(Action::ReportPrivateMode(PrivateMode::from_raw(0)))
        },
        [P(b'?'), Integer(mode), P(b'$')] => actor.handle(
            Action::ReportPrivateMode(PrivateMode::from_raw(*mode as u16)),
        ),
        _ => fallback(),
    }
}

fn handle_set_xterm_modify_other_keys_state<A, F>(
    actor: &mut A,
    mode: &CsiParam,
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    let mode = match mode {
        Integer(0) => ModifyOtherKeysState::Reset,
        Integer(1) => ModifyOtherKeysState::EnableExceptWellDefined,
        Integer(2) => ModifyOtherKeysState::EnableAll,
        _ => return fallback(),
    };

    actor.handle(Action::SetModifyOtherKeysState(mode));
}

fn handle_set_cursor_style<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    let shape = match params {
        [] => 0,
        [Integer(shape)] => *shape,
        [Integer(shape), ..] => *shape,
        _ => return fallback(),
    };

    let style = parse_cursor_style(shape);
    actor.handle(Action::SetCursorStyle(style));
}

fn handle_keyboard_mode<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [P(b'?'), ..] => {
            actor.handle(Action::ReportKeyboardMode);
        },
        [
            P(b'='),
            Integer(raw_mode),
            P(b';'),
            Integer(raw_behavior),
            ..,
        ] => {
            let mode = KeyboardMode::from_bits_truncate(*raw_mode as u8);
            let behavior = match raw_behavior {
                3 => KeyboardModeApplyBehavior::Difference,
                2 => KeyboardModeApplyBehavior::Union,
                _ => KeyboardModeApplyBehavior::Replace,
            };

            actor.handle(Action::SetKeyboardMode(mode, behavior));
        },
        [P(b'>'), Integer(mode), ..] => {
            let mode = KeyboardMode::from_bits_truncate(*mode as u8);
            actor.handle(Action::PushKeyboardMode(mode));
        },
        [P(b'<'), Integer(count), ..] => {
            let count = if *count > 1 { *count } else { 1 } as u16;
            actor.handle(Action::PopKeyboardModes(count));
        },
        _ => fallback(),
    }
}

/// Read the only parameter of a command that takes a count.
///
/// A count that is left out means 1, and so does 0. Terminal sizes are `u16`,
/// so a larger count stops at `u16::MAX`.
fn count_param(params: &[CsiParam]) -> Option<u16> {
    match params {
        [] => Some(1),
        [CsiParam::Integer(count)] => {
            Some((*count).clamp(1, i64::from(u16::MAX)) as u16)
        },
        _ => None,
    }
}

fn handle_insert_blank<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::InsertBlank(count.into())),
        None => fallback(),
    }
}

fn handle_cursor_up<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(rows) => actor.handle(Action::MoveUp {
            rows: rows.into(),
            carrage_return_needed: false,
        }),
        None => fallback(),
    }
}

fn handle_cursor_down<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(rows) => actor.handle(Action::MoveDown {
            rows: rows.into(),
            carrage_return_needed: false,
        }),
        None => fallback(),
    }
}

fn handle_vertical_position_relative<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(rows) => actor.handle(Action::MoveRowsForward(rows.into())),
        None => fallback(),
    }
}

fn handle_repeat_preceding_character<A, F>(
    actor: &mut A,
    state: &mut ParserState,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    let Some(count) = count_param(params) else {
        return fallback();
    };

    let Some(c) = state.last_preceding_char else {
        debug!("tried to repeat with no preceding char");
        return;
    };

    for _ in 0..count {
        actor.handle(Action::Print(c));
    }
}

fn handle_cursor_forward<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::MoveForward(count.into())),
        None => fallback(),
    }
}

fn handle_identify_terminal<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [] => actor.handle(Action::IdentifyTerminal(None)),
        [P(b'>')] => actor.handle(Action::IdentifyTerminal(Some('>'))),
        [Integer(attr)] => {
            actor.handle(Action::IdentifyTerminal(char::from_u32(*attr as u32)))
        },
        _ => fallback(),
    }
}

fn handle_cursor_backward<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::MoveBackward(count.into())),
        None => fallback(),
    }
}

fn handle_vertical_position_absolute<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [] => actor.handle(Action::GotoRow(0)),
        [Integer(line_num)] => {
            actor.handle(Action::GotoRow(cursor_index(*line_num).into()));
        },
        _ => fallback(),
    }
}

fn handle_cursor_next_line<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(rows) => actor.handle(Action::MoveDown {
            rows: rows.into(),
            carrage_return_needed: true,
        }),
        None => fallback(),
    }
}

fn handle_cursor_preceding_line<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(rows) => actor.handle(Action::MoveUp {
            rows: rows.into(),
            carrage_return_needed: true,
        }),
        None => fallback(),
    }
}

fn handle_cursor_horizontal_absolute<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [] => actor.handle(Action::GotoColumn(0)),
        [Integer(column_num)] => {
            actor.handle(Action::GotoColumn(cursor_index(*column_num).into()));
        },
        _ => fallback(),
    }
}

fn handle_character_position_absolute<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [] => actor.handle(Action::GotoColumn(0)),
        [Integer(column_num)] => {
            actor.handle(Action::GotoColumn(cursor_index(*column_num).into()));
        },
        _ => fallback(),
    }
}

fn handle_tab_clear<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [] => actor.handle(Action::ClearTabs(TabClearMode::Current)),
        [Integer(mode)] => match mode {
            0 => actor.handle(Action::ClearTabs(TabClearMode::Current)),
            3 => actor.handle(Action::ClearTabs(TabClearMode::All)),
            _ => fallback(),
        },
        _ => fallback(),
    }
}

fn handle_horizontal_and_vertical_position<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    // A row or column that is left out means 1, and so does 0.
    let (row, column) = match params {
        [] | [P(b';')] => (1, 1),
        [Integer(row)] | [Integer(row), P(b';')] => (*row, 1),
        [P(b';'), Integer(column)] => (1, *column),
        [Integer(row), P(b';'), Integer(column)] => (*row, *column),
        _ => return fallback(),
    };

    actor.handle(Action::Goto(
        cursor_index(row).into(),
        cursor_index(column).into(),
    ));
}

fn handle_cursor_horizontal_tabulation<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::MoveForwardTabs(count)),
        None => fallback(),
    }
}

fn handle_erase_display<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [] => actor.handle(Action::ClearScreen(ClearMode::Below)),
        [Integer(mode)] => match mode {
            0 => actor.handle(Action::ClearScreen(ClearMode::Below)),
            1 => actor.handle(Action::ClearScreen(ClearMode::Above)),
            2 => actor.handle(Action::ClearScreen(ClearMode::All)),
            3 => actor.handle(Action::ClearScreen(ClearMode::Saved)),
            _ => fallback(),
        },
        _ => fallback(),
    }
}

fn handle_erase_line<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [] => actor.handle(Action::ClearLine(LineClearMode::Right)),
        [Integer(mode)] => match mode {
            0 => actor.handle(Action::ClearLine(LineClearMode::Right)),
            1 => actor.handle(Action::ClearLine(LineClearMode::Left)),
            2 => actor.handle(Action::ClearLine(LineClearMode::All)),
            _ => fallback(),
        },
        _ => fallback(),
    }
}

fn handle_insert_line<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::InsertBlankLines(count.into())),
        None => fallback(),
    }
}

fn handle_delete_line<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::DeleteLines(count.into())),
        None => fallback(),
    }
}

fn handle_device_status_report<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [] => actor.handle(Action::ReportDeviceStatus(0)),
        [Integer(report)] => {
            actor.handle(Action::ReportDeviceStatus(*report as usize))
        },
        _ => fallback(),
    }
}

fn handle_delete_character<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::DeleteChars(count.into())),
        None => fallback(),
    }
}

fn handle_set_scrolling_region<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    // An edge that is left out, or is 0, is the edge of the screen.
    let (top, bottom) = match params {
        [] | [P(b';')] => (1, 0),
        [Integer(top)] | [Integer(top), P(b';')] => (*top, 0),
        [P(b';'), Integer(bottom)] => (1, *bottom),
        [Integer(top), P(b';'), Integer(bottom)] => (*top, *bottom),
        _ => return fallback(),
    };

    actor.handle(Action::SetScrollingRegion(
        top.max(1) as usize,
        (bottom > 0).then_some(bottom as usize),
    ));
}

fn handle_scroll_up<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::ScrollUp(count.into())),
        None => fallback(),
    }
}

fn handle_scroll_down<A, F>(actor: &mut A, params: &[CsiParam], fallback: F)
where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::ScrollDown(count.into())),
        None => fallback(),
    }
}

fn handle_window_manipulation<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    match params {
        [Integer(id)] => match *id {
            14 => actor.handle(Action::RequestTextAreaSizeByPixels),
            18 => actor.handle(Action::RequestTextAreaSizeByChars),
            22 => actor.handle(Action::PushWindowTitle),
            23 => actor.handle(Action::PopWindowTitle),
            _ => fallback(),
        },
        _ => fallback(),
    }
}

fn handle_erase_characters<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::EraseChars(count.into())),
        None => fallback(),
    }
}

fn handle_cursor_backward_tabulation<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    match count_param(params) {
        Some(count) => actor.handle(Action::MoveBackwardTabs(count)),
        None => fallback(),
    }
}

fn handle_set_sgr_attribute<A, F>(
    actor: &mut A,
    params: &[CsiParam],
    fallback: F,
) where
    A: EscapeActor,
    F: Fn(),
{
    use CsiParam::*;

    let mut fields = params.split(|param| *param == P(b';'));

    while let Some(field) = fields.next() {
        let attr = match field {
            // An empty field means 0.
            [] => Some(CharacterAttribute::Reset),
            [Integer(code @ (38 | 48 | 58))] => {
                let color = match fields.clone().next() {
                    // xterm also accepts `38;5:196` and `38;2:255:0:0`.
                    Some(field) if field.contains(&P(b':')) => {
                        fields.next();
                        parse_colon_color(field)
                    },
                    _ => {
                        let mut values = fields.by_ref().map(field_value);
                        parse_sgr_color(&mut values)
                    },
                };

                color.and_then(|color| color_attribute(*code, color))
            },
            [Integer(code)] => simple_attribute(*code),
            [Integer(4), P(b':'), Integer(style)] => underline_style(*style),
            [Integer(code), P(b':'), subparams @ ..] => {
                parse_colon_color(subparams)
                    .and_then(|color| color_attribute(*code, color))
            },
            _ => None,
        };

        if let Some(attr) = attr {
            actor.handle(Action::SGR(attr));
        } else {
            fallback()
        }
    }
}

/// The number in a field between two separators. An empty field means 0, and
/// a field that is no number has no value.
fn field_value(field: &[CsiParam]) -> Option<i64> {
    match field {
        [] => Some(0),
        [CsiParam::Integer(value)] => Some(*value),
        _ => None,
    }
}

/// Parse the colon-separated part of a color, such as `2::255:0:0` of
/// `CSI 38:2::255:0:0 m` or of `CSI 38;2::255:0:0 m`.
fn parse_colon_color(subparams: &[CsiParam]) -> Option<Color> {
    let mut fields = subparams.split(|param| *param == CsiParam::P(b':'));

    let kind = fields.next().and_then(field_value);
    // With five fields the second one is a color space. OTTY has only one.
    let has_color_space = kind == Some(2) && fields.clone().count() >= 4;
    if has_color_space {
        fields.next();
    }

    let mut values = std::iter::once(kind).chain(fields.map(field_value));
    parse_sgr_color(&mut values)
}

fn color_attribute(code: i64, color: Color) -> Option<CharacterAttribute> {
    match code {
        38 => Some(CharacterAttribute::Foreground(color)),
        48 => Some(CharacterAttribute::Background(color)),
        58 => Some(CharacterAttribute::UnderlineColor(Some(color))),
        _ => None,
    }
}

/// The underline of `CSI 4 : style m`.
fn underline_style(style: i64) -> Option<CharacterAttribute> {
    match style {
        0 => Some(CharacterAttribute::CancelUnderline),
        1 => Some(CharacterAttribute::Underline),
        2 => Some(CharacterAttribute::DoubleUnderline),
        3 => Some(CharacterAttribute::Undercurl),
        4 => Some(CharacterAttribute::DottedUnderline),
        5 => Some(CharacterAttribute::DashedUnderline),
        _ => None,
    }
}

/// The attribute of an SGR code that takes no more values.
fn simple_attribute(code: i64) -> Option<CharacterAttribute> {
    match code {
        0 => Some(CharacterAttribute::Reset),
        1 => Some(CharacterAttribute::Bold),
        2 => Some(CharacterAttribute::Dim),
        3 => Some(CharacterAttribute::Italic),
        4 => Some(CharacterAttribute::Underline),
        5 => Some(CharacterAttribute::BlinkSlow),
        6 => Some(CharacterAttribute::BlinkFast),
        7 => Some(CharacterAttribute::Reverse),
        8 => Some(CharacterAttribute::Hidden),
        9 => Some(CharacterAttribute::Strike),
        21 => Some(CharacterAttribute::CancelBold),
        22 => Some(CharacterAttribute::CancelBoldDim),
        23 => Some(CharacterAttribute::CancelItalic),
        24 => Some(CharacterAttribute::CancelUnderline),
        25 => Some(CharacterAttribute::CancelBlink),
        27 => Some(CharacterAttribute::CancelReverse),
        28 => Some(CharacterAttribute::CancelHidden),
        29 => Some(CharacterAttribute::CancelStrike),
        30 => Some(CharacterAttribute::Foreground(Color::Std(StdColor::Black))),
        31 => Some(CharacterAttribute::Foreground(Color::Std(StdColor::Red))),
        32 => Some(CharacterAttribute::Foreground(Color::Std(StdColor::Green))),
        33 => {
            Some(CharacterAttribute::Foreground(Color::Std(StdColor::Yellow)))
        },
        34 => Some(CharacterAttribute::Foreground(Color::Std(StdColor::Blue))),
        35 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::Magenta,
        ))),
        36 => Some(CharacterAttribute::Foreground(Color::Std(StdColor::Cyan))),
        37 => Some(CharacterAttribute::Foreground(Color::Std(StdColor::White))),
        39 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::Foreground,
        ))),
        40 => Some(CharacterAttribute::Background(Color::Std(StdColor::Black))),
        41 => Some(CharacterAttribute::Background(Color::Std(StdColor::Red))),
        42 => Some(CharacterAttribute::Background(Color::Std(StdColor::Green))),
        43 => {
            Some(CharacterAttribute::Background(Color::Std(StdColor::Yellow)))
        },
        44 => Some(CharacterAttribute::Background(Color::Std(StdColor::Blue))),
        45 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::Magenta,
        ))),
        46 => Some(CharacterAttribute::Background(Color::Std(StdColor::Cyan))),
        47 => Some(CharacterAttribute::Background(Color::Std(StdColor::White))),
        49 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::Background,
        ))),
        59 => Some(CharacterAttribute::UnderlineColor(None)),
        90 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::BrightBlack,
        ))),
        91 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::BrightRed,
        ))),
        92 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::BrightGreen,
        ))),
        93 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::BrightYellow,
        ))),
        94 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::BrightBlue,
        ))),
        95 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::BrightMagenta,
        ))),
        96 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::BrightCyan,
        ))),
        97 => Some(CharacterAttribute::Foreground(Color::Std(
            StdColor::BrightWhite,
        ))),
        100 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::BrightBlack,
        ))),
        101 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::BrightRed,
        ))),
        102 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::BrightGreen,
        ))),
        103 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::BrightYellow,
        ))),
        104 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::BrightBlue,
        ))),
        105 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::BrightMagenta,
        ))),
        106 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::BrightCyan,
        ))),
        107 => Some(CharacterAttribute::Background(Color::Std(
            StdColor::BrightWhite,
        ))),
        _ => None,
    }
}

/// Turn a 1-based cursor parameter into a 0-based index; 0 means 1.
///
/// Terminal sizes are `u16`, so larger values stop at `u16::MAX`. The surface
/// then clamps the index to the real screen.
fn cursor_index(value: i64) -> u16 {
    (value.clamp(1, i64::from(u16::MAX)) - 1) as u16
}

fn parse_cursor_style(raw_shape: i64) -> Option<CursorStyle> {
    let shape = match raw_shape {
        0..=2 => Some(CursorShape::Block),
        3 | 4 => Some(CursorShape::Underline),
        5 | 6 => Some(CursorShape::Beam),
        _ => None,
    };

    shape.map(|shape| CursorStyle {
        shape,
        blinking: raw_shape % 2 == 1,
    })
}

#[allow(dead_code)]
fn parse_params(params: &[CsiParam]) -> Vec<u16> {
    let mut values = Vec::new();
    let mut pending: Option<u16> = None;

    for param in params.iter() {
        match param {
            CsiParam::Integer(value) => {
                let parsed = if (0..=u16::MAX as i64).contains(value) {
                    *value as u16
                } else {
                    0
                };
                pending = Some(parsed);
            },
            CsiParam::P(b';') => {
                values.push(pending.take().unwrap_or(0));
            },
            CsiParam::P(_) => {},
        }
    }

    if let Some(value) = pending {
        values.push(value);
    }

    values
}

fn unexpected(params: &[CsiParam], byte: u8) {
    debug!("[unexpected csi] action: {byte:?}, params: {params:?}",);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EscapeParser;
    use crate::color::Rgb;
    use crate::keyboard::{KeyboardMode, KeyboardModeApplyBehavior};
    use crate::mode::{NamedMode, NamedPrivateMode};
    use crate::parser::Parser;

    #[derive(Default)]
    struct RecordingEscapeActor {
        actions: Vec<Action>,
        begin_sync_calls: usize,
        end_sync_calls: usize,
    }

    impl EscapeActor for RecordingEscapeActor {
        fn handle(&mut self, action: Action) {
            self.actions.push(action);
        }

        fn begin_sync(&mut self) {
            self.begin_sync_calls += 1;
        }

        fn end_sync(&mut self) {
            self.end_sync_calls += 1;
        }
    }

    impl RecordingEscapeActor {
        fn parse(input: &str) -> Self {
            let mut parser: Parser<otty_vte::Parser> = Parser::new();
            let mut actor = Self::default();
            parser.advance(input.as_bytes(), &mut actor);
            actor
        }
    }

    #[test]
    fn csi_mode_sequences() {
        let actor = RecordingEscapeActor::parse(
            "\x1b[4h\x1b[4l\x1b[?25h\x1b[?25l\x1b[?2026h\x1b[?2026l\x1b[?1h\x1b[?1l\x1b[!p\x1b[20$p\x1b[?25$p\x1b[0$p",
        );

        assert_eq!(actor.begin_sync_calls, 1);
        assert_eq!(actor.end_sync_calls, 2);
        assert_eq!(actor.actions.len(), 12);

        assert_eq!(
            actor.actions,
            vec![
                Action::SetMode(Mode::Named(NamedMode::Insert)),
                Action::UnsetMode(Mode::Named(NamedMode::Insert)),
                Action::SetPrivateMode(PrivateMode::Named(
                    NamedPrivateMode::ShowCursor
                )),
                Action::UnsetPrivateMode(PrivateMode::Named(
                    NamedPrivateMode::ShowCursor
                )),
                Action::SetPrivateMode(PrivateMode::Named(
                    NamedPrivateMode::SyncUpdate
                )),
                Action::UnsetPrivateMode(PrivateMode::Named(
                    NamedPrivateMode::SyncUpdate
                )),
                Action::SetPrivateMode(PrivateMode::Named(
                    NamedPrivateMode::CursorKeys
                )),
                Action::UnsetPrivateMode(PrivateMode::Named(
                    NamedPrivateMode::CursorKeys
                )),
                Action::SoftReset,
                Action::ReportMode(Mode::Unknown(20)),
                Action::ReportPrivateMode(PrivateMode::Named(
                    NamedPrivateMode::ShowCursor
                )),
                Action::ReportMode(Mode::Unknown(0))
            ]
        );
    }

    #[test]
    fn csi_alternate_screen_and_cursor_modes() {
        let cases = [
            (47, NamedPrivateMode::SwapScreen),
            (1047, NamedPrivateMode::SwapScreenAndClear),
            (1048, NamedPrivateMode::SaveRestoreCursor),
            (1049, NamedPrivateMode::SwapScreenAndSetRestoreCursor),
        ];

        for (code, mode) in cases {
            let actor = RecordingEscapeActor::parse(&format!(
                "\x1b[?{code}h\x1b[?{code}l\x1b[?{code}$p"
            ));

            assert_eq!(
                actor.actions,
                vec![
                    Action::SetPrivateMode(PrivateMode::Named(mode)),
                    Action::UnsetPrivateMode(PrivateMode::Named(mode)),
                    Action::ReportPrivateMode(PrivateMode::Named(mode)),
                ]
            );
            assert_eq!(PrivateMode::Named(mode).raw(), code);
        }
    }

    #[test]
    fn csi_modify_other_keys() {
        let cases = vec![
            ("\x1b[?4m", vec![Action::ReportModifyOtherKeysState]),
            (
                "\x1b[>4;1m",
                vec![Action::SetModifyOtherKeysState(
                    ModifyOtherKeysState::EnableExceptWellDefined,
                )],
            ),
        ];

        for (input, expected) in cases {
            let actual = RecordingEscapeActor::parse(input).actions;
            assert_eq!(expected, actual)
        }
    }

    #[test]
    fn csi_keyboard_controls() {
        let cases = vec![
            (
                "\x1b[=5;2u",
                vec![Action::SetKeyboardMode(
                    KeyboardMode::DISAMBIGUATE_ESC_CODES
                        | KeyboardMode::REPORT_ALTERNATE_KEYS,
                    KeyboardModeApplyBehavior::Union,
                )],
            ),
            (
                "\x1b[>3u",
                vec![Action::PushKeyboardMode(
                    KeyboardMode::DISAMBIGUATE_ESC_CODES
                        | KeyboardMode::REPORT_EVENT_TYPES,
                )],
            ),
            ("\x1b[<4u", vec![Action::PopKeyboardModes(4)]),
            ("\x1b[?u", vec![Action::ReportKeyboardMode]),
            ("\x1b[<0u", vec![Action::PopKeyboardModes(1)]),
        ];

        for (input, expected) in cases {
            let actual = RecordingEscapeActor::parse(input).actions;
            assert_eq!(expected, actual)
        }
    }

    #[test]
    fn csi_window_manipulation() {
        let actor =
            RecordingEscapeActor::parse("\x1b[14t\x1b[18t\x1b[22t\x1b[23t");

        assert_eq!(actor.begin_sync_calls, 0);
        assert_eq!(actor.end_sync_calls, 0);
        assert_eq!(actor.actions.len(), 4);

        assert_eq!(
            actor.actions,
            vec![
                Action::RequestTextAreaSizeByPixels,
                Action::RequestTextAreaSizeByChars,
                Action::PushWindowTitle,
                Action::PopWindowTitle
            ]
        );
    }

    #[test]
    fn csi_cursor_motion_and_positioning_sequences() {
        let actor = RecordingEscapeActor::parse(
            "\x1b[A\x1b[5A\x1b[B\x1b[2e\x1b[3C\x1b[4a\x1b[2D\x1b[3d\x1b[E\x1b[2F\x1b[10G\x1b[6`\x1b[5;9H\x1b[3;4f",
        );

        assert_eq!(actor.actions.len(), 14);

        assert_eq!(
            actor.actions,
            vec![
                Action::MoveUp {
                    rows: 1,
                    carrage_return_needed: false,
                },
                Action::MoveUp {
                    rows: 5,
                    carrage_return_needed: false,
                },
                Action::MoveDown {
                    rows: 1,
                    carrage_return_needed: false,
                },
                Action::MoveRowsForward(2),
                Action::MoveForward(3),
                Action::MoveForward(4),
                Action::MoveBackward(2),
                Action::GotoRow(2),
                Action::MoveDown {
                    rows: 1,
                    carrage_return_needed: true,
                },
                Action::MoveUp {
                    rows: 2,
                    carrage_return_needed: true,
                },
                Action::GotoColumn(9),
                Action::GotoColumn(5),
                Action::Goto(4, 8),
                Action::Goto(2, 3)
            ]
        );
    }

    /// A row or column that is left out, or is 0, means 1 (ECMA-48 8.3.21).
    /// Claude Code sends the short `CSI 36 H` in every frame.
    #[test]
    fn csi_cursor_position_defaults_missing_row_and_column() {
        let actor = RecordingEscapeActor::parse(
            "\x1b[H\x1b[36H\x1b[36;H\x1b[;9H\x1b[;H\x1b[0;0H\x1b[7f",
        );

        assert_eq!(
            actor.actions,
            vec![
                Action::Goto(0, 0),
                Action::Goto(35, 0),
                Action::Goto(35, 0),
                Action::Goto(0, 8),
                Action::Goto(0, 0),
                Action::Goto(0, 0),
                Action::Goto(6, 0),
            ]
        );
    }

    #[test]
    fn csi_huge_cursor_positions_stop_at_the_largest_index() {
        let actor = RecordingEscapeActor::parse(
            "\x1b[2147483648H\x1b[2147483649H\x1b[1;4294967297H\x1b[2147483648f\x1b[2147483648d\x1b[2147483649d\x1b[4294967297G\x1b[4294967297`",
        );

        assert_eq!(
            actor.actions,
            vec![
                Action::Goto(65534, 0),
                Action::Goto(65534, 0),
                Action::Goto(0, 65534),
                Action::Goto(65534, 0),
                Action::GotoRow(65534),
                Action::GotoRow(65534),
                Action::GotoColumn(65534),
                Action::GotoColumn(65534),
            ]
        );
    }

    #[test]
    fn csi_absolute_row_and_column_default_to_the_first() {
        let actor = RecordingEscapeActor::parse(
            "\x1b[d\x1b[0d\x1b[1d\x1b[G\x1b[0G\x1b[1G\x1b[`\x1b[0`\x1b[1`",
        );

        assert_eq!(
            actor.actions,
            vec![
                Action::GotoRow(0),
                Action::GotoRow(0),
                Action::GotoRow(0),
                Action::GotoColumn(0),
                Action::GotoColumn(0),
                Action::GotoColumn(0),
                Action::GotoColumn(0),
                Action::GotoColumn(0),
                Action::GotoColumn(0),
            ]
        );
    }

    #[test]
    fn csi_tab_scrolling_and_region_sequences() {
        let actor = RecordingEscapeActor::parse(
            "\x1b[?5W\x1b[g\x1b[3g\x1b[I\x1b[4I\x1b[Z\x1b[3Z\x1b[1;24r\x1b[S\x1b[2S\x1b[T\x1b[3T",
        );

        assert_eq!(actor.actions.len(), 12);

        assert_eq!(
            actor.actions,
            vec![
                Action::SetTabs(8),
                Action::ClearTabs(TabClearMode::Current),
                Action::ClearTabs(TabClearMode::All),
                Action::MoveForwardTabs(1),
                Action::MoveForwardTabs(4),
                Action::MoveBackwardTabs(1),
                Action::MoveBackwardTabs(3),
                Action::SetScrollingRegion(1, Some(24)),
                Action::ScrollUp(1),
                Action::ScrollUp(2),
                Action::ScrollDown(1),
                Action::ScrollDown(3),
            ]
        );
    }

    #[test]
    fn csi_editing_sequences() {
        let cases = vec![
            ("\x1b[1@", vec![Action::InsertBlank(1)]),
            ("\x1b[5@", vec![Action::InsertBlank(5)]),
            ("\x1b[L", vec![Action::InsertBlankLines(1)]),
            ("\x1b[3L", vec![Action::InsertBlankLines(3)]),
            ("\x1b[M", vec![Action::DeleteLines(1)]),
            ("\x1b[2M", vec![Action::DeleteLines(2)]),
            ("\x1b[P", vec![Action::DeleteChars(1)]),
            ("\x1b[2P", vec![Action::DeleteChars(2)]),
            ("\x1b[X", vec![Action::EraseChars(1)]),
            ("\x1b[4X", vec![Action::EraseChars(4)]),
            ("\x1b[J", vec![Action::ClearScreen(ClearMode::Below)]),
            ("\x1b[1J", vec![Action::ClearScreen(ClearMode::Above)]),
            ("\x1b[2J", vec![Action::ClearScreen(ClearMode::All)]),
            ("\x1b[3J", vec![Action::ClearScreen(ClearMode::Saved)]),
            ("\x1b[K", vec![Action::ClearLine(LineClearMode::Right)]),
            ("\x1b[1K", vec![Action::ClearLine(LineClearMode::Left)]),
            ("\x1b[2K", vec![Action::ClearLine(LineClearMode::All)]),
        ];

        for (input, expected) in cases {
            let actual = RecordingEscapeActor::parse(input).actions;
            assert_eq!(expected, actual)
        }
    }

    #[test]
    fn csi_device_status_and_identify_sequences() {
        let actor =
            RecordingEscapeActor::parse("\x1b[n\x1b[6n\x1b[c\x1b[>c\x1b[65c");

        assert_eq!(actor.actions.len(), 5);

        assert_eq!(
            actor.actions,
            vec![
                Action::ReportDeviceStatus(0),
                Action::ReportDeviceStatus(6),
                Action::IdentifyTerminal(None),
                Action::IdentifyTerminal(Some('>')),
                Action::IdentifyTerminal(Some('A'))
            ]
        );
    }

    #[test]
    fn csi_sgr_sequences_cover_standard_and_extended_colors() {
        let cases = vec![
            ("\x1b[m", vec![Action::SGR(CharacterAttribute::Reset)]),
            (
                "\x1b[1;31m",
                vec![
                    Action::SGR(CharacterAttribute::Bold),
                    Action::SGR(CharacterAttribute::Foreground(Color::Std(
                        StdColor::Red,
                    ))),
                ],
            ),
            (
                "\x1b[38;5;42m",
                vec![Action::SGR(CharacterAttribute::Foreground(
                    Color::Indexed(42),
                ))],
            ),
            (
                "\x1b[38;2;10;20;30m",
                vec![Action::SGR(CharacterAttribute::Foreground(
                    Color::TrueColor(Rgb {
                        r: 10,
                        g: 20,
                        b: 30,
                    }),
                ))],
            ),
            (
                "\x1b[58;2;40;50;60m",
                vec![Action::SGR(CharacterAttribute::UnderlineColor(Some(
                    Color::TrueColor(Rgb {
                        r: 40,
                        g: 50,
                        b: 60,
                    }),
                )))],
            ),
            (
                "\x1b[59m",
                vec![Action::SGR(CharacterAttribute::UnderlineColor(None))],
            ),
            (
                "\x1b[90;100m",
                vec![
                    Action::SGR(CharacterAttribute::Foreground(Color::Std(
                        StdColor::BrightBlack,
                    ))),
                    Action::SGR(CharacterAttribute::Background(Color::Std(
                        StdColor::BrightBlack,
                    ))),
                ],
            ),
            ("\x1b[38;2;300;0;0m", vec![]),
        ];

        for (input, expected) in cases {
            let actual = RecordingEscapeActor::parse(input).actions;
            assert_eq!(expected, actual)
        }
    }

    #[test]
    fn cursor_position_save_and_restore() {
        let cases = vec![
            ("\x1b[s", vec![Action::SaveCursorPosition]),
            ("\x1b[u", vec![Action::RestoreCursorPosition]),
        ];

        for (input, expected) in cases {
            let actual = RecordingEscapeActor::parse(input).actions;
            assert_eq!(expected, actual)
        }
    }

    #[test]
    fn csi_cursor_style() {
        let cases = vec![
            (
                "\x1b[5 q",
                vec![Action::SetCursorStyle(Some(CursorStyle {
                    shape: CursorShape::Beam,
                    blinking: true,
                }))],
            ),
            ("\x1b[9 q", vec![Action::SetCursorStyle(None)]),
        ];

        for (input, expected) in cases {
            let actual = RecordingEscapeActor::parse(input).actions;
            assert_eq!(expected, actual)
        }
    }

    #[test]
    fn csi_repeat_character() {
        let actor = RecordingEscapeActor::parse("A\x1b[3b");

        assert_eq!(actor.actions.len(), 4);

        assert_eq!(
            actor.actions,
            vec![
                Action::Print('A'),
                Action::Print('A'),
                Action::Print('A'),
                Action::Print('A'),
            ]
        );
    }

    #[test]
    fn mixed_sequences_preserve_order() {
        let actor = RecordingEscapeActor::parse("A\x1b[2J\x1b[sB\x1b[u\x1b[0K");

        assert_eq!(actor.actions.len(), 6);

        assert_eq!(
            actor.actions,
            vec![
                Action::Print('A'),
                Action::ClearScreen(ClearMode::All),
                Action::SaveCursorPosition,
                Action::Print('B'),
                Action::RestoreCursorPosition,
                Action::ClearLine(LineClearMode::Right)
            ]
        );
    }

    /// A count that is left out, or is 0, means 1.
    #[test]
    fn csi_counts_default_to_one() {
        let up = |rows, carrage_return_needed| Action::MoveUp {
            rows,
            carrage_return_needed,
        };
        let down = |rows, carrage_return_needed| Action::MoveDown {
            rows,
            carrage_return_needed,
        };
        let cases = [
            ('@', Action::InsertBlank(1)),
            ('A', up(1, false)),
            ('B', down(1, false)),
            ('e', Action::MoveRowsForward(1)),
            ('C', Action::MoveForward(1)),
            ('a', Action::MoveForward(1)),
            ('D', Action::MoveBackward(1)),
            ('E', down(1, true)),
            ('F', up(1, true)),
            ('I', Action::MoveForwardTabs(1)),
            ('Z', Action::MoveBackwardTabs(1)),
            ('L', Action::InsertBlankLines(1)),
            ('M', Action::DeleteLines(1)),
            ('P', Action::DeleteChars(1)),
            ('S', Action::ScrollUp(1)),
            ('T', Action::ScrollDown(1)),
            ('X', Action::EraseChars(1)),
        ];

        for (command, expected) in cases {
            for count in ["", "0", "1"] {
                let input = format!("\x1b[{count}{command}");
                let actor = RecordingEscapeActor::parse(&input);

                assert_eq!(
                    actor.actions,
                    std::slice::from_ref(&expected),
                    "CSI {count}{command}"
                );
            }
        }
    }

    #[test]
    fn csi_repeat_count_defaults_to_one() {
        for input in ["A\x1b[b", "A\x1b[0b", "A\x1b[1b"] {
            let actor = RecordingEscapeActor::parse(input);

            assert_eq!(
                actor.actions,
                vec![Action::Print('A'), Action::Print('A')]
            );
        }
    }

    /// A program sends `CSI r` to give the whole screen back.
    #[test]
    fn csi_scrolling_region_defaults_to_the_screen_edges() {
        let actor = RecordingEscapeActor::parse(
            "\x1b[r\x1b[5r\x1b[;10r\x1b[0;0r\x1b[5;10r",
        );

        assert_eq!(
            actor.actions,
            vec![
                Action::SetScrollingRegion(1, None),
                Action::SetScrollingRegion(5, None),
                Action::SetScrollingRegion(1, Some(10)),
                Action::SetScrollingRegion(1, None),
                Action::SetScrollingRegion(5, Some(10)),
            ]
        );
    }

    #[test]
    fn sgr_underline_styles_after_a_colon() {
        let cases = [
            ("\x1b[4:0m", CharacterAttribute::CancelUnderline),
            ("\x1b[4:1m", CharacterAttribute::Underline),
            ("\x1b[4:2m", CharacterAttribute::DoubleUnderline),
            ("\x1b[4:3m", CharacterAttribute::Undercurl),
            ("\x1b[4:4m", CharacterAttribute::DottedUnderline),
            ("\x1b[4:5m", CharacterAttribute::DashedUnderline),
        ];

        for (input, expected) in cases {
            let actor = RecordingEscapeActor::parse(input);

            assert_eq!(actor.actions, vec![Action::SGR(expected)]);
        }
    }

    #[test]
    fn sgr_underline_and_italic_stay_apart_after_a_semicolon() {
        let actor = RecordingEscapeActor::parse("\x1b[4;3m");

        assert_eq!(
            actor.actions,
            vec![
                Action::SGR(CharacterAttribute::Underline),
                Action::SGR(CharacterAttribute::Italic),
            ]
        );
    }

    #[test]
    fn sgr_empty_parameter_is_a_reset() {
        let actor = RecordingEscapeActor::parse("\x1b[1;;7m\x1b[;1m\x1b[1;m");

        assert_eq!(
            actor.actions,
            vec![
                Action::SGR(CharacterAttribute::Bold),
                Action::SGR(CharacterAttribute::Reset),
                Action::SGR(CharacterAttribute::Reverse),
                Action::SGR(CharacterAttribute::Reset),
                Action::SGR(CharacterAttribute::Bold),
                Action::SGR(CharacterAttribute::Bold),
                Action::SGR(CharacterAttribute::Reset),
            ]
        );
    }

    #[test]
    fn sgr_colors_with_colons_and_semicolons() {
        let red = || Color::TrueColor(Rgb { r: 255, g: 0, b: 1 });
        let cases = [
            ("\x1b[38;2;255;0;1;1m", red()),
            ("\x1b[38;2;255;;1;1m", red()),
            ("\x1b[38:2:255:0:1;1m", red()),
            ("\x1b[38:2::255:0:1;1m", red()),
            ("\x1b[38:2:0:255:0:1;1m", red()),
            ("\x1b[38;5;200;1m", Color::Indexed(200)),
            ("\x1b[38:5:200;1m", Color::Indexed(200)),
            ("\x1b[38;5:200;1m", Color::Indexed(200)),
            ("\x1b[38;2:255:0:1;1m", red()),
            ("\x1b[38;2::255:0:1;1m", red()),
        ];

        for (input, color) in cases {
            let actor = RecordingEscapeActor::parse(input);

            assert_eq!(
                actor.actions,
                vec![
                    Action::SGR(CharacterAttribute::Foreground(color)),
                    Action::SGR(CharacterAttribute::Bold),
                ],
                "{input:?}"
            );
        }
    }

    /// `CSI > 4 ; m` gives the keyboard mode back: it is no style.
    #[test]
    fn sgr_ignores_private_sequences() {
        for input in [
            "\x1b[>4m",
            "\x1b[>4;m",
            "\x1b[>1;3m",
            "\x1b[?1m",
            "\x1b[?1;2m",
        ] {
            let actor = RecordingEscapeActor::parse(input);

            assert_eq!(actor.actions, vec![], "{input:?}");
        }
    }

    /// Terminal sizes are `u16`, so a larger count only costs time.
    #[test]
    fn csi_huge_counts_are_limited() {
        let rows = usize::from(u16::MAX);
        let actor =
            RecordingEscapeActor::parse("\x1b[4294967295B\x1b[4294967296I");

        assert_eq!(
            actor.actions,
            vec![
                Action::MoveDown {
                    rows,
                    carrage_return_needed: false,
                },
                Action::MoveForwardTabs(u16::MAX),
            ]
        );
    }

    #[test]
    fn csi_huge_repeat_count_is_limited() {
        let actor = RecordingEscapeActor::parse("A\x1b[70000b");

        assert_eq!(actor.actions.len(), 1 + usize::from(u16::MAX));
    }
}
