# 13 Kept login environments do not wait for each other

Status: ready-for-agent

Found on 2026-11-28 while reviewing issue 06 of
`specs/2026-11-27-plugins-on-trust` (commit baaf19c8). Line numbers are
at `06a5af23`.
Severity: low

## Problem

`crates/app/login-shell/src/login_env.rs` keeps one copy of the login
shell's environment for the home folder and one for each project folder.
All copies sit behind one `Mutex`, and the lock is held while a copy is
asked of the shell (`find_program`, `variable`, `vars` call `copy_in` or
`ask_again_if_due` with the lock taken), which may take up to ten
seconds (`ASK_LIMIT` in `ask.rs`).

So while the shell is asked in one project folder, every other lookup
waits, including lookups in the home folder whose copy is already kept.
The UI does not freeze (this never runs on the UI thread), but agents in
Agents mode, version checks and tabs of other projects show up late.

## What to build

- A copy that is already kept is read without waiting for an ask of
  another folder.
- Two lookups of the same folder still ask the shell once, not twice: the
  second waits for the first one's answer.
- Keep it simple: for example a lock per folder inside the map, or take
  the lock only to read or store a copy and ask the shell without it, with
  a mark that an ask of that folder is running. No new dependency.
- The rules of 06 stay: asked the first time a copy is needed, asked
  again only when a program or a variable is missing, at most once a
  minute per copy.

## Tests

- While the ask of folder A is slow, a lookup in the kept home copy
  answers at once.
- Two lookups of a new folder at once start the shell once.

## Comments
