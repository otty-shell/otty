# 12 The zsh integration keeps the user's zsh files and folders

Status: ready-for-agent
Severity: high

Found on the owner's machine on 2026-11-27; not part of the review.

## Problem

`otty_app_shell::integrate` (`crates/app/shell/src/integration.rs`) is
given OTTY's config folder (`crates/app/otty/src/dispatch/settings.rs`,
`app.config_dir`). It sets `ZDOTDIR` to that folder itself
(`~/.config/otty`) and writes a wrapper `.zshrc` there, which sources the
user's `~/.zshrc` and then `otty.zsh`. zsh reads all its start files from
`$ZDOTDIR`, so:

1. **Only `.zshrc` is wrapped.** The user's `~/.zshenv`, `~/.zprofile`
   and `~/.zlogin` are never read in OTTY tabs. On macOS, Homebrew's
   `eval "$(/opt/homebrew/bin/brew shellenv)"` lives in `~/.zprofile`, so
   `PATH` lacks Homebrew in every OTTY tab.
2. **`ZDOTDIR` stays set to `~/.config/otty`** for everything started
   from an OTTY tab: nested zsh, tmux, editors, agents. The owner's Claude
   Code session has `ZDOTDIR=/home/kemokempo/.config/otty`.
3. **Tools that write to `$ZDOTDIR` write into OTTY's config folder.**
   Seen in `~/.config/otty` on the owner's machine:
   - `.zshenv` holding `. "$HOME/.cargo/env"`, written by the rustup
     installer run in an OTTY tab. Other terminals never read it.
   - Four `.zcompdump*` files from `compinit` / oh-my-zsh.
   - A `.zsh_history`. On macOS `/etc/zshrc` sets
     `HISTFILE=${ZDOTDIR:-$HOME}/.zsh_history`, so history of OTTY tabs
     goes there instead of the user's `~/.zsh_history`.
4. **OTTY rewrites the wrapper `.zshrc` on every start.** An installer
   that appended to `$ZDOTDIR/.zshrc` (conda init, nvm and others) loses
   its lines.

## What to build

Do it as kitty and ghostty do:

1. **A dedicated integration folder.** Use a folder only OTTY uses, for
   example under OTTY's data folder: `…/otty/shell-integration/zsh/`. It
   must not be the config folder.
2. **A `.zshenv` in it is the only file zsh reads from there.** It does
   this at once:
   - puts `ZDOTDIR` back to the user's original value, or unsets it when
     there was none (`OTTY_ORIG_ZDOTDIR`, or a flag that it was unset);
   - sources the user's own `.zshenv` from that place;
   - arranges for `otty.zsh` to load after the user's `.zshrc`, for
     example with a one-shot `precmd` hook, as kitty does.

   zsh then reads the user's `.zprofile`, `.zshrc` and `.zlogin` from
   their normal place, and nothing below the tab sees OTTY's folder.
3. **The bash integration** (`--rcfile otty.bashrc`) gets the same check:
   - a login bash ignores `--rcfile`, so check whether the integration
     still loads there;
   - the user's `~/.bash_profile` must still be read.
4. **Clean up the old files.** Remove the wrapper `.zshrc` and `otty.zsh`
   that OTTY wrote into `~/.config/otty`.
   - Do not delete `.zshenv`, `.zsh_history` or `.zcompdump*` there: they
     may hold the user's lines.
   - Tell the user once instead, for example in the log or the release
     notes.
5. **Tests**, with a real zsh in a temp home when zsh is installed:
   - `ZDOTDIR` is the original value, or unset, inside the tab;
   - the user's `.zshenv`, `.zprofile` and `.zshrc` are all read;
   - the integration hooks are active;
   - nothing is written into the config folder.

## Comments
