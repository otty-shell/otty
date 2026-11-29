# 14 Agents core builds without the engine

Status: done
Blocked by: 06

Decided with the owner on 2026-11-29, after 04.
Severity: medium

## Problem

After 04, Plugins core builds without wasmtime, but Agents core does
not: it depends on `otty-agents`, and `otty-agents` depends on
`otty-plugin-host` and `otty-plugin-process`. It needs them only to call
plugins and to turn their contract types (made by wasmtime's `bindgen!`)
into its own. Agents core itself uses only the data of `otty-agents`
(`Profile`, `Account`, `Spend`, `Registry`, `AgentCommand` and the like)
and the `Agent` trait, which needs no engine.

Issue 06 gathers every use of the host and the process crate into the
folder `crates/agents/src/plugin/`.

## What to build

1. Lift `crates/agents/src/plugin/` into a crate of its own,
   `otty-agents-plugins` (`crates/agents-plugins` or
   `crates/agents/plugins`, with a short README), the way 04 made
   `otty-plugin-types`. It depends on `otty-agents`, the host, the process
   crate and `otty-plugin-types`.
2. `otty-agents` no longer depends on `otty-plugin-host` or
   `otty-plugin-process`; `cargo tree -p otty-app-agents -e normal` shows
   no wasmtime.
3. Only io crates, `otty-app-plugin-host` and the binary depend on
   `otty-agents-plugins`: a `deny.toml` dependency limit, and drop
   `otty-agents` from the limits of the host and the process crate.
4. Plant a violation to see the limit fail (AGENTS.md).

No behaviour change.

## Comments

- 2026-11-29, after 06: `plugin/` depends on the rest of `otty-agents`,
  never the other way round; `lib.rs` re-exports the moved functions
  under their old paths. Two things to solve when it becomes a crate:
  - `plugin/` uses many `pub(crate)` items of the crate (`FileMemory`,
    `session_files`, `spend_files`, `record_format` and others); they
    become public or move.
  - `impl PriceList for ApiPrices` (in `plugin/price_list.rs`) breaks
    the orphan rule once the trait and the type live in other crates; it
    needs a wrapper type or the impl moves.
  - The clippy bans reach the moved functions through the re-exports of
    `otty_agents::`; point them at the new crate.
- 2026-11-29, done: the crate is `crates/agents-plugins`, beside
  `crates/agents`, so no crate sits inside the folder of another. The
  counting of the files a part lists (`FileMemory`, `count_spend`,
  `read_session_files` and the rest) stays in `otty-agents` and became
  public: it is the agents' logic, needs no engine, and its tests stay
  there. Only the reading of the parts' times moved. A private wrapper,
  `PartPrices`, gives the parts the price list. The limit lets only
  `otty-app-agents-io` depend on the new crate: `otty-app-plugin-host`
  must not know the agents domain, and the binary does not use it (an
  unused wrapper is a `cargo deny` warning). The newly public
  `read_given_keys` and `is_program_file` read files, so both are banned
  in the core crates and the binary.
