# 02 `key.has-prefix` can not spell out a key

Status: ready-for-agent
Severity: high (checked by the coordinator)

## Problem

`key.has-prefix(text)` (WIT `crates/plugins/sdk/wit/host/0.1.0/host.wit:96`,
host `crates/plugins/host/src/operations/keys.rs:42`,
`keys/key_text.rs:57`) takes any text and can be called without limit. A
plugin tries "a", "b", … then "sk-a", "sk-b", … and learns the whole key
in a few thousand calls. That breaks "a plugin never sees a key".

## What to build

Compare only against prefixes declared in the manifest for that key rule
(for example `sk-ant-admin`), or a short fixed list; refuse any other
text with a host error. A test that a prefix not in the manifest is
refused. Update the SDK test host the same way.

## Comments
