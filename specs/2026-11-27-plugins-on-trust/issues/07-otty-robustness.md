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
   (`releases/src/http.rs`).
4. **The update check stops after 3 skipped releases** that need a newer
   OTTY (`releases/src/choose.rs`). This is only if 03 has not already
   replaced the GitHub listing; then it falls away.
5. **The LiteLLM price download has a size limit**, like the host's
   answers (`crates/agents/src/https.rs`).
6. **Temp files of the compile cache get unique names**
   (`crates/plugins/host/src/cache.rs`, which uses only the process id
   today), so two loads at once do not race.
7. **Tests** for 1, 2, 4 and 6.

## Comments
