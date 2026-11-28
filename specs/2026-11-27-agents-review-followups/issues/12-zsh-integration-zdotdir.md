# 12 The zsh integration keeps the user's zsh files and folders

Status: ready-for-agent
Severity: high

Found on the owner's machine on 2026-11-27; not part of the review. Line
numbers are at `06a5af23`. This is the first issue of this spec to be
worked on.

## Problem

`otty_app_shell::integrate` and `with_shell_integration`
(`crates/app/shell/src/integration.rs`) are given OTTY's config folder.
Three callers pass `app.config_dir`:

- `crates/app/otty/src/startup.rs:34`, at start;
- `crates/app/otty/src/dispatch/settings.rs:77`, each time settings are
  applied;
- `crates/app/otty/src/dispatch/quick_launch.rs:46`, which passes it on
  to `crates/app/features/quick-launch/io/src/launch_check.rs:328` for a
  launch of a plain zsh or bash.

The zsh integration sets `ZDOTDIR` to that folder itself (`~/.config/otty`,
`integration.rs:99`) and writes a wrapper `.zshrc` there
(`integration.rs:82-96`). The wrapper sources the user's `~/.zshrc` and
then `otty.zsh`. zsh reads all its start files from `$ZDOTDIR`, so:

1. **Only `.zshrc` is wrapped.** The user's `~/.zshenv`, `~/.zprofile`
   and `~/.zlogin` are never read in OTTY tabs. On macOS, Homebrew's
   `eval "$(/opt/homebrew/bin/brew shellenv)"` lives in `~/.zprofile`, so
   `PATH` lacks Homebrew in every OTTY tab.
2. **`ZDOTDIR` stays set to `~/.config/otty`** for everything started
   from an OTTY tab: nested zsh, tmux, editors, agents run by hand.
   `otty.zsh` never unsets it. The owner's Claude Code session has
   `ZDOTDIR=/home/kemokempo/.config/otty`. Since plugins-on-trust 06,
   programs OTTY starts directly (agent tabs, plugin programs, hidden
   terminals) do not get it from a tab
   (`crates/app/shell/src/session.rs:377`). Programs started from a shell
   tab still do.
3. **Tools that write to `$ZDOTDIR` write into OTTY's config folder.**
   Seen in `~/.config/otty` on the owner's machine:
   - `.zshenv` holding `. "$HOME/.cargo/env"`, written by the rustup
     installer run in an OTTY tab. Other terminals never read it.
   - Four `.zcompdump*` files from `compinit` / oh-my-zsh.
   - A `.zsh_history`. On macOS `/etc/zshrc` sets
     `HISTFILE=${ZDOTDIR:-$HOME}/.zsh_history`, so history of OTTY tabs
     goes there instead of the user's `~/.zsh_history`.
4. **OTTY rewrites the wrapper `.zshrc` again and again.** It is written at
   each start, each time settings are applied and at each quick launch of
   a plain shell (`integration.rs:80, 96`). An installer that appended to
   `$ZDOTDIR/.zshrc` (conda init, nvm and others) loses its lines. The
   bash files `otty.bash` and `otty.bashrc` go into the config folder
   too (`integration.rs:114-131`).
5. **A stale `ZDOTDIR` reaches the login shell OTTY asks.**
   `ask_login_shell` (`crates/app/login-shell/src/ask.rs:43-47`) starts
   the user's shell with OTTY's own environment, and its dropped
   variables (`ask.rs:29`) do not include `ZDOTDIR` or
   `OTTY_ORIG_ZDOTDIR`. `own_env()` (`ask.rs:59-67`), used when the shell
   gives nothing, keeps them too. This matters when OTTY itself runs
   with `ZDOTDIR=~/.config/otty`, for example when it was started from an
   OTTY tab. The asked `zsh -l -i` then:
   - reads the stray `.zshenv` and the wrapper `.zshrc` of the config
     folder, and skips the user's `~/.zshenv` and `~/.zprofile`;
   - prints `ZDOTDIR`, so the kept copy passes it to every program OTTY
     starts directly.
   The plugin process asks on its own and has the same problem. When OTTY
   is started from the desktop, `ZDOTDIR` is not set and none of this
   happens.
6. **bash tabs are not login shells.** A tab starts bash with
   `--rcfile otty.bashrc` and no `-l` (`session.rs:99-107`,
   `integration.rs:135`), so the user's `~/.bash_profile` is never read
   in OTTY tabs.
7. **The docs describe the old way.**
   `docs/public/Terminal/Command Blocks.mdx:121` says OTTY sets `ZDOTDIR`
   to a folder of OTTY whose `.zshrc` loads the user's.

## What to build

Do it as kitty and ghostty do:

1. **A dedicated integration folder.** Use a folder only OTTY uses,
   under OTTY's data folder (`app.data_dir`, `crates/app/otty/src/app.rs:125`):
   `…/otty/shell-integration/zsh/` and `…/otty/shell-integration/bash/`.
   It must not be the config folder. All three callers move to it:
   `startup.rs`, `dispatch/settings.rs` and `dispatch/quick_launch.rs`
   (→ `launch_check.rs`). The bash files move too.
2. **A `.zshenv` in it is the only file zsh reads from there.** It does
   this at once:
   - puts `ZDOTDIR` back to the user's original value, or unsets it when
     there was none (`OTTY_ORIG_ZDOTDIR`, or a flag that it was unset);
   - sources the user's own `.zshenv` from that place;
   - arranges for `otty.zsh` to load after the user's `.zshrc`, for
     example with a one-shot `precmd` hook, as kitty does.

   zsh then reads the user's `.zprofile`, `.zshrc` and `.zlogin` from
   their normal place, and nothing below the tab sees OTTY's folder.
3. **bash tabs start as a login shell (`-l`)**, as kitty and ghostty do,
   so the user's `~/.bash_profile` is read (owner decision). A login
   bash ignores `--rcfile`, so the integration loads another way. For
   example, ghostty starts `bash --posix` with `ENV` naming its script.
   That script turns POSIX mode off, then reads `/etc/profile` and the
   first of `~/.bash_profile`, `~/.bash_login` or `~/.profile` itself,
   then the integration.
4. **The login-shell ask does not pass on an inherited `ZDOTDIR`**
   (owner decision), in `crates/app/login-shell/src/ask.rs`:
   - before it starts the shell, it puts back the user's original
     `ZDOTDIR` (from `OTTY_ORIG_ZDOTDIR`), or removes `ZDOTDIR` when there
     was none;
   - `ZDOTDIR` and `OTTY_ORIG_ZDOTDIR` join the dropped variables of the
     kept copy and of `own_env()`.
5. **Clean up the old files.** Remove the wrapper `.zshrc`, `otty.zsh`,
   `otty.bash` and `otty.bashrc` that OTTY wrote into `~/.config/otty`.
   - Do not delete `.zshenv`, `.zsh_history` or `.zcompdump*` there: they
     may hold the user's lines.
   - Tell the user once instead, for example in the log or the release
     notes.
6. **The docs.** Update `docs/public/Terminal/Command Blocks.mdx` to the
   new way for zsh and bash.
7. **Tests**, with a real zsh or bash in a temp home when it is installed:
   - `ZDOTDIR` is the original value, or unset, inside the tab;
   - the user's `.zshenv`, `.zprofile` and `.zshrc` are all read;
   - a bash tab reads `~/.bash_profile`, and its integration hooks are
     active;
   - the zsh integration hooks are active;
   - nothing is written into the config folder;
   - with `ZDOTDIR` set in OTTY's own environment, the asked login shell
     reads the user's own start files, and the kept copy and
     `own_env()` have no `ZDOTDIR` or `OTTY_ORIG_ZDOTDIR`.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07. plugins-on-trust 06 did not touch the integration; every
  point still holds. Added: the third caller (quick launch), the bash
  files in the config folder, the stale `ZDOTDIR` in the login-shell ask
  (point 5), bash as a login shell and the docs. Point 2 notes that since
  06 programs OTTY starts directly no longer get `ZDOTDIR` from a tab.
- 2026-11-28, owner decided: the login-shell ask does not pass on an
  inherited `ZDOTDIR` / `OTTY_ORIG_ZDOTDIR`; all callers move to a folder
  under `app.data_dir`, the bash files too; bash tabs start with `-l`;
  this issue is worked on first.
- Dropped: "check whether the integration still loads in a login bash".
  The owner decided that bash tabs start as login shells, so What to
  build step 3 now covers it.
