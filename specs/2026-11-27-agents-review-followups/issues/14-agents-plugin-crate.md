# 14 Agents core builds without the engine

Status: ready-for-agent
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
