# 06 Commands start directly with the login shell's environment

Status: done
Blocked by: 01

Moved from issue 05 of the review `specs/2026-11-25-agents-review`.
Agreed with the owner on 2026-11-28 (the decisions are in the steps
below and in Comments).

## Why

OTTY starts programs through the user's login shell, so that `PATH`
from `~/.zshrc` or `~/.zprofile` is used. A program installed by nvm, and
the `node` it needs, are found that way. The places that do this:

- agent tabs and splits (`crates/app/shell/src/session.rs`
  `command_session`);
- programs of plugins and conversations with programs
  (`crates/app/plugin-host/src/plugin_programs.rs`, `agent_program.rs`);
- hidden terminals (`crates/app/plugin-host/src/hidden_terminal.rs`);
- the program lookup, `--version` and reading one variable
  (`crates/app/features/agents/io/src/program_lookup.rs`, `version.rs`,
  `shell_variable.rs`), each a new shell every time.

Each builds a script such as `exec 'claude' '--resume' 'a1'`, quoted for
POSIX shells by `quote_word` (`crates/app/login-shell/src/login.rs`).
This is wrong for fish and for every other shell that is not POSIX
(nushell, xonsh, elvish, tcsh):

- In fish, `\'` inside single quotes is an escaped quote. The argument
  `a\' ; touch /tmp/p ; #` leaves the quotes and runs `touch`.
- An honest argument with `\` arrives changed.

It is slow too: opening Agents mode with three agents starts `zsh -l -i`
about eight times, 0.3 to 1 second each with oh-my-zsh.

VS Code and Zed instead ask the login shell for its environment, keep
it, and start programs directly. Zed also asks once in each project
folder, so that direnv, asdf and mise give the project's own tools.

## What to build

1. **`otty --print-env`.** The same binary prints its whole environment
   as JSON on standard output, between two marks, and exits. Like
   `--plugin-host`, it starts no window. JSON keeps values with line
   ends, which the lines of `env` break.
2. **Ask the login shell for its environment.**
   - Run `$SHELL -l -i -c '"$OTTY_EXE" --print-env'`, with `OTTY_EXE` set
     to the path of the running binary. The path goes in a variable, not
     in the script, so the script has no data in it and the same text
     works in sh, bash, zsh, fish and tcsh.
   - The shell starts without the OTTY shell integration (its files
     would take the place of the user's start files, see followup 12).
   - Take the JSON between the marks, so the noise of start files is
     skipped.
   - Drop `PWD`, `OLDPWD`, `SHLVL` and `_`, and `OTTY_EXE`.
   - Bound the time (10 seconds, as now). If the shell fails, is too slow
     or is a shell this script does not fit (nushell, xonsh, elvish),
     use OTTY's own environment and write a log line.
   - The code lives in `otty-app-login-shell`, so the app and the plugin
     process use the same function.
3. **Keep the environment.**
   - One copy taken in the home folder, the first time it is needed in a
     run; asked off the UI thread.
   - One copy for each project folder an agent starts in, taken in that
     folder, so the project's tool versions from mise, asdf or direnv
     are used.
   - Each process keeps its own copies: the app and the plugin process
     each ask on their own. Nothing changes in the protocol between them.
   - There is no timer: a copy lives to the end of the run unless step 4
     asks again.
4. **Ask again when something is missing.**
   - When a program is not found on the kept `PATH`, or a variable that
     is read is not set, the copy is asked for again and the lookup is
     tried once more. So an agent that "Install" just added to `PATH` in
     `.zshrc`, or a key just exported there, is found without restarting
     OTTY.
   - At most once a minute for each copy, so a program or a variable
     that is really missing does not start a shell on every check.
5. **Start every program directly.** This covers agent tabs and splits
   (in the PTY), programs of plugins, conversations with programs and
   hidden terminals:
   - find the program on the kept `PATH`, or use it as given when it is a
     path;
   - pass the argument list as is, with no shell;
   - use the kept environment, the project folder's copy for a tab or a
     split in a project, with the command's own variables on top.
6. **No shell for each lookup.** The program lookup (`program_lookup.rs`),
   `--version` (`version.rs`) and reading one variable
   (`shell_variable.rs`) use the kept environment. `exec_script` and
   `quote_word` go away from `otty-app-login-shell`.
7. **One function writes a command as a line,** for showing and copying
   it (Copy command, a need's line, Add account). It lives in
   `otty-app-shell`:
   - it quotes for the user's shell: fish quoting for fish, POSIX quoting
     for every other shell;
   - it refuses variable names that are not `[A-Za-z_][A-Za-z0-9_]*`, as
     `KeyRef::is_variable_name` (`crates/agents/src/given_key.rs`) checks;
   - `quoted` in `crates/agents/src/command.rs` and the `Display` of
     `AgentCommand` go away; the app turns a command into text.
8. **Tests.**
   - Arguments with `'`, `\`, spaces and `$` arrive unchanged.
   - Parsing the marked output: noise before and after, a value with a
     line end, a missing mark.
   - The dropped variables are gone.
   - Lookup on a given `PATH`, and a path used as given.
   - Asking again when a program or a variable is missing, and not
     sooner than a minute after the last time.
   - The project folder's copy is used for a tab in that folder.
   - The line for POSIX and for fish; a bad variable name is refused.

## Comments

- 2026-11-28, owner agreed:
  - the environment comes from `otty --print-env` as JSON, with the path
    of the binary in `OTTY_EXE`, as VS Code and Zed run their own binary;
  - the app and the plugin process each ask on their own;
  - `PWD`, `OLDPWD`, `SHLVL`, `_` and the OTTY integration are left out;
  - no timer; ask again only when a program or a variable is missing,
    at most once a minute. VS Code keeps one copy until a restart and
    Zed one per open project; neither asks again, but neither installs
    programs, and OTTY's "Install" must find the agent without a restart;
  - one copy per project folder, as Zed does, so mise, asdf and direnv
    keep working in agent tabs as they do today through the shell;
  - Copy command uses fish quoting for fish and POSIX for other shells.
- 2026-11-28, owner approved, follow-up done: every program OTTY starts
  directly gets `PWD` naming the folder it runs in and does not get
  OTTY's own `OLDPWD`, in the terminal too. A program with no folder of
  its own (a program started for an agent, a plugin's program, the
  version check) runs in the home folder, whose copy of the environment
  it gets, not in the folder OTTY itself runs in.
