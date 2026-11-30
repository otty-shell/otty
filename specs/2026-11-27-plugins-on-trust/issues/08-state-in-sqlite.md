# 08 OTTY's state in one SQLite database

Status: done

## Why

OTTY keeps what it knows in five JSON files in `~/.config/otty`, a
5 MB price cache in `~/.cache/otty/prices`, and folders in
`~/.local/share/otty`. The owner lost track of what lives where. Each
JSON file is written by its own copy of the temp-file-and-rename code,
and links between them are kept by hand: removing a plugin edits
`agents.json` through `SavedProfiles::without_plugin` (issue 07 of spec
2026-11-25-agents-review).

One SQLite database gives one place, one way to write, transactions,
and links the database keeps itself. `rusqlite` is already in the build
(`otty-plugin-host`, `otty-plugin-sdk`), so no new dependency.

## Decision (owner, 2026-11-30)

This replaces the decision of 2026-11-27, which kept `settings.json` and
`quick_launches.json` as files.

**Everything OTTY remembers goes into `state.db`.** Files stay only
where other programs read them, and the cache stays what can be deleted
without loss.

| Now | After |
|---|---|
| `~/.config/otty/settings.json` | `state.db`, table `setting` |
| `~/.config/otty/quick_launches.json` | `state.db`, tables `launch_*` |
| `~/.config/otty/modes.json` | `state.db`, table `pinned_mode` |
| `~/.config/otty/plugins.json` | `state.db`, tables `plugin*` |
| `~/.config/otty/agents.json` | `state.db`, tables `profile_*`, `account`, `given_key`, `own_login`, `keyring_allowed` |
| `~/.cache/otty/prices/litellm.json` | `state.db`, table `model_price` (parsed rows only) |
| `~/.cache/otty/plugins` (`.cwasm`) | stays: cache, rebuilt when missing |
| `~/.cache/otty/agent-probe` | stays: the agent writes there |
| `~/.local/share/otty/plugins`, `accounts`, `shell-integration` | stay: files other programs read |
| system keyring | stays: the keys themselves |

- **Where:** `~/.local/share/otty/state.db` on Linux,
  `~/Library/Application Support/otty/state.db` on macOS: the data
  folder the binary already resolves. `~/.config/otty` is no longer
  used.
- **No migration:** OTTY has no release with users to keep, so the old
  JSON files are not read. The owner deletes `~/.config/otty` and
  `~/.cache/otty/prices` by hand after the change.
- **Hand edits** go through export and import (issue 09) or `sqlite3`.
  OTTY does not watch the database for outside changes.
- **Sync between machines** is not part of this. If it ever comes, it
  is a sync layer over the local database, not a remote database OTTY
  works against: a terminal must start without the network. No layer
  for other database engines is built now.
- **Lists that are only ever read and written whole** (launch arguments
  and variables, the hosts of a plugin part) are JSON columns with a
  `json_valid` check. What is looked up or linked is a table.

## The schema

The whole schema: it is the first migration step, `0001_first.sql`.
Table and column names may be adjusted in review; the shape, the keys
and the cascades are the decision. The schema version is not set here:
`rusqlite_migration` keeps it (see "Migrations").

```sql
-- ── Settings ───────────────────────────────────────────────────
-- One row per setting: a new setting needs no schema change, and
-- export is all rows of this table.
CREATE TABLE setting (
    key   TEXT PRIMARY KEY,            -- 'general.language', 'terminal.shell',
                                       -- 'terminal.editor', 'terminal.equalize_panes',
                                       -- 'theme.name'
    value TEXT NOT NULL CHECK (json_valid(value))
) STRICT, WITHOUT ROWID;

-- What OTTY remembers for itself; never exported.
CREATE TABLE app_value (
    key   TEXT PRIMARY KEY,            -- 'agents.found_report_shown',
                                       -- 'plugins.last_update_check',
                                       -- 'prices.fetched_at'
    value TEXT NOT NULL CHECK (json_valid(value))
) STRICT, WITHOUT ROWID;

-- ── Quick launches ─────────────────────────────────────────────
-- The tree: the root folder is the one row with no parent.
CREATE TABLE launch_node (
    id        INTEGER PRIMARY KEY,
    parent_id INTEGER REFERENCES launch_node(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL,        -- order among siblings
    kind      TEXT NOT NULL CHECK (kind IN ('folder', 'command', 'ssh')),
    title     TEXT NOT NULL,
    expanded  INTEGER NOT NULL DEFAULT 0 CHECK (expanded IN (0, 1)),
    UNIQUE (parent_id, title)
) STRICT;

CREATE TABLE launch_command (
    node_id           INTEGER PRIMARY KEY REFERENCES launch_node(id) ON DELETE CASCADE,
    program           TEXT NOT NULL,
    args              TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(args)),
    env               TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(env)),  -- [["K","V"]]
    working_directory TEXT,
    exit_behavior     TEXT NOT NULL
) STRICT;

CREATE TABLE launch_ssh (
    node_id       INTEGER PRIMARY KEY REFERENCES launch_node(id) ON DELETE CASCADE,
    host          TEXT NOT NULL,
    port          INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
    user          TEXT NOT NULL,
    identity_file TEXT,
    extra_args    TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(extra_args)),
    exit_behavior TEXT NOT NULL
) STRICT;

-- ── Modes ──────────────────────────────────────────────────────
CREATE TABLE pinned_mode (
    mode     TEXT PRIMARY KEY,         -- 'containers', 'agents', 'plugins'
    position INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- ── Plugins ────────────────────────────────────────────────────
CREATE TABLE plugin (
    id          TEXT PRIMARY KEY,      -- 'anthropic'
    name        TEXT NOT NULL,
    source_kind TEXT NOT NULL CHECK (source_kind IN ('release', 'local')),
    source      TEXT NOT NULL,         -- release URL or local folder
    version     TEXT NOT NULL,
    tag         TEXT NOT NULL,
    wasm        TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE plugin_file_hash (
    plugin TEXT NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
    tag    TEXT NOT NULL,              -- 'v0.0.1'
    file   TEXT NOT NULL,              -- 'anthropic.wasm'
    hash   TEXT NOT NULL,
    PRIMARY KEY (plugin, tag, file)
) STRICT, WITHOUT ROWID;

CREATE TABLE plugin_part (
    plugin TEXT NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
    kind   TEXT NOT NULL,              -- 'agents.agent', 'agents.provider'
    id     TEXT NOT NULL,              -- 'claude-code'
    is_on  INTEGER NOT NULL CHECK (is_on IN (0, 1)),
    hosts  TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(hosts)),
    PRIMARY KEY (plugin, kind, id)
) STRICT, WITHOUT ROWID;

-- ── Agents ─────────────────────────────────────────────────────
-- A default profile: only what the user changed.
CREATE TABLE profile_default_change (
    agent      TEXT PRIMARY KEY,
    name       TEXT,
    config_dir TEXT,
    CHECK (name IS NOT NULL OR config_dir IS NOT NULL)
) STRICT, WITHOUT ROWID;

CREATE TABLE profile_added (
    agent      TEXT NOT NULL,
    config_dir TEXT NOT NULL,
    name       TEXT NOT NULL,
    position   INTEGER NOT NULL,       -- list order
    PRIMARY KEY (agent, config_dir)
) STRICT, WITHOUT ROWID;

CREATE TABLE profile_hidden (
    agent      TEXT NOT NULL,
    config_dir TEXT NOT NULL,
    PRIMARY KEY (agent, config_dir)
) STRICT, WITHOUT ROWID;

CREATE TABLE account (
    plugin TEXT NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
    id     TEXT NOT NULL,              -- 'org:0000…', 'chatgpt:…'
    name   TEXT,
    hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    PRIMARY KEY (plugin, id)
) STRICT, WITHOUT ROWID;

-- Only the place of a key the user gave, never the key.
CREATE TABLE given_key (
    plugin  TEXT NOT NULL,
    account TEXT NOT NULL,
    slot    TEXT NOT NULL,             -- 'admin'
    kind    TEXT NOT NULL CHECK (kind IN ('file', 'env')),
    place   TEXT NOT NULL,             -- file path or variable name
    PRIMARY KEY (plugin, account, slot),
    FOREIGN KEY (plugin, account) REFERENCES account(plugin, id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

CREATE TABLE own_login (
    id       TEXT PRIMARY KEY,         -- '6f0c1e2a'
    plugin   TEXT NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    agent    TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE keyring_allowed (
    plugin TEXT PRIMARY KEY REFERENCES plugin(id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

-- ── Prices ─────────────────────────────────────────────────────
-- Only the parsed rows; the whole table is replaced on each daily fetch.
CREATE TABLE model_price (
    model              TEXT PRIMARY KEY,
    provider           TEXT,
    input              INTEGER NOT NULL,  -- micro-dollars, as Dollars keeps them
    cached             INTEGER NOT NULL,
    cache_written      INTEGER NOT NULL,
    output             INTEGER NOT NULL,
    long_over_tokens   INTEGER,           -- long-prompt price: all or nothing
    long_input         INTEGER,
    long_cached        INTEGER,
    long_cache_written INTEGER,
    long_output        INTEGER,
    CHECK ((long_over_tokens IS NULL) = (long_input IS NULL))
) STRICT, WITHOUT ROWID;

-- ── Indexes beyond the primary keys ────────────────────────────
-- Every table is read whole at start and kept in memory, so primary keys
-- are enough. The one extra index stops a plugin removal from scanning
-- own_login for the rows it cascades to.
CREATE INDEX own_login_by_plugin ON own_login(plugin);
```

What the schema gives:

- **Removing a plugin is one `DELETE FROM plugin`.** Its parts, hashes,
  accounts, given keys, own logins and keyring consent go with it.
- **Broken data cannot be written:** two siblings with one title, port
  70000, a given key without its account, a part of a plugin that is not
  installed.
- **Prices:** the parsed rows instead of a 5 MB file parsed at every
  start. `prices.fetched_at` in `app_value` replaces the file's age for
  the once-a-day rule.

## What to build

### The store

- A new crate `otty-app-state` (`crates/app/state`) with a README
  (AGENTS.md crate rule). It owns the file, the schema and every query:
  opening, creating the schema, checking `user_version`, and one read
  and one write function per group of tables (settings, quick launches,
  modes, plugins, agents, prices, app values). The functions take and
  give the plain values the features already use (`SettingsData`,
  `QuickLaunchFile`, `SavedProfiles`, `InstalledPlugin`, `PriceTable`,
  the pinned modes). SQL does not leave this crate.
- One crate, not SQL in each io crate: the links between tables cross
  features (an account belongs to a plugin), and the owner wants one
  interface to OTTY's state.
- **One connection for the whole run (owner, 2026-11-30).** The binary
  opens the database once at start, before the first frame, and hands
  the store to the io crates; the connection sits behind a `Mutex`.
  At open: `PRAGMA journal_mode = WAL` (a crash mid-write leaves the
  old state) and `PRAGMA foreign_keys = ON` (SQLite keeps it per
  connection), then the migrations. Two writes queue on the `Mutex`
  instead of racing for the file, so no busy timeout is needed. Queries
  use plain `prepare`: `prepare_cached` needs rusqlite's `cache` feature
  and the `hashlink` crate, and preparing costs microseconds on writes
  this rare (owner, 2026-11-30). The store is used only from
  background works and at start, never from the UI thread while the
  window runs. No pool: SQLite has one writer anyway, and a pool is a
  dependency for many parallel queries, which OTTY does not have.
  Measured on this schema (SQLite 3.50, a real disk): opening a
  connection with its pragmas and one query takes about 290 µs, the same
  query on an open connection about 3 µs, a write transaction about
  620 µs.
- A write of a group replaces that group's rows in one transaction, as
  the whole file is written now. A write of agents rows skips the rows
  of a plugin that is no longer installed, so a removal that lands
  between a read and a write does not fail the save.
- **A copy on every clean exit (owner, 2026-11-30, like VS Code's
  `state.vscdb.backup`).** When OTTY exits normally it keeps
  `state.db.backup` (`VACUUM INTO` a temporary file, then rename). A
  failed copy keeps the previous one. No copy for a read-only or an
  in-memory store.
- A database that is not SQLite or is damaged is moved aside to
  `state.db.broken-<time>`. If `state.db.backup` is good, it becomes the
  database, so only the changes since the last clean exit are lost;
  otherwise a new empty one is created. The user is told which, as a
  broken settings file is told now.
- **When `state.db` cannot be opened at all** (for example the folder is
  not writable), OTTY runs on an empty database in memory and says that
  changes will be lost on exit. Zed and VS Code end the same way.
- Errors: one `thiserror` type of the crate, with the `rusqlite` reason
  kept as data (AGENTS.md error rule).
- Architecture: only the io crates of the features and the binary
  depend on `otty-app-state`; `rusqlite` gets `otty-app-state` in its
  `wrappers` in `deny.toml`, and `rusqlite_migration` gets only
  `otty-app-state`. Plant a violation first to see the check
  fail (AGENTS.md).

### Migrations

- **`rusqlite_migration`** (owner said yes to the new dependency,
  2026-11-30): it needs exactly our `rusqlite ^0.43`, and of required
  dependencies only `log`, which the workspace has. It keeps the schema
  version in `PRAGMA user_version` and runs each missing step in a
  transaction. `refinery` was looked at and does not fit: it supports
  `rusqlite` only up to 0.41 and pulls `regex`, `time`, `url` and
  `walkdir`. Zed has its own code for this (`crates/sqlez`), because it
  has its own SQLite wrapper instead of `rusqlite`.
- The steps are SQL files in the crate, listed in order:

  ```rust
  const MIGRATIONS: Migrations<'static> = Migrations::from_slice(&[
      M::up(include_str!("migrations/0001_first.sql")),
  ]);
  ```

- **Steps are only added.** A step that has landed on the branch is
  never edited, or the owner's own database no longer matches the code.
  Before the first release the steps may be folded back into one
  `0001`, and the owner deletes `state.db` once. Review keeps this rule;
  there is no stored copy of each step's text as in Zed.
- **Before a step runs on a database that has data**, OTTY keeps a copy
  with `VACUUM INTO 'state.db.before-v<N>'`, a built-in SQLite command.
  Only the last copy is kept.
- **A database made by a newer OTTY** (its version is past the last
  step this OTTY knows) is opened read-only: nothing is written, and the
  user is told. Check which error `rusqlite_migration` gives for it.
- **A change SQLite cannot do in place** (a new type, key or check) uses
  SQLite's usual way: make the new table, copy the rows, drop the old
  one, rename the new one, with foreign keys off for the step and
  `PRAGMA foreign_key_check` after it. A step that needs Rust code to
  change data is added the first time one is needed, not now.

### Moving the features onto it

- Settings io, quick-launch io, modes io, agents io (profiles and
  prices) read and write through the store. Their file code goes:
  `settings/io/src/file.rs`, `quick-launch/io/src/launches_file.rs`,
  `modes/io/src/pinned_file.rs`, `agents/io/src/profiles_file/`, the
  kept copy in `agents/io/src/prices.rs`.
- `otty-plugin-releases` writes the installed plugins today
  (`plugins_file.rs`, through `Installer`). It is a library and must not
  depend on an app crate, and pulling `rusqlite` into the store through
  it would pull `wasmtime` too. So `otty-plugin-types` gets a small
  trait for loading and saving the installed plugins and
  `last_update_check`; `Installer` takes it instead of the
  `plugins_file` path; `otty-app-state` implements it. The trait crosses
  a real infrastructure boundary (AGENTS.md abstraction rule); the tests
  of `otty-plugin-releases` use a `mockall` mock.
- After a plugin is removed, Agents mode reads its saved state again
  from the store instead of editing it with
  `SavedProfiles::without_plugin`. `without_plugin` goes if nothing else
  uses it.
- The binary stops resolving `config_dir` for these files; the paths it
  passes become the data folder.
- The READMEs and doc comments that name the old files are updated:
  `crates/app/features/agents/io/README.md`,
  `crates/app/features/plugins/io/README.md`,
  `crates/plugins/releases/README.md`, `crates/plugins/types/README.md`.
  ADRs and research notes are history and stay as they are.

### Tests (first, AGENTS.md)

In `otty-app-state`, against a database in a temp folder:

- a round trip of each group of tables;
- a write that fails halfway changes nothing;
- removing a plugin removes its parts, hashes, accounts, given keys, own
  logins and keyring consent, and leaves other plugins' rows;
- the checks refuse broken rows (sibling titles, port, a given key
  without its account);
- `MIGRATIONS.validate()` passes: every step runs on an empty database;
- a database made by a newer OTTY is not written to; a damaged file is
  moved aside and a new database works;
- an agents write after its plugin is gone saves the rest.

Every later step adds a test of its own: a database at the version
before it, with rows, keeps those rows after the step.

## Not in this issue

- Export and import of settings, quick launches and pinned modes:
  issue 09.
- Restoring tabs and panes at start: not decided by the owner.
- Watching the database for outside edits (`PRAGMA data_version`).

## Comments

- 2026-11-27: first decision: settings and quick launches stay files,
  the rest goes into the database.
- 2026-11-30: owner: everything goes into the database, with export and
  import (issue 09) for hand edits and dotfiles. For comparison: VS Code
  and Zed keep user settings as files (`settings.json`) and only their
  own state in SQLite. OTTY differs because settings are changed in the
  Settings dialog and the owner wants one place. JSON columns stay for
  launch arguments and variables (owner).
- 2026-11-30: owner: one connection behind a `Mutex` instead of a
  connection per operation; `rusqlite_migration` for the schema steps.
- 2026-11-30: owner: no rusqlite `cache` feature, plain `prepare`.
- 2026-11-30: owner: a copy on every clean exit and restore from it on
  damage (VS Code does this); the in-memory fallback stays (Zed and VS
  Code have it too).
- 2026-11-30: done in 2f61978a (store), 6612a6de (settings, quick
  launches, modes), b914f3fc (agents, plugins, copy at clean exit).
  Beyond the issue: `model_price` keyed by `(provider, model)`;
  `position` on `plugin`, `plugin_part`, `own_login`; a second small
  trait `KeptPrices` in `otty-agents` for the kept prices. Left over:
  `SavedFileError::Json` is no longer produced and can go.
