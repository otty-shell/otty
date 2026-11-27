# 0001 Plugin security model: trust the source, describe honestly

Status: superseded by 0002 (owner, 2026-11-27)

## Context

OTTY runs plugins in a wasm sandbox. Each part of a plugin declares in its
manifest what it may touch: files, databases, variables, keys (given to it
only as handles), sites, programs it runs, hidden terminals it drives and
commands it starts in a tab. OTTY refuses everything else.

The review of 2026-11-25 (`specs/2026-11-25-agents-review`) found holes in
that sandbox and the owner asked whether the strict rules are worth it:

- A part that may drive a program can make that program do anything the
  user can. A part with a hidden terminal of `claude` can type
  `!cat ~/.codex/auth.json` and read the key from the screen; a part that
  talks to `codex app-server` can ask the agent to run a command; a
  `starts` rule with `sh -c *` runs any script. The official Anthropic and
  OpenAI plugins hold such permissions, because that is how they read
  limits and start agents.
- Plugins that fill whole modes later will ask for even more.
- VS Code has no permission model at all (Marketplace scanning, signing and
  remote removal); Zed sandboxes wasm but lets extensions run any program
  by default (`process:exec` with `*`). Neither hides keys from extensions.

So the sandbox can not promise that a powerful plugin is harmless, and
strict per-domain rules that promise more than they give are misleading.

## Decision

1. **The main protection is trust in the source**, as in VS Code and Zed:
   the official plugins come from the `otty-shell` organization; a
   community plugin is the user's choice and responsibility. OTTY makes
   that choice safe to keep: it records the SHA-256 of a plugin's files at
   install and refuses files that changed since (trust on first use), and
   an update that asks for new permissions waits for the user.
2. **Permissions describe, they do not promise a sandbox.** The manifest
   says what a part touches, the install and update dialogs show it in
   plain words, and OTTY refuses anything not declared. That stops honest
   plugins from mistakes and makes any change visible; it does not make a
   plugin with powerful permissions harmless. Within what it declared a
   part may do everything, by any of the ways its permissions open (a
   database under a `read` mask may be read by query or as a whole file).
   The permission words are OTTY's, built from the manifest, never the
   plugin's: they state the upper bound of what a part may do, and they
   must not promise less than that bound (for example "given as a handle"
   for a key the part can also read as a file).
3. **Two levels, decided by OTTY from the manifest, for every kind of
   plugin now and later:**
   - **Limited**: the part reads declared files and databases, gets keys
     only as handles, and sends requests only to declared sites; it runs
     no program and drives no terminal. For such a part the guarantees
     hold: it can not read a key, and it reaches nothing else.
   - **Full access**: the part runs programs, drives a hidden terminal,
     starts commands in a tab, or writes outside narrow places. The dialogs
     say so plainly ("This plugin runs programs on your computer: it can do
     what you can"). The official agent plugins are Full access, and that
     is the truth.
4. **No new containment work for Full access parts.** Holes that only a
   Full access part could use are not closed with extra rules (for
   example raw reads of a declared SQLite key database, issue 03, closed
   as wontfix). Rules that are cheap and keep honest plugins honest stay
   (commands checked against `starts`, key prefixes declared, plugin files
   checked at load, OTTY's own folders closed).
5. **New extension points** (other modes, other domains) get their own
   permissions, but the same two levels and the same Full access wording;
   no domain gets stricter promises of its own.

## Consequences

- The install dialog of the official Anthropic and OpenAI plugins shows
  Full access. A user who does not trust a plugin does not install it.
- The words "given as handles" stay true for Limited parts and are shown
  next to the Full access note for the others, so nobody reads them as a
  guarantee.
- Reviews judge a sandbox hole by the level it affects: a hole in a
  Limited part is a bug; a hole only a Full access part can use is not.
- Plugin authors keep the manifest they write today; the level is derived,
  not declared.
