# 44 Numbers that are current, stale or missing

Status: done
Blocked by: 24

## Why

The owner reviewed PR #140 (spec Decision 10, "Numbers not found") on
2026-12-04 and found these problems:

- The card decides "loading" from whether any price read has answered.
  It does not check whether a price read is on its way.
- A partial answer replaces complete numbers.
- The notification is decided from the view model, and only after a
  usage answer.

The review of PR #147 then changed the goal (spec Decision 19): OTTY
shows useful numbers even when a provider never answers every number in
one call. There is no "last complete answer" any more: each number is
taken on its own. The rules are in spec Decision 10, "Each number on its
own (review of PR #140, 2026-12-14)".

## What was confirmed (stage 1)

Five tests failed on the PR #140 code and were marked ignored:

- `a_partial_balance_does_not_replace_a_complete_one`;
- `limits_missing_a_window_do_not_replace_the_complete_ones`;
- `an_empty_read_on_screen_keeps_the_last_good_limits`;
- `a_failed_bill_read_keeps_the_last_good_bill`;
- `real_failures::tests::numbers_not_found_are_told_whichever_answer_ends_last`.

## What to do

All of this goes in `otty-app-agents` (`crates/app/features/agents/core`),
with the deferral in `otty-plugin-host` and `otty-agents-plugins`.

1. **A store of each number.** `accounts/usage_readings.rs` keeps, for
   each account, each window by its id, the groups of model windows that
   could not be read, the extra usage, the credits, the money left, the
   key limit and the money spent, each with its value, when it was
   observed and whether it is stale. A value replaces and is current; a
   number named missing keeps its value stale, or could not be retrieved;
   a number neither read nor named missing is removed.
2. **The kinds of answer** in `accounts/account_reads.rs`: a reading
   (partial, of only missing parts, or complete), a genuine empty answer,
   a failure, and a deferral (`Unavailable::ProgramsNotStartedAway`, a read
   away that the host refused to start a program for). A late answer of an
   account no longer read, or forgotten during its read, is dropped.
3. **One read at a time.** A Refresh is `Which::Asked`: during the user's
   own read it is that read; during another read it is one read on screen
   after it.
4. **Refresh reads for real.** The 4 min 30 s replay of the plugins
   (`UsagePacing`) is gone.
5. **The bill** keeps the last bill, stale, after a failed read (owner,
   2026-12-14).
6. **Each row shows its own state**: `RowFreshness` (current, stale with
   when it was last observed, could not be retrieved), a reset only while
   ahead, "Next reset unknown" for one that passed or a stale row.
7. **Notifications** are checked again after the usage, the bill and the
   prices answer.
8. **Texts in all ten languages**: "Next reset unknown", "Reset time could
   not be retrieved", "Could not retrieve", "Stale, last observed {time}",
   "{length}, each model", and the deferral.

## Done when

- The five tests above pass without `#[ignore]`, two of them reworded to
  the rule of each number.
- Tests, written first, cover the seven readings of one account of the
  review, a failed and a deferred read after its step 5, one notification
  at step 6 and none when it repeats, a weekly-only account, a number
  removed alone, two models of one length, a zero balance, an old recorded
  reading, a reset that passes during a failed refresh, an account switch
  during a read, and the reads Refresh asks for.
- The checks of `AGENTS.md` pass.

## Comments

### 2026-12-14

Built in PR #140, stage 2. The stage-1 plan (`completeness.rs`,
`AccountNumbers`, `LastGood<AccountUsage, ReadProblem>`) was dropped with
the change of Decision 19: no answer is judged complete as a whole.

Stage-1 tests: `a_partial_balance_does_not_replace_a_complete_one` became
`a_partial_balance_updates_what_it_read_and_keeps_the_rest_stale`;
`limits_missing_a_window_do_not_replace_the_complete_ones` became
`limits_missing_a_window_update_the_others_and_keep_it_stale`;
`an_empty_read_on_screen_keeps_the_last_good_limits` became
`a_failed_read_on_screen_keeps_the_last_limits_stale`, as under the v1
contract a part with no way that works fails instead of answering nothing;
`a_failed_bill_read_keeps_the_last_good_bill` and
`numbers_not_found_are_told_whichever_answer_ends_last` pass as they were.

The deferral is told by the host: a read away whose start of a program was
refused, and which failed, is `ProgramsNotStartedAway`. The messages of the
plugin process are `protocol-11`. A genuine empty answer at the start is
the answer and is not read again on opening the mode while it is fresh.
A key with no rated sessions shows $0 only if its plugin answers a zero;
OTTY shows any zero as a value.
