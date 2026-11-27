# 10 View models: one rule, one place

Status: needs-triage

Moved from issue 21 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: low to medium

## Problem

1. "Money spent this month = the bill, else the provider's count, else
   sessions at API prices (`~`)" twice: `model/account_numbers.rs:216-283`,
   `model/short_number.rs:167-191`.
2. `model/read_by.rs:61-64` re-implements `ProviderEntry::serves_host` /
   `is_host_of` (`agents/src/provider.rs:226`) without the trim and
   lowercase.
3. `model/account_numbers.rs:173-176` key-limit percent copies
   `limits.rs::share_of`.
4. Days per period twice (`usage_groups.rs:109-118`,
   `usage_block.rs:411-420`); the `~` estimate prefix four times
   (`breakdown.rs:97`, `money.rs:94`, `short_number.rs:186`,
   `usage_block.rs:438`); the empty `MoneyViewModel` literal twice
   (`account_numbers.rs:114, 239`); `view/money.rs:23` `NOT_KNOWN` repeats
   `model::UNKNOWN`; `breakdown.rs:67` "input not written to the cache" is
   a `TokenCount` meaning.
5. Text outside i18n: money signs, digit grouping and K/M/B
   (`model/numbers.rs`), list joins `", "` (`keyring_dialog.rs:24-25`,
   `remove_dialog.rs:54`, `found_report.rs:132`, `needs.rs:440, 505`,
   `stats_dialog.rs:217`), `left_panel.rs:138` `"{name}, {own_name}"`,
   plugins `model/details.rs:306` `format!("{} ({reason})")`.
6. `PluginFailureKind` text twice: agents `failure_text.rs:55`, plugins
   `model/details.rs:328`. `size_text` twice: containers `format.rs:59`,
   plugins `model/progress.rs:128` ("kB"/"MB" fixed).
7. i18n keys: Plugins uses Agents keys (`AgentsSearchClear`,
   `AgentsCopyReport`, `AgentsPluginFailure*`); same text, same meaning:
   `button_remove` / `remove` / `plugins_remove`,
   `tpl_agents_remove_title` / `tpl_plugins_remove_title`,
   `agents_not_now` / `plugins_not_now`, `agents_review` / `plugins_review`;
   new feature-named helpers (`agents_status_projects`,
   `agents_status_sessions`, `agents_projects_match`, `agents_weekday`,
   `agents_month`) next to the generic `filled` / `one_or_many`.
8. Clones on every frame: `EntryIcon::of` (`model/entry_icon.rs:30`) clones
   the SVG bytes for every row, then `svg::Handle::from_memory` copies them
   again; plugins icons the same (`model/side_panel.rs:142`,
   `model/details.rs:232`); `view/overview.rs:180-183, 215-218` clones every
   `Account` / `Profile` three times; `left_panel.rs:79-89` clones view
   models inside `responsive`; `view/project.rs:62` `vm.info.clone()`.
   Everything is recomputed per frame (sorted sessions, 30-day
   `group_usage`, `account_number` twice).
9. `reset_time.rs` holds the general `date_text`, `date_time_text`,
   `duration_text`.

## What to build

One `spent_this_month` in core or otty-agents; use `is_host_of`,
`share_of`, `UsagePeriod::days()`, one `estimate_text`, `Default`; a
`TokenCount` method. Number, money, list and size helpers in
`otty-app-i18n`; one failure-kind text; merge duplicate keys and move
Plugins off Agents keys. Icons as `svg::Handle` or `Arc<[u8]>` built once;
share accounts by reference; cache heavy view data after the reducer if it
shows in profiling. Rename or split `reset_time.rs`.

## Comments
