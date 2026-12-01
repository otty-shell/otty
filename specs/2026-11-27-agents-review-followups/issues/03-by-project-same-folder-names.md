# 03 By project keeps folders with the same name apart

Status: done

Moved from issue 13 of `specs/2026-11-25-agents-review`. Line
numbers are at `06a5af23`.
Severity: medium

## Problem

`crates/app/features/agents/core/src/model/usage_groups.rs:162-163, 186`
groups usage rows by their shown name. On the By project tab that name is
the last folder of the path (`:220-223`, through `folder_name` in
`crates/app/domain/src/folder_path.rs:88-97`), so `~/a/otty` and
`~/b/otty` merge into one "otty" row, and their tokens and money are added
up. Hover and pick match by that name too: the view sends the row name
(`view/usage_block.rs:199-222`), the intents carry a `String`
(`event.rs:300, 303`), and the model finds the picked row by name
(`model/usage_block.rs:122-124`).

The other tabs are fine. Profile names are unique across all profiles
(`rename_dialog.rs:193` checks against `profiles().all()`), and By model
is meant to add up each model name.

## What to build

1. By project groups by the folder path, not by the shown name. The
   shown name is computed afterwards; when two shown names are the same,
   show enough of the path to tell them apart.
2. Hover and pick carry the row's key (the folder path on By project),
   not its shown name.
3. Test with two folders of the same name, such as `~/a/otty` and
   `~/b/otty`: two rows, each with its own tokens, and picking one lights
   only that one.

## Comments

- 2026-11-28: re-checked against 06a5af23 after plugins-on-trust 01, 02,
  04, 06, 07. Narrowed to By project, as the owner agreed.
- Dropped: grouping By profile by profile id. Not needed, because
  profile names are unique across all profiles.
- Dropped: grouping By model by another key. That tab already groups by
  the model name, which is what it is meant to show.
- 2026-11-28: done. Rows of By project are keyed by the folder path, and
  hover and pick send that key. Folders of the same name get the folders
  before it until the names differ (`a/otty`, `b/otty`; `~/otty` for a
  folder right in the home; a folder outside the home written whole
  starts with `/`), by `distinct_folder_names` in `otty-app-domain`.
