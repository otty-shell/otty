# AGENTS Instructions

General context lives in [README.md](./README.md) at the repository root.

## Agent skills

### Issue tracker

Issues are tracked as local Markdown under `specs/<feature>/`. See `docs/agents/issue-tracker.md`.

### Triage labels

Triage uses the default canonical label vocabulary. See `docs/agents/triage-labels.md`.

### Domain docs

Domain documentation uses the single-context layout. See `docs/agents/domain.md`.

## Rules

- Use English for all repository content, including comments, documentation, commit messages, and test data. Non-English text is allowed only when it is necessary for testing.
- Use plain, direct language in chats and repository content, including specifications. Prefer everyday explanations to technical jargon. Use technical terms only when they are necessary or widely understood, and explain less common terms in plain language when first used.
- You MUST write the tests before writting the implementation.
- You MUST write tests only for business-significant packages such as usecases, repositories, helpers, and domain logic. Do not add tests for infrastructure/bootstrap packages such as lifecycle, config, metrics, logging, or server wiring unless they contain business-significant behavior.
- The tests of a module live in that module, in `#[cfg(test)] mod tests { ... }` at its end, not in a separate `tests.rs` file (a crate's `tests/` folder of integration tests is another thing). When the tests of a module grow too large, split the module by its responsibilities, and its tests go with each part.
- Test helpers of a crate live in one module named `testing` at the crate root (`src/testing.rs`, or `src/testing/` when it grows), declared as `#[cfg(test)] mod testing;` in `lib.rs` or `main.rs`. A helper that needs the private parts of one module is a `#[cfg(test)] mod testing` inside that module. Helpers shared by several app crates live in `otty-app-testing`. A public module behind a cargo feature that gives other crates test values (such as `fixtures` in `otty-containers`) keeps its own name.
- You MUST use `mockall` for mocks in RUST code
- You MUST ask me before installing the new dependencies with dependency description and reason.
- You MUST prefer simple, direct, readable code with explicit business logic. Avoid clever generics, macros, type gymnastics, and dense control flow when straightforward code is easier to understand.
- You MUST keep each source file focused on one cohesive responsibility. When one file combines multiple independent responsibilities or becomes difficult to navigate, split it into clearly named modules and files, with each file owning one responsibility. Do not split tightly coupled logic solely because of line count, and do not introduce empty, pass-through, or speculative modules.
- Rust modules MUST be organized in this order: imports; structs with their implementations; public functions; private functions; tests. Each struct declaration MUST be followed immediately by its related implementations before declaring the next struct. Within a struct's implementations, use this order: getters; constructors and other logic methods; `#[cfg(test)]` implementations; trait implementations. Use `crates/ui/terminal/src/text/runs.rs` and `crates/ui/terminal/src/text/draw.rs` as good examples of this layout.
- You MUST separate distinct logical phases inside Rust functions with a single blank line, including input preparation, validation or branching, external or repository I/O, state changes, and result construction. Keep statements that form one tightly coupled operation together; do not add a blank line after every statement mechanically.
- You MUST NOT create abstractions by default. Every new trait, interface, layer, factory, manager, service, or extension point MUST solve a current problem and be briefly justified. "Maybe useful later" is not a valid justification; use a concrete implementation or private function instead.
- You MAY introduce an abstraction only when it has multiple real implementations, crosses an actual infrastructure boundary, protects domain or usecase code from infrastructure, removes duplication with the same business meaning and reason to change, or makes testing significantly simpler without hiding logic.
- You MUST prefer meaningful domain names over generic names such as `Manager`, `Processor`, `Helper`, `Service`, or `Util`. Split functions, files, and layers only when doing so improves the current design and readability.
- You MUST apply DRY only when duplicated logic has the same business meaning and changes for the same reason. Duplication is acceptable when extraction would create a vague or harder-to-read abstraction, and speculative traits, configuration, factories, placeholder layers, and unused extension points are forbidden by YAGNI.
- crate names MUST stay prefixed with `otty-`.
- Every new crate MUST get a short `README.md` when it is created: the crate name as the title and, in a few plain sentences, why the crate exists (for a feature, also which places of the window it fills; and what it must not depend on, if that is why it is separate). No module, type or data flow lists. Its `Cargo.toml` MUST point at it with `readme = "README.md"`.
- Prefer `format!("{value}")`-style interpolation instead of passing variables as separate arguments when formatting strings.
- You MUST add concise documentation comments to new public items to communicate intent.
- Prefer borrowing over cloning; pass `&T`/`&str` where possible and keep ownership at boundaries.
- Avoid unnecessary heap allocations; use slices and references for read-only data.
- Use `Result`/`Option` for error handling; no `unwrap()` in production code (prefer `expect()` with context during initialization).
- Every error has a type of its own in the crate where it happens, deriving `thiserror::Error`, and is propagated with `?`. Do not use `String` or `Box<dyn Error>` as an error in production code, and do not put the errors of many crates into one shared crate. A system reason that cannot be kept as it is (such as an `io::Error` crossing a process) is kept as data inside a variant. `anyhow` is allowed only in tests and examples, as a dev-dependency. Types generated from WIT (by wasmtime's `bindgen!` or `wit-bindgen`) are left as they are: at the boundary they are turned into the crate's own `thiserror` types.
- Keep APIs minimal. In the library crates under `crates/`, except `crates/app/`, make APIs trait-based and use associated types for event/action contracts. `otty-ui-kit` (`crates/ui/kit`) is the exception: its components are builder structs that take `Fn(..) -> Message` callbacks, with an action enum where a component reports several kinds of actions. In `crates/app/`, add a trait only under the abstraction rules above.
- Do not expose struct fields as `pub`; use idiomatic Rust accessors for reads (`field()` or `is_*` for booleans), and prefer domain-specific mutators for writes (use `set_*` only when a generic setter is the clearest option, or keep mutation local to the module). Exception: plain input/context structs with no invariants to protect (e.g. feature `Ctx` types passed into `reduce`) MAY use `pub(crate)` fields directly, or `pub` fields when the struct crosses a crate boundary — accessors would be unnecessary boilerplate for parameter bags.
- For `match` on `enum`, prefer a wildcard arm (`_ => ...`) by default for fallback logic.
- Document public items with concise doc comments and examples.
- The app lives in `crates/app/`: the binary `crates/app/otty` (package `otty`) with its feature and helper crates.
- The app architecture is checked by the compiler and clippy: which crates under `crates/app/` may depend on which, and the `clippy.toml` bans of each crate. Add a rule only as a crate dependency limit or a clippy ban, and first plant a violation to see the check fail. How a feature crate is laid out inside is free and left to review.
- You MUST run the linters, checks and tests below before finishing your work, but only when the change touches Rust: `*.rs` files, `Cargo.toml` or `Cargo.lock`, or the Rust configuration (`rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `deny.toml`, `.cargo/`, `.config/nextest.toml`). A change to documentation, specs or other non-Rust files alone needs none of them.
- Run `cargo +nightly fmt`, `cargo clippy --workspace --all-targets --all-features -- -D warnings` and fix all errors and warnings.
- Run `cargo deny check` and fix all output errors.
- Run `cargo nextest run --workspace --all-features` and `cargo test --doc --workspace --all-features` (nextest does not run doctests); all tests MUST be passed
- Measure coverage only before pushing to the remote repository, not after every change or task: it takes long. Then run `cargo llvm-cov nextest --workspace --all-features` for both the merge base with the target branch and the final worktree. The final line coverage MUST NOT be more than 1 percentage point below the baseline (for example, from 94.3% down to no less than 93.3%). Small drops inside this margin are accepted and need no investigation, so we do not chase every rounding error; a drop beyond it MUST be explained and fixed with tests. Coverage has no fixed minimum.

## Terminal emulation

The VTE parser must cover the full xterm/ECMA-48 sequence set.

Primary references:

- https://vt100.net/emu/dec_ansi_parser
- https://wezfurlong.org/ecma48
- https://ecma-international.org/publications-and-standards/standards/ecma-48/
- https://mitchellh.com/
- https://gitlab.gnome.org/GNOME/vte
- https://github.com/alacritty/vte
- https://github.com/wezterm/wezterm/tree/main/vtparse
- https://github.com/TragicWarrior/libvterm
- https://docs.google.com/spreadsheets/d/19W-lXWS9jYwqCK-LwgYo31GucPPxYVld_hVEcfpNpXg/edit?gid=1724051764#gid=1724051764
- https://wezterm.org/escape-sequences.html#operating-system-command-sequences
