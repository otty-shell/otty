# 06 Only https pages open

Status: ready-for-agent
Severity: medium

## Problem

`[plugin] repository` is not checked at manifest parse
(`crates/plugins/manifest/src/manifest.rs:156, 203-226`). It reaches
`xdg-open` / `open` through "Open plugin repository"
(`agents/core/src/model/needs.rs:614-624`) and for local plugins through
`plugins/core/src/types.rs:47-56` → `reducer.rs:144`. The opener
(`crates/app/features/agents/io/src/browser.rs:21`) checks no scheme:
`file:///…/payload.desktop`, `vscode:`, `smb:` or on macOS `-aCalculator`
open on one click. Need pages, key pages and usage pages already require
https; this one does not. `OpenPage` from the core
(`need.rs:77`, `key_dialog.rs:122`, `menu_actions.rs:51`) passes text
through. The label of an open-page need splits the host by hand
(`model/needs.rs:247`): `https://console.example.com@evil.io/` shows
"Open console.example.com@evil.io".

Duplication in the same place: `start_browser` is the same in
`agents/io/src/browser.rs:21` and `containers/io/src/effects.rs:487`
(both `Result<(), String>`); Plugins mode borrows the Agents one
(`otty/src/dispatch/plugins.rs:90-95`). The `is_https` check is written
three times (`agents/src/part_need.rs:270`, `manifest.rs:448`,
`manifest/src/agent_program.rs:175`); the manifest copies do not check for
a host.

## What to build

1. `repository` must be `https://` with a host, refused at parse.
2. One page opener for the app (shared crate, typed error) that refuses
   anything but `https://` with a host; Agents, Plugins and Containers use
   it.
3. One `is_https` rule, one URL parse for the shown host.
4. Tests for `file:`, a custom scheme, a leading `-`, `user@host`.

## Comments
