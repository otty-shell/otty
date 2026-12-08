# 44 Numbers that are current, stale or missing

Status: needs-info
Blocked by: 24

## Why

The owner reviewed PR #140 (spec Decision 10, "Numbers not found") on
2026-12-04 and found these problems:

- The card decides "loading" from whether any price read has answered.
  It does not check whether a price read is on its way.
- A partial answer replaces complete numbers.
- The notification is decided from the view model, and only after a
  usage answer.

Spec Decision 19 (draft) sets the rules. The open questions there must
be answered before this issue is `ready-for-agent`.

## What was confirmed (stage 1)

Five tests fail on the PR #140 code. They are marked
`#[ignore = "PR #140 review, stage 1: fails until stage 2"]`:

- `accounts::account_reads::tests::a_partial_balance_does_not_replace_a_complete_one`:
  a balance without the money spent replaces one that had it.
- `accounts::account_reads::tests::limits_missing_a_window_do_not_replace_the_complete_ones`:
  limits with only the five-hour window replace limits that also had
  the weekly window.
- `accounts::account_reads::tests::an_empty_read_on_screen_keeps_the_last_good_limits`:
  an empty answer on screen rebuilds `AccountLimits` from nothing. The
  last good limits are lost, and the card says "not found".
- `accounts::account_reads::tests::a_failed_bill_read_keeps_the_last_good_bill`:
  `AccountBill` keeps only the latest result, so a failed read drops
  the bill.
- `real_failures::tests::numbers_not_found_are_told_whichever_answer_ends_last`:
  take a key priced at API prices whose price read failed. If the price
  failure arrives first, the user is told once. If the usage arrives
  first, the user is never told, because `PricesLoaded` (and
  `BillLoaded`) never check the problem again.

One part of the review was not reproduced through the reducer: a card
loading forever after a failed price read. `ListPrices::latest()` is
`Some(Err)` after a failure, so the card says "not found", not
"loading". It loads forever only when no price read was ever asked,
which needs a shown profile. The rule is still wrong, because it does
not look at whether a read is on its way. It is replaced below.

## What to do

All of this goes in `otty-app-agents` (`crates/app/features/agents/core`).

1. **Completeness check.** Add `accounts/completeness.rs` with
   `fn is_complete(answer: &AccountUsage, last: Option<&AccountUsage>) -> bool`,
   following the kinds of number in Decision 19. Keep it as plain
   functions, with no trait.
2. **`AccountRead::apply`** (`accounts/account_reads.rs`):
   - A complete answer goes to `usage.answered(..)`.
   - A partial or empty answer on screen goes to
     `usage.failed(ReadProblem::Partial | ReadProblem::Empty)`.
   - A failure goes to `ReadProblem::Failed(SourceError)`.
   - A deferred read (away from the mode, may not start programs) that
     is partial or empty keeps everything and only sets
     `waits_for_programs`.
   - `usage` becomes `LastGood<AccountUsage, ReadProblem>`.
     `ReadProblem` is a small enum in that file.
   - `limits` is kept between answers and is no longer rebuilt from
     nothing.
   - `start` records whether a price table existed. Money at API
     prices counted without one is a missing number.
3. **`AccountBill`** (`accounts/bill.rs`) keeps its answers in
   `LastGood<Bill, SourceError>`, like every other kind. Do this only if
   the owner chooses to keep the last bill greyed.
4. **`ListPrices`** (`prices.rs`) gets `is_reading()`.
5. **Domain state.** Add `accounts/account_numbers.rs` with
   `AccountNumbers` and `fn of(state: &AgentsState, account: &Account) -> AccountNumbers`:
   - `Current`, or `Stale { why }`, where `why` is a failed read
     (`Failed`), a partial or empty answer (`Partial`), or no prices
     (`NoPrices`);
   - `Loading { waits_for }`, where it waits for a read
     (`Reading`), the agent's program (`Programs`), the prices
     (`Prices`) or the bill (`Bill`);
   - `NotFound { why }`, where `why` is a failure, no way to read, no
     prices, or no reader.

   This replaces `are_numbers_on_their_way` and `waits_for_prices` in
   `model/numbers_card.rs`, and `AccountUsageViewModel::has_numbers`.
6. **View model.** `model/numbers_card.rs::account_card` maps
   `AccountNumbers` to `NumbersCard`. Stale numbers set the existing
   `is_stale` (greyed) and a new `stale` line. `NumbersCard::NotFound`
   gets `reason: Option<String>`.
7. **Problems.** `real_failures::numbers(account, name, &AccountNumbers)`
   returns the checks of `NumbersNotFound` and a new `NumbersStale`.
   The reducer function `tell_numbers_not_found` becomes
   `check_numbers(state)`. It checks every account read on screen and
   forgets the problems of accounts that went away. It runs after
   `AccountUsageLoaded`, `BillLoaded`, `PricesLoaded` and
   `ProfilesLoaded`.
8. **Texts in all ten languages:**
   - `tpl_agents_numbers_stale`: "Last full numbers from {time}. {why}"
   - `tpl_agents_numbers_partial_reason`: "Only some numbers could be read"
   - `tpl_agents_numbers_partial`: the notification "Not all numbers of
     {name} could be read"
   - `tpl_agents_numbers_no_prices`: "The list prices could not be read:
     {error}"

## Done when

- The five tests above pass without `#[ignore]`.
- New tests, written first, cover:
  - each rule of Decision 19;
  - every order of usage, prices and bill answers, which ends in the
    same cards and the same told problems;
  - a deferred read that gives part of the numbers, which tells nothing
    and shows no stale mark;
  - recovered numbers, which clear the problem.
- `are_numbers_on_their_way`, `waits_for_prices` (in the model) and
  `has_numbers` are gone. Nothing in `real_failures.rs` imports `model`.
- The checks of `AGENTS.md` pass.
