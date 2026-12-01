# 06 Only https pages open

Status: done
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

## Level (ADR 0001)

A hole for **Limited** parts too: a `repository` or a page needs no
permission, only the user's click. So it is a bug.

## Decision (owner, 2026-11-27)

- The `url` crate (already in the tree through `bollard` and
  `wasmtime-wasi`) becomes a direct dependency: OTTY parses an address by
  the same WHATWG rules as the browser, so the shown host is the opened
  host.
- Variant A: the type `WebPage` lives in `otty-app-domain`; the opener is a
  new small crate `otty-app-browser`, used by the io crates of Agents,
  Plugins and Containers.
- The opener takes `http` and `https`, because Containers open published
  ports as `http://localhost:8080`. Pages that come from a plugin must be
  `https`.

## What to build

1. `WebPage` (`otty-app-domain`): built only from a parsed `http` or
   `https` address with a host; the only thing the opener accepts. It
   gives the host for labels.
2. `otty-app-browser`: one opener (`xdg-open` / `open`) with a typed
   error, taking a `WebPage`. Agents, Plugins and Containers use it; the
   two `start_browser` copies and the borrowing in
   `otty/src/dispatch/plugins.rs` go away. `OpenPage` and `OpenUrl`
   carry a `WebPage`, not text.
3. One rule for plugin pages in `otty-plugin-manifest`: `https` with a
   host, parsed with `url`. Used at manifest parse for `repository`, usage
   pages, install pages and key pages, and by `otty-agents` for need pages
   (`part_need.rs`). The three `is_https` copies go away.
4. The label of an open-page need shows `WebPage`'s host
   (`model/needs.rs` `open_page_label`).
5. Tests first: `file:`, `smb:`, a custom scheme, a leading `-`,
   `user@host`, `\` in the address, an empty host, `http` refused for a
   plugin page and accepted for a container port.

## Comments

Coordinator, 2026-11-27: done.

- `WebPage` and `PageOpenError` live in `otty-app-domain`. The opener
  `otty_app_browser::open` is used only by the io crates of Agents,
  Plugins and Containers.
- `otty_plugin_manifest::is_plugin_page` is the one rule for plugin pages.
  It is checked at parse for `repository`, usage, plan usage and install
  pages, and in `otty-agents` for need and key pages.
- A need whose page does not parse gets no button. A page read at the
  click (usage, key, repository) that does not parse shows "could not
  open".
- `LinkTarget::Url` in Containers and the page text in `otty-agents` stay
  `String`: they are parsed before they reach the opener.
- Not changed: `host_of` in `crates/agents/src/provider.rs` still reads
  hosts by hand. It decides which provider serves an address and opens
  nothing.
