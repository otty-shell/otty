# 07 Agents core grouped, one save path

Status: needs-triage

Moved from issue 18 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: medium

## Problem

In `crates/app/features/agents/core/src` (outside `model/` and `view/`):

1. 46 flat modules (`lib.rs:116-161`); `Profiles` (`profiles.rs:44-60`)
   holds profiles, accounts, prices, time zone, `agents.json`, versions and
   account reads, although accounts are apart from profiles now.
2. Two dialog layouts: `profile_dialog/` and `new_session_dialog/` have
   their own event/state/reducer/model/view; `add_account`, `key`, `rename`,
   `stats` are single files with their model and view under crate-level
   `model/` and `view/`.
3. `own_logins_of` / `has_own_login` are queries in an actions module
   (`own_login_actions.rs:24-45`), called from `model/`.
4. "Change `agents.json`, apply it, save it" is written 10 times:
   `key_dialog.rs:178-191`, `keyring.rs:88-97`, `hiding.rs:22-35, 46-59`,
   `own_login_actions.rs:96-108, 122-128`, `login_tabs.rs:61-64`,
   `add_account_dialog.rs:239-247`, `rename_dialog.rs:211`,
   `profile_actions.rs:57-63` (this one skips `apply_saved`).
5. "The last good answer stays when a later read fails" three times:
   `spend.rs:18-24`, `account_reads.rs:22-35`, `limits.rs:16-21`;
   `AccountLimits` is rebuilt by replaying on every call
   (`account_reads.rs:56-82`) with a made-up `SourceFailure`.
6. "Dialog waits for a save" (`error`, `is_saving`, `fail`) in `KeyDialog`,
   `RenameDialog`, `ProfileDialog`; `profile_actions::saved` (`:74-97`)
   checks each dialog in turn.
7. The rename rule compares with `model::own_account_name`, a display
   string built with `format!` outside i18n (`rename_dialog.rs:186`,
   `model/account_name.rs:47`); `state.rs:15` returns `model::EntryIcon`:
   core logic depends on view models.
8. Agents io writes user-facing text (`save.rs:66`, `profiles_file.rs:15-21`
   with an i18n `Display`, `own_login.rs:283`, `AgentsSaveStopped`) and the
   core gets `Result<(), String>` (`event.rs:184, 210, 225, 243`).
9. Clones on every frame: `accounts()` / `all_accounts()` clone every
   `Account` (`profiles.rs:144-155`), `selected_account()` /
   `listed_accounts()` return owned values (`state.rs:384-409`),
   `has_own_login` clones the list to test emptiness.
10. `removing` and `removing_own_login` are two `Option`s for one dialog
    (`state.rs:44-45`); `real_failures.rs:36` `tell(Vec<Check>)` always
    gets one.

## What to build

1. Group into `accounts/`, `profiles/`, `sessions/`; an `Accounts` state
   out of `Profiles`. One dialog layout.
2. One `change_saved(state, |saved| …)`; one "last good answer" type;
   one `SaveStatus`.
3. Account naming in core (or otty-agents) with an i18n template;
   `EntryIcon` out of state.
4. Typed `thiserror` errors from io; words in the core's `failure_text.rs`.
5. Borrow instead of clone; one `Option<Removal>`; `tell(Check)`.

## Comments
