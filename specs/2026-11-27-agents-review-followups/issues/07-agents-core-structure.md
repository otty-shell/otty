# 07 Agents core grouped, one save path

Status: done

Moved from issue 18 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: medium

## Problem

In `crates/app/features/agents/core/src` (outside `model/` and `view/`):

1. 48 flat modules (`lib.rs:119-…`); `Profiles` (`profiles.rs:44-60`)
   holds profiles, accounts, prices, time zone, `agents.json`, versions and
   account reads, although accounts are apart from profiles now.
2. Two dialog layouts: `profile_dialog/` and `new_session_dialog/` have
   their own event/state/reducer/model/view; `add_account_dialog`,
   `key_dialog`, `rename_dialog`, `stats_dialog` are single files with
   their model and view under crate-level `model/` and `view/`.
3. `own_logins_of` / `has_own_login` are queries in an actions module
   (`own_login_actions.rs:26-47`), called from `model/menus.rs:73` and
   `model/account_page.rs:15`.
4. "Change `agents.json`, apply it, save it" is written 10 times:
   `key_dialog.rs:180-190`, `keyring.rs:88-95`, `hiding.rs:34, 58`,
   `own_login_actions.rs:101-106`, `login_tabs.rs:64`,
   `add_account_dialog.rs:252`, `rename_dialog.rs:211`,
   `removed_plugin.rs:38, 107`, and `profile_actions.rs:54-64`
   `confirm_removal`, which skips `apply_saved`.
5. "The last good answer stays when a later read fails" three times:
   `spend.rs:10-11`, `account_reads.rs:24-25`, `limits.rs:14-15`;
   `AccountRead::limits()` rebuilds `AccountLimits` by replaying on every
   call (`account_reads.rs:48-73`) with a made-up `SourceFailure` (`:64`).
6. "Dialog waits for a save" (`error`, `is_saving`, `fail`) in `KeyDialog`,
   `RenameDialog`, `ProfileDialog`; `profile_actions::saved` (`:70-100`)
   checks each dialog in turn.
7. The rename rule compares with `model::own_account_name`, a display
   string built with `format!` outside i18n (`rename_dialog.rs:12, 104,
   186`, `model/account_name.rs:47`); `state.rs:16` imports
   `model::EntryIcon`: core logic depends on view models.
8. Agents io writes user-facing text (`save.rs:45, 71-80`,
   `profiles_file.rs:16-20, 90` with an i18n `Display`,
   `own_login.rs:125, 175, 225-283`, `AgentsSaveStopped`) and the core gets
   `Result<(), String>` in three intents (`event.rs:229, 244, 265`).
9. Clones on every frame: `accounts()` / `all_accounts()` clone every
   `Account` (`profiles.rs:144-155`), `selected_account()` /
   `listed_accounts()` return owned values (`state.rs:447-468`),
   `has_own_login` clones the list to test emptiness
   (`own_login_actions.rs:45-47`).
10. `removing` and `removing_own_login` are two `Option`s for one dialog
    (`state.rs:48-49`); `real_failures.rs:36` `tell(Vec<Check>)` always
    gets one (`reducer.rs:69, 94, 112, 139, 152`).

## What to build

1. Group into `accounts/`, `profiles/`, `sessions/`; an `Accounts` state
   out of `Profiles`. One dialog layout.
2. One `change_saved(state, |saved| …)` used by all 10 places; one "last
   good answer" type; one `SaveStatus`.
3. Account naming in core (or otty-agents) with an i18n template;
   `EntryIcon` out of state.
4. Typed `thiserror` errors from io; words in the core's `failure_text.rs`.
5. Borrow instead of clone; one `Option<Removal>`; `tell(Check)`.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07.
- Nothing dropped. Point 4 gains `removed_plugin.rs` (added in 3ada6c4a);
  point 8 has three `String` intents instead of four: `PageOpened` now
  carries `PageOpenError`, done in 2a1c3700.
- 2026-11-29, owner decided:
  - every dialog gets its own folder with its state, reducer, model and
    view, as `profile_dialog/` has now;
  - `profile_actions::confirm_removal` skipping `apply_saved` is treated
    as a bug: a test first shows it (remove a profile, the state is not
    updated at once), then `change_saved` fixes it;
  - three commits, no behaviour change except that fix:
    a) problems 1, 2, 3, 7: folders `accounts/`, `profiles/`,
       `sessions/`, `Accounts` out of `Profiles`, a folder per dialog,
       queries out of the actions modules, account naming in core with
       an i18n template, `EntryIcon` out of state;
    b) problems 4, 5, 6: one `change_saved`, one "last good answer"
       type, one `SaveStatus`;
    c) problems 8, 9, 10: typed `thiserror` errors from io with words in
       `failure_text.rs`, borrow instead of clone, one
       `Option<Removal>`, `tell(Check)`.
- Line numbers moved again after 06 (8675ac1d, f83e73ba: `SavedProfiles`
  now lives in Agents core under `saved_profiles/`, its JSON in agents
  io) and 14 (2e000934). Find each place again.
- 2026-11-29: part a (problems 1, 2, 3, 7) done: folders `accounts/`,
  `profiles/`, `sessions/`, `Accounts` out of `Profiles`, a folder per
  dialog, the own login queries on the state, account naming in
  `accounts/naming.rs` with `tpl_agents_account_name`, `EntryIcon` out of
  state; parts b and c are open.
- 2026-11-29: part b (problems 4, 5, 6) done: `AgentsState::change_saved`
  for every change of `agents.json` but the profile dialog's (it may
  create a folder and fails in the dialog), so a confirmed removal shows
  at once (test first); `LastGood` for the tokens, the usage and the
  limits, which are kept, not replayed; `SaveStatus` for the key, Rename
  and profile dialogs. Part c is open.
- 2026-11-29: owner moved the profile dialog to `change_saved` too (test
  first: an added profile stays in a change made before its save
  answers). Part c (problems 8, 9, 10) done: io gives `SavedFileError`,
  `SaveError` and `OwnFolderError` as data and the core writes them in
  `failure_text.rs`, the texts unchanged; the accounts, the selected
  account, the own logins and the given keys are borrowed; one
  `Option<Removal>` in `remove_dialog/`; `tell(Check)`. Issue done.

