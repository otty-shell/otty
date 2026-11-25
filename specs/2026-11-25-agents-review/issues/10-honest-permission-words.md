# 10 Permission words say what a permission really allows

Status: needs-triage
Severity: medium

## Problem

1. `terminal` and `talk` give full control of an agent
   (`crates/plugins/host/src/call_terminals.rs`, `call_programs.rs`):
   `send_keys` takes any text (Claude Code runs `!cmd` as a shell command),
   `send_line` to `codex app-server` can start turns. That goes around the
   file and host permissions.
2. The `env` permission also lets the plugin set the variable to any value
   for programs and the login shell (`manifest/src/permissions/check.rs:244`),
   while the dialog says "Reads the variable".
3. Key handles are not tied to hosts (`host/src/operations/http.rs:38-44`):
   any handle can go in a header to any host the part declares. A plugin
   declaring its own host and `~/.claude/.credentials.json` sends the token
   there, while the dialog says "OTTY gives it only as a handle".
4. Only the declared fields of a key file are hidden; the rest of the file
   comes back as text (`operations/keys.rs:84-99`, `keyring.rs`). With
   `fields = ["/x"]` the whole `auth.json`, refresh token included, is read
   under the "only as a handle" wording.
5. `check_host` accepts IP literals and `localhost`
   (`manifest/src/permissions/declared.rs:666`).

## Open question

For each: only change the words in the dialog, or narrow the permission?
Suggested: (1) words now, later a list of allowed keys/methods in the
manifest; (2) a separate "sets" list, refusing loader and shell
variables; (3) each key rule lists the hosts it may go to, shown in the
dialog; (4) give back only declared fields or say "reads the file";
(5) refuse IP literals and localhost for release plugins.

## Comments
