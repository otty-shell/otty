# 28 Adding a plugin shows the plugins OTTY recommends

Status: ready
Blocked by: 27

## Why

Owner, 2026-11-25: when adding a plugin, the owner wants to see a list of
plugins OTTY recommends, for now only the three official ones, each as a
tile with its name, its description and an Install button.

## What to build

1. **The list.** OTTY keeps a short built-in list of recommended plugins
   (no network to show it): for each, its name, one-line description,
   icon if one ships with OTTY's assets (else the kit letter icon) and
   repository link. Today: Anthropic (`https://github.com/otty-shell/anthropic-plugin`,
   "Claude Code and Anthropic accounts in OTTY."), OpenAI
   (`https://github.com/otty-shell/openai-plugin`, "Codex, ChatGPT and
   OpenAI accounts in OTTY."), OpenCode
   (`https://github.com/otty-shell/opencode-plugin`, "OpenCode sessions and
   usage in OTTY."). Keep it in one place in the plugins feature (a plain
   list in code, not a config system), easy to extend.
2. **Where it shows.** The Add plugin dialog (Plugins mode, "+") shows,
   above or beside the repository field, a "Recommended" part: one tile
   per plugin, a kit `Card` (issue 24) with the icon, the name, the
   description and an **Install** button that starts the same install
   from its repository as pasting the link does, with the progress of
   issue 27 and the same install dialog of permissions. A plugin already
   installed shows "Installed" (muted, no button) instead. Tiles fit the
   dialog at any width (wrap to one per row when narrow). The Plugins
   mode empty card ("no plugin yet") may point at this list.
3. Words in all ten languages (commas, no semicolons, no middle dots);
   the Plugins docs say what the list is.

## Done when

- Tests first: the Add plugin dialog lists the three recommended plugins
  with name, description and Install; Install starts the install from
  that plugin's repository; an installed plugin shows "Installed" and no
  button; the tiles fit a narrow dialog.
- The checks of `AGENTS.md` pass.

## Comments
