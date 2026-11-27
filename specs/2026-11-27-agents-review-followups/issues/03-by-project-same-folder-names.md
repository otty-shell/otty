# 03 By project keeps folders with the same name apart

Status: needs-triage

Moved from issue 13 of `specs/2026-11-25-agents-review`. Line
numbers are at `3187214e`. Re-check it against ADR 0002 after
`specs/2026-11-27-plugins-on-trust` issue 02: part of it may touch code
that is gone, or be fixed by issue 01 there.
Severity: medium

## Problem

`crates/app/features/agents/core/src/model/usage_groups.rs:154-158,
212-226` groups usage rows by their shown name. On the By project tab the
name is the last folder of the path, so `~/a/otty` and `~/b/otty` merge
into one "otty" row with their tokens and money added up. Hover and pick
match by that name too (`view/usage_block.rs:104, 114`).

## What to build

Group by the real key (folder path, model, profile id) and compute the
shown name afterwards; when two shown names are the same, show enough of
the path to tell them apart. Test with two folders of the same name.

## Comments
