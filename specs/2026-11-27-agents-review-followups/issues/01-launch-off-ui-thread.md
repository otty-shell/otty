# 01 Starting a session runs no plugin on the UI thread

Status: done

Moved from issue 11 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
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

Done with issue 01 of `specs/2026-11-27-plugins-on-trust`, 2026-11-27
(the agent part runs in the plugin process, so the window must never wait
for it):

- Points 1, 3 and 4 are built. The core reports `AgentsOutcome::Launch`
  (`LaunchAsk`: the profile, the session, and what the command is for: a
  tab, a split or the clipboard); `otty-app-agents-io::launch` asks the
  agent on a thread of its own and answers `AgentsIntent::Launched`; the
  core then opens the tab or the split, copies the command, shows a
  refused command on the profile's page, or says that the plugins could
  not be reached. `otty_agents::Agent::launch` is banned in
  `crates/app/features/clippy.toml`. The program path of an agent for
  `--version` is asked off the UI thread too.
- Point 2 is not done: the core still keeps `AgentList`, for `has_stats`
  and to hand the agents to the binary; it no longer calls an I/O method
  of an agent. Moving the list to the io crate or the binary is left for
  a later change.
