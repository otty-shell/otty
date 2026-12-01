-- The first step: the whole schema (issue 08 of spec
-- 2026-11-27-plugins-on-trust). A step that has landed is never edited;
-- a change is a new step.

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
                                       -- 'plugins.catalog',
                                       -- 'plugins.catalog_read_at',
                                       -- 'prices.fetched_at',
                                       -- 'modes.pinned_saved'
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
    user          TEXT,                -- none: the SSH default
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
                                       -- 'release': a release of the registry
    source      TEXT NOT NULL,         -- repository URL or local folder
    version     TEXT NOT NULL,
    tag         TEXT NOT NULL,
    wasm        TEXT NOT NULL,
    position    INTEGER NOT NULL       -- list order: as installed
) STRICT, WITHOUT ROWID;

CREATE TABLE plugin_file_hash (
    plugin TEXT NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
    tag    TEXT NOT NULL,              -- 'anthropic-v0.0.1'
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
    position INTEGER NOT NULL,         -- order of the plugin's manifest
    PRIMARY KEY (plugin, kind, id)
) STRICT, WITHOUT ROWID;

-- ── Agents ─────────────────────────────────────────────────────
-- A default profile: only what the user changed. Its id is made from the
-- agent, so it is not kept.
CREATE TABLE profile_default_change (
    agent      TEXT PRIMARY KEY,
    name       TEXT,
    config_dir TEXT,
    hidden     INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    CHECK (name IS NOT NULL OR config_dir IS NOT NULL OR hidden = 1)
) STRICT, WITHOUT ROWID;

-- The name and the folder can change; the id stays. Two profiles of an
-- agent in one folder would be one login.
CREATE TABLE profile_added (
    id         TEXT PRIMARY KEY,
    agent      TEXT NOT NULL,
    config_dir TEXT NOT NULL,
    name       TEXT NOT NULL,
    hidden     INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    position   INTEGER NOT NULL,       -- list order
    UNIQUE (agent, config_dir)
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
    agent    TEXT NOT NULL,
    position INTEGER NOT NULL          -- the order they were made in
) STRICT, WITHOUT ROWID;

CREATE TABLE keyring_allowed (
    plugin TEXT PRIMARY KEY REFERENCES plugin(id) ON DELETE CASCADE
) STRICT, WITHOUT ROWID;

-- ── Prices ─────────────────────────────────────────────────────
-- Only the parsed rows; the whole table is replaced on each daily fetch.
-- A model may have the maker's own price and the prices of providers
-- (clouds, resellers), so a row is kept by both; '' is the maker's own.
CREATE TABLE model_price (
    provider           TEXT NOT NULL DEFAULT '',
    model              TEXT NOT NULL,
    input              INTEGER NOT NULL,  -- micro-dollars, as Dollars keeps them
    cached             INTEGER NOT NULL,
    cache_written      INTEGER NOT NULL,
    output             INTEGER NOT NULL,
    long_over_tokens   INTEGER,           -- long-prompt price: all or nothing
    long_input         INTEGER,
    long_cached        INTEGER,
    long_cache_written INTEGER,
    long_output        INTEGER,
    PRIMARY KEY (provider, model),
    CHECK ((long_over_tokens IS NULL) = (long_input IS NULL))
) STRICT, WITHOUT ROWID;

-- ── Indexes beyond the primary keys ────────────────────────────
-- Every table is read whole at start and kept in memory, so primary keys
-- are enough. The one extra index stops a plugin removal from scanning
-- own_login for the rows it cascades to.
CREATE INDEX own_login_by_plugin ON own_login(plugin);
