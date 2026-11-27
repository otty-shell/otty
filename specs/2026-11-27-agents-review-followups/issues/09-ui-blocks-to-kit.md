# 09 Repeated UI blocks move to the kit

Status: needs-triage

Moved from issue 20 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: low to medium

## Problem

1. Page frame (`column![…].max_width(size::FORM)`, padding
   `[SPACE_5, PAGE_PADDING_X]`, centred, Fill) four times:
   `agents/core/src/view/profile_page.rs:46-55`, `account_page.rs:33-42`,
   `overview.rs:92-101`, `plugins/core/src/view/details.rs:110-124` (with
   its own `PAGE_PADDING_X = 20.0`).
2. `profile_page.rs:89-127` header + buttons copies
   `overview.rs::header_with`; page constants live in `profile_page.rs`.
3. Confirm-a-destructive-action dialogs four times: plugins `forms.rs:110`,
   agents `remove_dialog.rs`, containers `confirm_dialog.rs`, explorer
   `delete_dialog.rs`.
4. `view/usage_block.rs:315-322` `row_at` finds the hovered row from kit
   internal sizes (`TABLE_HEADER + LINE`, `TABLE_ROW + LINE`).
5. Two kit dropdowns with different open/close and keys: `select.rs`
   (iced `pick_list`) and `note_select.rs` (`FloatingList`); agents
   dialogs mix them (`new_session_dialog` vs `profile_dialog`).
6. Kit internals: a 1px full-width rule three times next to
   `divider::horizontal` (`card.rs:187`, `tooltip.rs:227`,
   `data_table.rs:1256`); `card.rs:246` `dot` copies `target_dot::dot`.
7. Smaller copies in agents views: `report_column` (`found_report.rs:136`)
   = `page_column` (`overview.rs:236`); `kinds_tooltip` (`money.rs:126`) =
   `kind_rows` (`usage_block.rs:309`); body text style by hand four times
   (`blocks.rs:150, 180`, `needs.rs:139`, `main_area.rs:73`); empty-card
   icon tint in `main_area.rs:86` and plugins `details.rs:62`; spinner +
   note twice (`main_area.rs:68`, `stats_dialog.rs:64`).
8. Hand-made components that fit the kit: a pressable icon chip
   (`agents/core/src/view/chips.rs`; the kit `Chip` is a label only), a
   radio-style option card (`view/add_account_dialog.rs:151-205`).
9. The plugin log is plain `text` (`plugins/core/src/view/forms.rs:94`),
   so it can not be selected; the kit's `LogView` can.
10. The page's first action (Reload / Reinstall / Check for updates) is
    chosen in two views with different busy rules
    (`plugins/core/src/view/details.rs:258`, `view/plugin_menu.rs:41`);
    health text in `model/details.rs:258`, its colour again in
    `view/details.rs:355`.

## What to build

Kit: `DetailsPage`, `ConfirmDialog`, `DataTable::on_row_hover`, one
dropdown, a `body_text` helper, a pressable chip, an option card;
`divider::horizontal_in(color)` and `target_dot::dot` inside the kit.
Features use them. Plugins: `FirstAction` and `PartHealthView` in the model;
the log through `LogView`.

## Comments
