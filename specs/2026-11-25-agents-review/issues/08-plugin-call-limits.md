# 08 Limits on what a plugin call may use

Status: ready-for-agent
Severity: medium (the SQLite one high)

## Problem

A plugin can make OTTY use unbounded memory, disk walking or time:

1. `sqlite.query` caps rows, not bytes
   (`crates/plugins/host/src/operations/sqlite_query.rs:223-247`):
   `SELECT zeroblob(999999999)` over a recursive CTE copies gigabytes with
   `to_vec()` before the 10 s timeout or the wasm memory cap matter.
2. A call's deadline moves later on every wait in HTTP, programs and
   terminals (`calls.rs:145`) with no overall cap: a loop of `http.send` to a
   slow allowed host never ends and never counts as a failure.
3. The 64 MiB cap is per linear memory (`memory_cap.rs:29-33`); `memories`
   stays at the wasmtime default, `tables` / `table_elements` are not set.
   Check what wasmtime 48 allows by default.
4. `files.list("/**")` walks the whole disk (`operations/listing.rs:147`):
   `MOST_FILES` counts only matches, and the deadline does not stop host
   code.
5. `files.read-lines` on a zstd file with a large `offset` decodes without a
   bound (`lines.rs:66`).
6. Opening a FIFO blocks forever: `releases/src/package.rs:629-656`
   (`read_limited`, while holding the installer lock), host
   `small_file.rs:29`, key files; `agents/src/given_key.rs:76` reads with
   no size limit.
7. The update check lists 100 releases (`releases/src/github.rs:80`) and
   downloads the wasm of each newer release that needs a newer OTTY
   (`choose.rs:87-132`): up to about 2 GB per daily check.
8. Release downloads follow redirects without `https_only`
   (`releases/src/http.rs:131-137`).
9. The LiteLLM price fetch uses its own client without the host's answer
   size limit (`agents/src/https.rs`; see issue 17 for merging the two
   clients).
10. The compiled-cache temp file name uses only the process id
    (`host/src/cache.rs:155`): two loads of one plugin at once race.

## What to build

1. Byte cap on query results (about 8 MiB) and `SQLITE_LIMIT_LENGTH`.
2. Total time per call capped (about 2x its deadline), then the call fails
   and counts for pausing the part.
3. Set `memories`, `tables`, `table_elements` limits (or sum memories).
4. `files.list` starts at the fixed start of a declared glob and caps
   entries visited, not only matches.
5. Bound zstd decoding by bytes decoded.
6. `is_file()` before opening user-chosen and plugin paths; size limit on
   `given_key` reads.
7. Stop after a few skipped releases; `https_only(true)` on redirects.
8. Unique temp names in the cache.
Tests for 1, 2, 4, 7.

## Comments
