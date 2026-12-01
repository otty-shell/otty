# 04 Contract names: `read-usage` and `read-spend`

Status: done
Blocked by: 02

## Why

ADR 0002, point 4. The contract is frozen per version once it is
released, so its names are fixed now. The vendors call the limits of an
account "usage" (`oauth/usage`, `wham/usage`). The tokens and cost of the
model's answers are spend.

## What to build

- **Provider contract** (`crates/plugins/sdk/wit/agents-provider`):
  - `numbers` becomes `read-usage`;
  - `account-numbers` becomes `account-usage` (limit windows, balances,
    credits).
- **Agent contract** (`agents-agent`):
  - `read-answers` becomes `read-spend`;
  - its record `answers` becomes `spend`;
  - `spend-places` keeps its name.
- **The same names everywhere else.** Rename in the SDK, the host,
  `otty-agents`, the Agents core and io where the names surface, the
  four plugin repos, and the docs (`Write a Plugin.mdx`).
- **Versions.** The contract version stays `0.1.0`: it is unreleased.
- **Tests.** The existing tests, renamed. No new behaviour.

## Comments

Report of the work, 2026-11-28 (plugin repos: anthropic 0.2.22,
openai 0.2.21, opencode 0.1.15, template 0.1.15):

- The record `spend` keeps its field `answers: list<answer>`: each item
  is still one answer of the model.
- Host and process: `CallKind::Usage`, `ProviderCall::ReadUsage`,
  `AgentCall::ReadSpend`; `BUILD_ID` is `protocol-4`.
- Kept on purpose: the i18n keys and UI texts that say "numbers" (such
  as "last good numbers"), `model/numbers.rs` (number formatting), and
  "answers" where it means the plugin process's replies.
