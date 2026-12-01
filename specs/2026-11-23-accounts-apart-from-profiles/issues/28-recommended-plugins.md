# 28 Adding a plugin shows the plugins OTTY recommends

Status: done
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

- 2026-11-25, done. The list is `RECOMMENDED` in
  `crates/app/features/plugins/core/src/recommended.rs`: a plain constant
  list, each plugin with its id, name, the words of its description and
  its repository. To recommend another plugin, add a line there and its
  description in the ten locales. The descriptions are words of OTTY
  (`plugins_recommended_anthropic`, `_openai`, `_opencode`), so they show
  in the language of the app; the names stay as they are. No icon of
  these plugins ships with OTTY, so each tile shows the kit letter icon
  and the list has no icon field yet.

  Add plugin… (`+`, the menu of its chevron, or the Add plugin… button of
  the empty main area) starts with "Recommended": one kit `Card` per
  plugin with the letter icon and the name, the description in muted
  small text, then a small Install button, or a muted "Installed" when a
  plugin with that id is installed (from its repository or from a
  folder). Then comes the GitHub repository field as before. Install
  sends `PluginsIntent::InstallRecommended(repository)`: the link goes in
  the field and the look runs as Next does, so the progress of issue 27,
  a failure under the field, and the install dialog with the permissions
  are the same. While a look runs, every Install is off and a second
  Install does nothing.

  The tiles share a row while each can be at least 176 px wide, else
  fewer per row, down to one per row in a narrow window
  (`tiles_per_row` under `responsive`, the tiles of a row equal in
  width). Their heights follow their text, so when one description wraps
  to more lines its card is taller than the others in the row. Equal
  heights would need a fill height in the kit `Card`, and iced lays out a
  row of only fill-height children with no height, so it was left.

  The empty card of Plugins mode now says that Add plugin… shows the
  plugins OTTY recommends (the words of `plugins_empty_hint` in the ten
  languages).

  Tests first (`wip: issue 28 tests`), and they failed to build: there
  was no list, `InstallRecommended`, `RecommendedViewModel`,
  `recommended_tiles`, `recommended` field of `DialogViewModel::AddUrl`
  or new words. They cover the three tiles in the model with name,
  description, repository, the installed mark by plugin id, the English
  descriptions, Install of a tile looking for its repository's release
  and doing nothing while a look runs, and in the dialog the heading,
  names, descriptions and three Install buttons, Install of the OpenAI
  tile sending its repository, "Installed" and no button for an
  installed plugin, the tiles in one row at 1024 px and one per row at
  420 px inside the window, and Install off while a look runs.

  Pictures before and after, dark and light, at 1000 and 480 px, and
  with Anthropic installed: throwaway, not committed.

  Docs: Plugins says what the Recommended list is, how Install works,
  that an installed plugin shows Installed, and that the official
  plugins are in it.
