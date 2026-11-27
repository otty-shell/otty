# 05 An agent may be a manifest alone

Status: ready-for-agent
Blocked by: 02

## Why

ADR 0002, point 5. Most agents have no sessions, spend or limits that a
plugin could read. To show them in OTTY and start them in a tab with
profiles, a plugin should need no Rust and no wasm. Orca keeps 44 agents
in one table this way.

## What to build

1. **The manifest of a plugin without wasm.** The `wasm` field of
   `[plugin]` becomes optional. An agent part of such a plugin has:

   ```toml
   [agents.grok]
   name = "Grok CLI"
   program = "grok"
   version = ["grok", "--version"]   # first line of the output
   folder_env = "GROK_HOME"
   default_folder = "~/.grok"
   launch = ["grok"]
   resume = ["grok", "--resume", "{session}"]
   install.command = ["npm", "i", "-g", "@vibe-kit/grok-cli"]
   ```

   - It has no provider parts.
   - A plugin with wasm keeps working as now and does not use these
     fields.
2. **One general implementation in `otty-agents`.** It implements the
   agent from these fields, with no code for any particular agent:
   - `profiles`: the default folder, plus the profiles the user added;
   - `detect`: whether the program is found;
   - `version`: runs `version` and takes the first line;
   - `launch`: `launch`, or `resume` with the session id, with
     `folder_env` set to the profile folder;
   - sessions and spend: none.
3. **Install and update** of a manifest-only plugin: no wasm to download
   or hash (03 stores no wasm hash for it).
4. **Docs.** `Write a Plugin.mdx` shows the manifest-only plugin first,
   as the simplest kind.
5. **Tests.**
   - Parsing, with and without wasm.
   - Each call of the general implementation.
   - `{session}` replaced.
   - A wasm plugin is unchanged.

## Comments
