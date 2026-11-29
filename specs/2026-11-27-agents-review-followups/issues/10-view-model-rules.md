# 10 View models: one rule, one place

Status: done

Moved from issue 21 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: low to medium

## Problem

Paths are under `crates/app/features/agents/core/src` unless they say
otherwise.

1. "Money spent this month = the bill, else the provider's count, else
   sessions at API prices (`~`)" twice: `model/account_usage.rs:217-284`,
   `model/short_number.rs:173-196`.
2. `model/read_by.rs:62-64` re-implements the host match of
   `ProviderEntry::serves_host` / `is_host_of`
   (`crates/agents/src/provider.rs:219, 328`); `is_host_of` is private, so
   the view model can not use it.
3. `model/account_usage.rs:174-177` key-limit percent copies
   `model/limits.rs:267` `share_of`.
4. Days per period twice (`model/usage_groups.rs:108-118`,
   `model/usage_block.rs:411-420`); the `~` estimate prefix four times
   (`model/breakdown.rs:97`, `model/money.rs:94`,
   `model/short_number.rs:186`, `model/usage_block.rs:438`); the empty
   `MoneyViewModel` literal twice (`model/account_usage.rs:116, 239`);
   `view/money.rs:25` `NOT_KNOWN` repeats `model/mod.rs:102` `UNKNOWN`;
   `model/breakdown.rs:63-66` "input not written to the cache" is a
   `TokenCount` meaning.
5. Text outside i18n:
   - money signs, digit grouping and K/M/B (`model/numbers.rs:11, 36`);
   - list joins `", "`: `model/keyring_dialog.rs:27-28`,
     `model/remove_dialog.rs:54`, `model/found_report.rs:132`,
     `model/needs.rs:400, 465`, `model/stats_dialog.rs:217`, and plugins
     `model/details.rs:193`, `model/dialogs.rs:61` (authors);
   - `model/left_panel.rs:138` `"{name}, {own_name}"`;
   - plugins `model/details.rs:288` `format!("{} ({reason})")`;
   - `InstallError::Disk` carries ready English sentences that Plugins
     mode shows as they are: `crates/plugins/releases/src/error.rs:136` `InstallError::disk`
     ("OTTY could not {doing}: …") and the FIFO check of facc5c57
     (`crates/plugins/releases/src/package.rs:316`, "… it is not a regular file").
     Plugins `core/src/words.rs:83` sends `Disk` to the
     `_ => error.to_string()` fallback, so these bypass i18n.
6. `PluginFailureKind` text twice: agents `failure_text.rs:55-70`, plugins
   `model/details.rs:307` `failure_kind_text`. `size_text` twice:
   containers `core/src/format.rs:59`, plugins `model/progress.rs:128`
   ("kB"/"MB" fixed).
7. i18n keys:
   - Plugins uses Agents keys: `AgentsCopyReport`
     (`plugins/core/src/view/details.rs:384`), `AgentsSearchClear`
     (`view/side_panel.rs:63`), `AgentsPluginFailure*`
     (`model/details.rs:289` and the failure-kind text);
   - same text, same meaning: `remove` / `button_remove` / `plugins_remove`
     (`en.json:68, 424, 850`), `tpl_agents_remove_title` /
     `tpl_plugins_remove_title`;
   - feature-named helpers (`agents_status_projects`,
     `agents_status_sessions`, `agents_projects_match`, `agents_weekday`,
     `agents_month`: `i18n/src/lib.rs:322, 332, 444, 467, 488`) next to the
     generic `filled` / `one_or_many`.
8. Clones on every frame: `EntryIcon::of` (`model/entry_icon.rs:30`) clones
   the SVG bytes for every row, then `svg_or` (`:38`) copies them again
   into `svg::Handle::from_memory`; plugins icons the same
   (`model/side_panel.rs:169`, `model/details.rs:214`);
   `view/overview.rs:179-181, 214-216` clones every `Account` / `Profile`
   three times; `view/left_panel.rs:76-86` clones view models inside
   `responsive`; `view/project.rs:64` `vm.info.clone()`. Everything is
   recomputed per frame (sorted sessions, 30-day `group_usage`,
   `account_number` twice).
9. `model/reset_time.rs` holds the general `date_time_text`, `date_text`,
   `duration_text` (`:86, 104, 115`), used by money, project, stats,
   usage and needs.

## What to build

1. One `spent_this_month` in core or otty-agents.
2. Use `is_host_of` (made public, or a `serves_host` on the off part),
   `share_of`, `UsagePeriod::days()`, one `estimate_text`, `Default` for
   the empty `MoneyViewModel`; a `TokenCount` method for the input not
   written to the cache.
3. Number, money, list and size helpers in `otty-app-i18n`; one
   failure-kind text.
4. `InstallError::Disk` carries what OTTY was doing and the system's
   reason as data (or typed variants such as `Stopped` and
   `NotRegularFile`); `words.rs` builds the sentence with i18n keys, so
   no install error reaches the user through `to_string()`.
5. Merge duplicate keys and move Plugins off Agents keys.
6. Icons as `svg::Handle` or `Arc<[u8]>` built once; share accounts by
   reference; cache heavy view data after the reducer if it shows in
   profiling.
7. Rename or split `reset_time.rs`.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07.
- Dropped the keys `agents_not_now` / `plugins_not_now` and
  `agents_review` / `plugins_review` from point 7: gone with the
  permission dialogs in 8db98c53 (only `agents_not_now` is left, with no
  twin).
- Point 2 reworded: `is_host_of` does no trim or lowercase either (that is
  in `host_of`), so the copy is only a copy, not a weaker rule.
- Added to point 5 the English sentences in `InstallError::Disk`, new
  since facc5c57 for the FIFO check.
- `model/account_numbers.rs` is `model/account_usage.rs` since 9a684adf.
- 2026-11-28: the `stopped()` sentence of point 5 is gone: followup 02
  made it `InstallError::Stopped`, translated.
- 2026-11-29, owner: three commits, no behaviour change except the
  number format below:
  a) points 1–4, 6 and 9: one `spent_this_month`, public `is_host_of`,
     `share_of`, `UsagePeriod::days()`, one `estimate_text`, `Default`
     for the empty `MoneyViewModel`, a `TokenCount` method, one
     failure-kind text, one size text, `reset_time.rs` renamed or split;
  b) points 5 and 7: number, money, list and size helpers in
     `otty-app-i18n`; numbers follow the language: digit grouping and
     the decimal sign come from the language, K/M/B are i18n keys (as now
     in English, short local forms elsewhere, such as «тыс.», «млн»,
     «млрд»), the `$` sign stays (sums are always dollars); list joins
     through i18n; `InstallError::Disk` carries what OTTY was doing and
     the system reason as data, and `words.rs` builds the sentence; also
     `InstalledFilesError::Manifest(String)` becomes typed; duplicate
     keys merged, Plugins gets its own keys;
  c) point 8: icons built once as `svg::Handle` (or `Arc<[u8]>`),
     accounts by reference; no cache after the reducer unless profiling
     shows a need.
  Paths moved after 07 (every Agents dialog has its own folder) and 09.

- 2026-11-29: part a done, except one size text: one `SpentThisMonth`
  (Agents core `accounts/spent_this_month.rs`) for the account page and
  the lists; public `otty_agents::is_host_of`; `share_of` for the key
  limit; `UsagePeriod::days()`; one `estimate_text`; `Default` for
  `MoneyViewModel`; one `UNKNOWN`; `TokenCount::input_not_written_to_cache`;
  `otty_app_i18n::plugin_failure_text` for both features (i18n now
  depends on `otty-plugin-types`); `model/time_text.rs` holds the date,
  clock time and duration texts, `reset_time.rs` only the reset. What no
  longer held: the two size texts are not the same rule (containers:
  three significant digits, "1.23 MB", "2.3 kB"; plugins: whole kB and
  one decimal MB, "1.2 MB", "2 kB"), so one of them can not be used for
  both without a visible change; left for part b with the owner's choice.
  The short number and the page took the bill by the same rule already
  (a read bill always has its time).
- 2026-11-29: part b done. `otty-app-i18n` writes numbers, sums, sizes
  and lists (`whole_number`, `rounded_number`, `short_count`, `dollars`,
  `money`, `estimate`, `byte_size`, `list`): digit groups and the
  decimal sign follow the language, K/M/B, "~" and the list separator
  are keys; Containers and Plugins share the Docker size rule (owner);
  `"{name}, {own_name}"` and `"{kind} ({reason})"` are templates.
  `InstallError::Disk` carries a `DiskWork` and the system's reason,
  `NotRegularFile` is its own variant, and `words.rs` has no
  `to_string()` fallback; `InstalledFilesError::Manifest` holds the
  `ManifestError`. Keys: `remove` merged into `button_remove`, the column
  and field names of an image, a driver and a folder merged; Plugins has
  its own copy-report and clear-search keys; the failure kinds are
  `plugin_failure_*`, the months `month_*` with `month_short_name`; the
  Agents and Containers helpers left `i18n/src/lib.rs` for their
  features. What no longer held: `plugins_remove` and the two remove
  titles do not mean the same in every language (French, Spanish and
  Russian say "delete" for a plugin and "take out" for a profile), so
  they stay apart; the weekday names are not general (Russian writes "в
  четверг" for a reset), so they moved to Agents mode.
- 2026-11-29: part c done, the issue is done. The icons of the registry
  entries are `svg::Handle`s the Agents state makes once when the
  registry comes (`state/entry_icons.rs`), and Plugins mode makes the
  icon of each plugin once when the list comes (`PluginsState::icon`); no
  row or page copies SVG bytes any more, and the broken plugin icon of a
  plugin page is no longer copied into a `Vec`. The rows of the left
  panel and of the All accounts and All profiles tables borrow their
  account or profile from the state: a row copies it only into what a
  press sends, and the three presses of a table share one list. The
  project page moves its info out of the view model instead of cloning
  it. Left as it was: the left panel still clones its section view
  models inside `responsive`, whose closure runs on every layout, but
  they hold names and handles now, not accounts or profiles. No cache
  after the reducer: nothing was measured that needs one.
