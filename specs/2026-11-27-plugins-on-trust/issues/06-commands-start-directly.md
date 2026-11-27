# 06 Commands start directly with the login shell's environment

Status: ready-for-agent
Blocked by: 01

Moved from issue 05 of the review `specs/2026-11-25-agents-review`.

## Why

OTTY starts programs through the user's login shell, so that `PATH`
from `~/.zshrc` or `~/.zprofile` is used. A program installed by nvm, and
the `node` it needs, are found that way. The places that do this:

- agent tabs (`crates/app/shell/src/session.rs` `command_session`);
- programs of plugins (`agents/io/src/plugin_programs.rs`,
  `agent_program.rs`);
- hidden terminals (`hidden_terminal.rs`).

Each builds a script such as `exec 'claude' '--resume' 'a1'`, quoted for
POSIX shells by `quote_word` (`crates/app/shell/src/login.rs`). This is
wrong for fish and for every other shell that is not POSIX (nushell,
xonsh, elvish, tcsh):

- In fish, `\'` inside single quotes is an escaped quote. The argument
  `a\' ; touch /tmp/p ; #` leaves the quotes and runs `touch`.
- An honest argument with `\` arrives changed.

VS Code and Zed instead ask the login shell for its environment once,
then start programs directly.

## What to build

1. **Ask for the environment once.**
   - The first time OTTY needs it in a run, it asks the user's login shell
     (`$SHELL -l -i -c` with a fixed script) for its whole environment.
   - The script has no user data in it, so quoting does not matter in any
     shell. Mark the output so that start-file noise is skipped; see how
     `shell_variable.rs` marks it today.
   - Keep the environment for the rest of the run.
   - Bound the time and fall back to OTTY's own environment, with a log
     line, if the shell fails or is too slow.
2. **Start every program directly.** This covers agent tabs (in the PTY),
   programs of plugins, conversations with programs and hidden terminals:
   - find the program on that environment's `PATH`, or use it as given
     when it is a path;
   - pass the argument list as is, with no shell;
   - use that environment, with the command's own variables on top.
3. **When a program is not found,** ask for the environment again once,
   so a just-installed agent is found without restarting OTTY.
4. **The shell is no longer run for each lookup.** The program lookup
   (`program_lookup.rs`), `--version` (`version.rs`) and reading one
   variable (`shell_variable.rs`) use the kept environment instead.
5. **One function writes a command as a line,** for showing and copying
   it (Copy command). It lives in `otty-app-shell`:
   - it quotes for the user's shell, POSIX or fish;
   - it refuses variable names that are not `[A-Za-z_][A-Za-z0-9_]*` (the
     permission rules that checked them go away in 02);
   - `quoted` in `crates/agents/src/command.rs` and the `Display` of
     `AgentCommand` go away; the app turns a command into text.
6. **Tests.**
   - Arguments with `'`, `\`, spaces and `$` arrive unchanged.
   - Parsing the marked environment output.
   - Lookup on a given `PATH`.
   - The line for POSIX and for fish.
   - A bad variable name is refused.

## Comments
