# 16 Typed errors across the plugin process

Status: ready-for-agent

Decided with the owner on 2026-11-29, after 15 (1b1a8ba9). Line numbers
are at `1b1a8ba9`.
Severity: low

## Problem

1. After 15, the plugin process answers with `Refusal`
   (`crates/plugins/process/src/refusal.rs`), a `serde` type, but the
   errors of the manifest, the loader and the engine cross it as text:
   `Refusal::Manifest(text)`, `Load(text)`, `EngineSetup(text)`,
   `RemoveCompiled(text)`, and `CompilerError` in releases keeps its reason
   as text. The owner wants them typed the same way as everything else.
2. The host turns the WIT `host-error` into its own types by hand. wasmtime's
   `bindgen!` has `trappable_error_type`, which lets host functions return
   the crate's own error type and generates the conversion, as
   wasmtime-wasi does for its file system and stream errors.
3. `crates/surface/src/search.rs` keeps a bare `.unwrap()` on
   `start_state_forward` in production code.
4. The plugin repos carry versions that move with every change
   (`../otty-plugin-anthropic` 0.2.22 / manifest 0.0.5, openai 0.2.21 /
   0.0.5, opencode 0.1.15 / 0.0.4, template 0.1.15 / 0.1.15), although
   nothing is released.

## What to build

1. `ManifestError`, the host's `LoadError` and `EngineError`, and what they
   hold (`ContractError`, `Contract`, `ContractVersion` and the like) derive
   `serde`, and `Refusal` and `CompilerError` carry them as values, not
   text. A system reason that can not cross as it is (an `io::Error`, a
   wasmtime error) stays data inside a variant, as AGENTS.md says. Bump
   `BUILD_ID` (`message.rs`) to the next protocol number.
2. Use `trappable_error_type` in the host's `bindgen!` where it makes the
   host operations simpler: they return the host's own `thiserror` type
   and `?` works; the generated code turns it into the WIT `host-error`.
   If it does not fit a contract, keep the hand conversion there and say
   why. The WIT files may change if that is the clean way (nothing is
   released; owner, 2026-11-29); then the SDK and the four plugin repos
   change with them in the same issue.
3. `search.rs`: `.unwrap()` becomes `.expect("…")` with a plain reason,
   no behaviour change.
4. The four plugin repos: version `0.0.1` in `otty-plugin.toml` and
   `Cargo.toml` (owner: until the plugins are released on their own, their
   version stays 0.0.1 and is not raised with each change). Their tests
   still pass against the local SDK.

No visible text change; tests compare variants.

## Comments
