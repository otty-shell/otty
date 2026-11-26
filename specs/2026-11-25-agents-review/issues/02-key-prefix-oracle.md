# 02 `key.has-prefix` can not spell out a key

Status: done
Severity: high (checked by the coordinator)

## Problem

A plugin never gets a key as text: it gets a handle, and the host reads
the key from its place only when it is used. With a handle a plugin may
call `fingerprint()`, `jwt-claims()`, `given-in-otty()` and
`has-prefix(text)` (WIT `crates/plugins/sdk/wit/host/0.1.0/host.wit:90-105`).
`has-prefix` exists to tell an admin key from an ordinary one; the
official plugins call only `has_prefix("sk-ant-admin")` (anthropic) and
`has_prefix("sk-admin")` (openai, template).

The host accepts any text and any number of calls
(`crates/plugins/host/src/operations/keys.rs:42`, `keys/key_text.rs:57`).
A plugin tries "a", "b", … then "sk-a", "sk-b", …: at most 64 tries per
character, a 100-character key in a few thousand calls, milliseconds. It
then has the key as text and can send it to a declared host, write it to a
file it may write, put it in a need text or Copy report, or pass it as a
`*` argument of a `starts` command. Every key the part reaches is exposed:
agents' key files, the keyring, variables, and admin keys the user typed
into OTTY. The install dialog's "OTTY gives it only as a handle" does not
hold.

## Decision (owner, 2026-11-26)

Variant A: a part declares the prefixes it may compare keys with.

- Optional part permission `key_prefixes = ["sk-ant-admin"]`, one list for
  all keys of the part (files, keyring, variables, keys given in OTTY).
- `has-prefix(text)` answers only for a `text` in that list; any other
  text, and any call from a part with no `key_prefixes`, gets a host error
  "the prefix is not declared in the manifest" (an error, not `false`, so
  the author sees why). The other key functions work as before.
- A permission line "Checks whether a key starts with `sk-ant-admin`"
  appears only when the list is set; it is part of the update diff.
- The SDK test host enforces the same rule (until issue 16 shares the
  code).

Rejected: limiting the number of calls (the key still leaks over days of
5-minute reads), limiting the text length (not general: some keys are
secret from the first character), deciding key kinds in OTTY (that would
be provider-specific code).

Not covered here: a part allowed both a key and a host can send the key to
that host in a header (issue 10, point 3).

## What to build

1. `key_prefixes` in agent and provider part permissions
   (`otty-plugin-manifest`), parse and permission line (i18n where it is app
   text).
2. The host check in `operations/keys.rs` `has_prefix`; the same in
   `crates/plugins/sdk/src/test_host`.
3. `key_prefixes` in the manifests of `../otty-plugin-anthropic`,
   `../otty-plugin-openai`, `../otty-plugin-template` (the prefixes their
   code checks) and in `crates/plugins/host/tests/example` if it calls
   `has_prefix`; bump their versions. OpenCode does not call it.
4. Tests first: a declared prefix answers; an undeclared one is an error;
   a part with no list gets an error; char-by-char guessing gets only
   errors; the permission line; the test host agrees.

## Comments
