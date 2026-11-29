# 09 Repeated UI blocks move to the kit

Status: done

Moved from issue 20 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: low to medium

## Problem

1. Page frame (`column![…].max_width(size::FORM)`, padding
   `[SPACE_5, PAGE_PADDING_X]`, centred, Fill) four times:
   `agents/core/src/view/profile_page.rs:47-56`, `account_page.rs:33-42`,
   `overview.rs:92-101`, `plugins/core/src/view/details.rs:112-124` (with
   its own `PAGE_PADDING_X = 20.0` at `:36`, next to
   `profile_page.rs:34`).
2. `profile_page.rs:89-127` header + buttons copies
   `overview.rs:120-165` `header_with`; page constants live in
   `profile_page.rs`.
3. Confirm-a-destructive-action dialogs four times: plugins
   `view/forms.rs:111`, agents `view/remove_dialog.rs`, containers
   `actions/view/confirm_dialog.rs`, explorer `view/delete_dialog.rs`.
4. `view/usage_block.rs:318-324` `row_at` finds the hovered row from kit
   internal sizes (`TABLE_HEADER + LINE`, `TABLE_ROW + LINE`).
5. Two kit dropdowns with different open/close and keys: `select.rs`
   (iced `pick_list`) and `note_select.rs` (`FloatingList`); agents
   dialogs mix them (`new_session_dialog/view.rs:14` vs
   `profile_dialog/view.rs:12`).
6. Kit internals: a 1px full-width rule three times next to
   `divider::horizontal` (`card.rs:186`, `tooltip.rs:227`,
   `data_table.rs:1257`); `card.rs:246` `dot` copies `target_dot.rs:58`
   `dot`.
7. Smaller copies in agents views: `report_column` (`found_report.rs:135`)
   = `page_column` (`overview.rs:237`); `kinds_tooltip` (`money.rs:126`) =
   `kind_rows` (`usage_block.rs:309`); body text style by hand four times
   (`blocks.rs:145, 181`, `needs.rs:136`, `main_area.rs:72`); empty-card
   icon tint in `main_area.rs:91` and plugins `details.rs:62`; spinner +
   note twice (`main_area.rs:70`, `stats_dialog.rs:65`).
8. Hand-made components that fit the kit: a pressable icon chip
   (`agents/core/src/view/chips.rs`; the kit `Chip` is a label only), a
   radio-style option card (`view/add_account_dialog.rs:146-205`, `Way`).
9. The plugin log is plain `text` (`plugins/core/src/view/forms.rs:95`),
   so it can not be selected; the kit's `LogView` can.
10. The page's first action (Reload / Reinstall / Check for updates) is
    chosen in two views with different busy rules
    (`plugins/core/src/view/details.rs:243-261`, busy while a progress
    shows; `view/plugin_menu.rs:30-55`, busy while the installer works);
    health text in `model/details.rs:239`, its colour again in
    `view/details.rs:339-347`.

## What to build

Kit: `DetailsPage`, `ConfirmDialog`, `DataTable::on_row_hover`, one
dropdown, a `body_text` helper, a pressable chip, an option card;
`divider::horizontal_in(color)` and `target_dot::dot` inside the kit.
Features use them. Plugins: `FirstAction` (with one busy rule) and
`PartHealthView` in the model; the log through `LogView`.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07.
- Nothing dropped; only line numbers changed.
- 2026-11-29, owner: two commits. a) points 1–8 (the kit and the views
  of Agents, Containers and Explorer), run alongside 08 b; b) points
  9–10 (Plugins) after 08 is done, since 08 touches Plugins core.
  One dropdown: keep the one that already has keyboard use and closes on
  a click outside, drop the other, and say what changes on screen. The
  first action of a plugin page is busy while the installer works (the
  rule of the plugin menu). The plugin log becomes selectable through
  `LogView`. Paths moved after 07: every Agents dialog has its own
  folder now.
- 2026-11-29: part a (points 1–8) is done; part b (points 9–10) is open.
- 2026-11-29: part b (points 9–10) is done: the plugin log is a selectable
  kit `LogView`; `FirstAction` and `PartHealthView` live in the model, and
  the first action is off while the installer works, on the page as in
  the menu.
