# 07 OTTY's own robustness

Status: ready-for-agent
Blocked by: 01

What is left of issue 08 of the review `specs/2026-11-25-agents-review`.
The plugin process (01) replaces its limits on host operations. These
items are about OTTY's own code, not limits on plugins.

## What to build

1. **A FIFO or other special file is never opened as a file.** Check that
   a path is a regular file, after links, before opening it in:
   - `releases/src/package.rs` `read_limited`, which runs while the
     installer lock is held;
   - the host's small-file and line reads;
   - `crates/agents/src/given_key.rs`.

   A FIFO otherwise blocks forever.
2. **`given_key.rs` reads at most a small limit**, such as 64 KiB, instead
   of the whole file.
3. **Release downloads follow redirects only to `https`**
   (`releases/src/http.rs`): ureq's `https_only(true)`, which refuses
   `http` in redirects too.
4. **The update check stops after 3 skipped releases** that need a newer
   OTTY (`releases/src/choose.rs`): each skipped release downloads its
   manifest and its wasm. Done now, while 03 waits for the owner.
5. **The LiteLLM price download has a size limit of its own**
   (`crates/agents/src/https.rs`): an explicit constant and a clear error
   ("the price table is too large") instead of ureq's built-in 10 MB
   limit of `read_to_vec` and its general error.
6. **Temp files of the compile cache get unique names**
   (`crates/plugins/host/src/cache.rs`, which uses only the process id
   today), so two loads at once do not race. Since 01 all plugins load in
   one process, so the id alone is the same for every load: add a counter
   of the process, no new dependency.
7. **Tests** for 1, 2, 4 and 6.

## Comments

- 2026-11-28, owner agreed:
  - a FIFO is refused for a given key too; nobody keeps an agent key in
    one (password managers give keys through a variable or a command,
    such as Claude Code's `apiKeyHelper`);
  - point 5 stays, with an explicit limit and a clear error;
  - point 4 is done now, without waiting for 03.
- Checked against the code on 2026-11-28: `listing.rs` already skips
  what is not a regular file; `small_file.rs`, `lines.rs`,
  `package.rs` `read_limited` and `given_key.rs` open the path with no
  check.
