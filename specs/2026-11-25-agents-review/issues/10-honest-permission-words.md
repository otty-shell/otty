# 10 Full access is shown, permission words say what they allow

Status: done
Severity: medium

## Problem

Some permissions give a part much more than their words say:

1. `terminal` and `talk` give full control of an agent
   (`crates/plugins/host/src/call_terminals.rs`, `call_programs.rs`):
   `send_keys` takes any text (Claude Code runs `!cmd` as a shell command),
   `send_line` to `codex app-server` can start turns. That goes around the
   file and host permissions.
2. The `env` permission also lets the part set the variable to any value
   for the programs it runs and the login shell
   (`manifest/src/permissions/check.rs:244`), while the dialog says "Reads
   the variable".
3. Key handles are not tied to sites (`host/src/operations/http.rs:38-44`):
   any handle can go in a header to any site the part declares, while the
   dialog says "OTTY gives it only as a handle".
4. Only the declared fields of a key file are hidden; the rest of the file
   comes back as text (`operations/keys.rs:84-99`, `keyring.rs`).
5. `check_host` accepts IP literals and `localhost`
   (`manifest/src/permissions/declared.rs:666`).
6. The public docs have no row for **Starts in a tab** (issue 01) in the
   permission groups table of `docs/public/Agents/Plugins.mdx`, and
   `Write a Plugin.mdx` does not describe `starts` and `key_prefixes`.

## Decision (owner, 2026-11-26)

ADR `docs/adr/0001-plugin-security-model.md`: no new containment rules for
these; OTTY shows honestly what a part can do instead. Each part is
**Limited** or **Full access**, derived from its manifest (the author
declares nothing new).

## What to build

1. **The level of a part** (`otty-plugin-manifest`, one function, tests):
   Full access when the part has any `terminal` rule, any `run` rule, any
   `starts` rule, or a `write` path outside the folders OTTY gives it
   (profile and login folders of a call); Limited otherwise. Keep the rule
   simple and in one place; the plugins core asks it, it does not decide.
2. **The dialogs** (install, update, "*Part* can access", the part card in
   Plugins mode): a Full access part shows a clear note at the top of its
   permissions, in all 10 locales: "Full access: this part runs programs on
   your computer, so it can do what you can. Install it only if you trust
   its author." A Limited part shows "Limited: only what is listed below".
   An update that turns a part from Limited into Full access asks the
   user, like a new permission.
3. **Honest words** for the permissions above (i18n, 10 locales):
   - hidden terminal and programs the part talks to: "Types into it and
     reads its screen; the program can do what you can" / "Talks to it;
     the program can do what you can";
   - `env`: "Reads these variables and may set them for the programs it
     runs";
   - a key: "Given as a handle: the part never reads it, but may send it
     to the sites listed below";
   - a key file with `fields`: "Reads this file; the fields listed are
     given as handles, the rest as text";
   - a key place (a key file or a SQLite key database, with its `-wal`,
     `-shm`, `-journal`) that a `read` mask of the same part also covers:
     the key line gets the note "This file is also read whole (Files:
     `<mask>`), so the key is open to the part". OTTY decides it by
     comparing the part's key places with its `read` masks while it builds
     the permission lines (`otty-plugin-manifest`); when the masks can not
     be told apart for sure, the note is shown. Example: OpenCode's
     `credential` table in `~/.local/share/opencode/*.db` under `read =
     ["~/.local/share/opencode/**"]`. The plugin writes nothing new; an
     author who wants "handles only" narrows `read`.

   All these words are OTTY's, built from the manifest; a plugin never
   writes permission words. They describe the upper bound of what a part
   may do, not what it does.
4. **Sites**: refuse IP literals and `localhost` in `hosts` at manifest
   parse for every plugin (no plugin needs them; a test fixture that does
   uses the test host).
5. **Docs**: add the **Starts in a tab** and Full access/Limited notes to
   `docs/public/Agents/Plugins.mdx` (the section "What permissions protect,
   and what they do not" is already written), and describe `starts`,
   `key_prefixes` and the two levels in `Write a Plugin.mdx`.
6. Tests first: the level for each kind of permission; the note in the
   dialog model; Limited → Full access on update asks; IP and localhost
   hosts refused; the "also read whole" note for a key file and a key
   database under a `read` mask, and none when `read` does not cover them.

## Comments

Owner, 2026-11-26: items 3 and 4 of the earlier version (tie keys to
sites, give back only declared fields) are not done as rules; the words
say what happens instead (ADR 0001).

Coordinator, 2026-11-27: done.

- The level is `AccessLevel::of_lines` in `otty-plugin-manifest`. A part
  is Full access when it has a `run`, `terminal` or `starts` line, or a
  `write` mask of its own; writes inside the profile and login folders
  (`logins.write`) stay Limited.
- Limited → Full access on update asks through the line diff: every rule
  that gives Full access is a line of its own (test in `releases/diff.rs`).
- The "also read whole" note is worked out when shown
  (`read_whole_by(line, part_lines)`), not stored in the lines, so an
  update that only narrows `read` still installs on its own.
- A JSON key file declared in `keys` gets no such note: `may_read`
  refuses its plain bytes whatever `read` says.
- Semicolons in the words became colons (i18n rule of 2026-11-22).
