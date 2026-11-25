# 11 Starting a session runs no plugin on the UI thread

Status: ready-for-agent
Severity: high (checked by the coordinator)

## Problem

The Agents core reducer calls `agent.launch()`
(`crates/app/features/agents/core/src/session_actions.rs:286, 319`), which
runs a wasm call (`crates/agents/src/plugin_agent.rs:194-196`,
`CalledPart::read`). It runs in `reduce` on the UI thread for Continue,
Continue in split, Copy resume command, New session and the New session
dialog's Start. A slow or hostile part freezes the window until its
deadline; the epoch deadline does not interrupt a blocking host call (a
program run up to `RUN_TIME_CAP` 10 s, a talk up to `TALK_TIME` 60 s). It
is also the core running a plugin, against "core does no I/O".

The core can do it because it keeps the live agents
(`AgentList = Arc<[Box<dyn Agent>]>`, `types.rs:19`, `state.rs:34`,
`lib.rs:296`), needed only to hand them to the binary, for `has_stats`
and for `launch`.

## What to build

1. The core returns an Outcome (profile, session, folder, where to open);
   the io crate asks the part on a background thread and answers with the
   command; the core then emits the tab.
2. The binary or io keeps `AgentList`; the core keeps registry data and a
   `has_stats` flag per entry.
3. Ban `otty_agents::Agent::launch` (and the other I/O methods) in
   `crates/app/features/clippy.toml`.
4. Tests for the new intents.

## Comments
