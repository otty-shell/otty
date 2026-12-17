# 0002 Plugins on trust: a registry, one plugin process, a frozen contract

Status: accepted (owner, 2026-11-27); supersedes 0001; point 5 changed
(owner, 2026-11-28); point 2 changed (owner, 2026-12-01); point 4 changed
(owner, 2026-12-08)

## Context

ADR 0001 kept a sandbox of declared permissions: masks for files and
databases, sites, program rules, key handles, and a Limited or Full
access level per part. The review of 2026-11-25 kept closing holes in it
(issues 01, 02, 04, 09, 10), and issue 08 asked for limits on every host
operation. The owner asked whether this is worth it, and we read how
others do it (sources read on 2026-11-27):

- **VS Code and Cursor:** extensions have full access (Node: files,
  processes, network). They run in a separate extension host process, so
  a crash does not take the window down. The Marketplace verifies
  publishers, scans extensions and can remove a bad one remotely.
- **Zed** (commit 961ac220): wasm extensions, but every command is
  allowed by default (`process:exec` with `*`), `fetch` goes anywhere,
  and there are no limits on memory, time or answer size. They run inside
  the Zed process. Every extension, and every update of it, is a pull
  request to `zed-industries/extensions`, which the Zed team reviews.
- **Orca** (`stablyai/orca`, ef8e033f) and **T3 Code**
  (`pingdotgg/t3code`, c103563d): agent support is code in the app. Third
  parties can add an agent only as an ACP program. Neither has a sandbox:
  Orca runs agents with `--dangerously-skip-permissions` by default, and
  T3 says "an environment is not a sandbox".

None of them lets third parties add accounts, limits and spend for an
agent; OTTY plugins do. The protection all of them rely on is trust in
the source, and a curated list of what may be installed. Strict
permissions cost OTTY a large host and SDK. Every new rule could also
break plugins that worked before.

Two more findings shaped this decision:

- ACP covers talking to an agent in a chat, the current session's
  tokens and cost, and a list of sessions. It has no profiles, accounts,
  limits or spend over time. Agents stay in their own interface in
  OTTY's terminal tabs, so OTTY does not speak ACP.
- WASM inside OTTY's process already catches a plugin's panics, endless
  loops and wasm memory growth. It does not catch what OTTY's own host
  code does for a plugin: a huge query, a walk of the whole disk, running
  out of native memory, a crash in C code. Any of these takes every
  terminal tab down with it.

## Decision

1. **Plugins have full access.** Like VS Code, Cursor and Zed in
   practice: a manifest declares no permissions, the host checks no masks,
   sites or program rules, and a plugin reads keys as text. Install says
   plainly: "This plugin gets full access to your computer. Install only
   plugins from authors you trust." The levels Limited and Full access,
   the permission groups, key handles and the permission diff of updates
   go away.
2. **A registry decides what can be installed.** It is the repository
   `otty-shell/plugins`, with one file `plugins/<id>.toml` per plugin:
   its repository and every allowed version with the commit it is built
   from.
   - A new plugin or a new version is a pull request that changes that
     one file. CI checks it without secrets; a person reviews the code
     between the commits and merges.
   - After the merge OTTY's CI builds the version from that commit and
     keeps the files in an immutable release of the registry repository.
     The author's own build is never used, so the files are built from the
     code that was reviewed, and neither the author nor anyone else can
     change them later: new code is only a new version.
   - CI publishes `registry.json` on GitHub Pages: every plugin, its
     versions, the SHA-256 of every file and the contract versions the
     `.wasm` exports.
   - A version can be marked yanked (a bug: OTTY does not install it and
     offers to update) or blocked (harmful: OTTY stops loading it at
     once).
   - Plugins mode shows the registry as a catalog and installs by id.
     Updates are looked up in the registry. A local folder stays for
     plugin authors; there is no install from a link that is not in the
     registry.
   - The hashes in `plugins.json` and the check at every load stay.
   - The registry has no signature of its own: OTTY's own releases come
     from the same GitHub organization unsigned, so a registry key would
     not protect more. If OTTY's releases are signed one day, the registry
     is signed the same way.
   - Changed on 2026-12-01: this point first kept the files in the
     authors' GitHub releases, pinned by tag and SHA-256 in one
     `plugins.toml`, and allowed install from any link with a warning.
     The owner chose the registry's own builds, one file per plugin and
     no install by link (issues 03 and 10).
3. **All plugins run in one plugin process**, the same `otty` binary
   started as `otty --plugin-host`.
   - OTTY talks to it over the child's stdin and stdout, as length-
     prefixed JSON messages: calls of the contract, each with the
     plugin and a request number, answers with the same number, and
     events (log lines, progress). There is no bus and no socket on
     disk.
   - Inside the process every plugin has its own wasmtime `Store`, wasm
     memory cap and call deadline. A plugin's panic or endless loop fails
     only its own call.
   - When the process crashes, hangs past a call's deadline or runs out
     of memory, OTTY restarts it. The plugins load again from the compile
     cache. OTTY knows whose call was running, and after several crashes
     in a row it pauses only that plugin.
   - Host operations stay as fast helpers, with no permission checks:
     files, `read-lines` with zstd, SQLite, HTTP, programs, hidden
     terminals, keyring, env, clock, log and `price-of`.
4. **The contract is OTTY's agent protocol, and it is frozen per
   version.** WIT is its first implementation. An OTTY update never
   changes what a plugin built for a contract version may do or gets.
   - **Names.** A contract version is named like a Kubernetes API
     version: `v1`, `v2`, and `v1alpha1`, `v1beta1` for an alpha and a
     beta. Its WIT id is `@<major>.0.0`, with `-alpha.N` or `-beta.N`:
     `v1` is `otty:agents-provider@1.0.0`, `v1beta2` is
     `@1.0.0-beta.2`. Its WIT files are in `wit/<package>/v1/` of the SDK,
     and the host's bindings in a module `v1`. Code and docs say `v1` and
     `v2`, never "old" or "new".
   - **A compatible change stays in the same version,** with the same WIT
     id, only when the component model, as wasmtime checks it when a
     plugin is linked, takes a plugin built before the change and one
     built after it alike. Wasmtime matches an import or an export by its
     exact name first, then by its semver track: `@1.x.y` answers for any
     `@1.*` (for `0.x`, only the same minor; an alpha, a beta and `0.0.x`
     match only themselves). After the name, the types must fit: OTTY may
     give a plugin more host functions than it imports, and a plugin may
     export more functions than OTTY calls, but a record, a variant, an
     enum or a function signature must be the same on both sides. So a
     new host function a plugin may import is a compatible change; a new
     function a plugin must export, a new field, a new case or a changed
     signature is not.
   - **An incompatible change makes a new major version,** such as `v2`.
     OTTY keeps the earlier major working for as long as it decides then.
   - **No backward compatibility before the first announced release.**
     Until then a contract may move to a new version with nothing kept
     for plugins built for the one before: OTTY supports exactly one
     version of each contract, and refuses any other with a reason that
     names the one it supports. The first contracts were `0.1.0`; on
     2026-12-08 every contract moved to `v1`, with the provider's usage
     naming the parts it could not read (spec 2026-11-16-agents-mode,
     Decision 19), and the `0.1.0` plugins stopped loading until they are
     built again.
   - **Older OTTY builds lose the catalog.** A build from before this
     move reads the contract versions of `registry.json` as `0.1`, so it
     can not read a catalog that lists `v1` contracts: it loses the whole
     catalog, not just the new versions. This is accepted, since no OTTY
     is released to users yet (the owner's decision: no backward
     compatibility before the first announced release). From this move
     on, OTTY keeps a contract version it can not read as written and
     leaves out only that version of the plugin.
   - Changed on 2026-12-08: this point first said that anything new comes
     in a new version and old plugins keep working, with versions
     `0.1`, `0.2`. The owner chose Kubernetes-style names and no
     compatibility before the first announced release, since no user has
     a plugin yet.

   Before the first release the calls are renamed:
   - `numbers` becomes `read-usage`, with the answer `account-usage`
     (limit windows, balances, credits);
   - `read-answers` becomes `read-spend` (tokens and cost of the model's
     answers);
   - `read-sessions`, `read-bill` and the rest keep their names.
5. **Every agent plugin has wasm.** Every agent has sessions, and OTTY
   sees them only through code that reads the agent's own files. OTTY
   walks the files, keeps what each gave, joins the sessions and
   continues them; the plugin says where the sessions are, what one file
   tells, and the command that continues one. What breaks when the agent
   updates stays in the plugin. Shared parts of that work go into the SDK
   as library code, such as reading spend from JSONL, a usage request
   with an OAuth token, key files and pricing with `price-of`.
   - Changed on 2026-11-28: this point first allowed an agent that is a
     manifest alone, with no wasm (issue 05). The owner dropped it: such
     an agent could only start the program, which Quick Launch already
     does, and its sessions would still need code. Describing session
     files in the manifest instead would need a small language that does
     not fit even the three agents OTTY has.
6. **OTTY's own robustness stays.** These are not limits on plugins:
   - OTTY opens only `http` and `https` pages (issue 06);
   - removing a plugin forgets its accounts, the keys given to them and
     its keyring consent (issue 07);
   - the keyring consent stays, because a keyring read may make the
     system ask to unlock it;
   - commands start directly with the login shell's environment
     (issue 05);
   - FIFOs are not opened;
   - update downloads are bounded and redirects go to `https` only;
   - the cache uses unique temp names, and a given key file has a size
     limit.

## Consequences

- **Undone:** the permission model of issues 01, 02, 04, 09 and 10.
  - Removed: the manifest's permission section, the host checks, key
    handles, `plugins.json` grants, the permission diff, the permission
    dialogs and their texts, and the mirror of the checks in the SDK test
    host.
  - The four plugins drop their permissions and read keys directly.
  - Issue 16 mostly falls away. Issue 08 shrinks to the robustness list
    in point 6, because the plugin process replaces its limits.
- **Updates:** an update can do anything, and OTTY can not show what
  changed. The registry review is what checks an update now.
- **Plugin authors:**
  - every version of a plugin goes into the registry as a pull request
    with its commit; the registry builds it;
  - an agent needs wasm, and the SDK keeps the code agents share;
  - a plugin built for a contract version keeps working.
- **One crash restarts all plugins.** A plugin that crashes the process
  again and again also restarts the others, until it is paused.
- **Not decided here:** OTTY's own state (`agents.json`, `plugins.json`,
  caches) moving into one SQLite database. Settings the user edits stay
  a file. That is a separate issue.
- **Later ideas, not part of this decision:**
  - OTel for live spend of agents OTTY starts;
  - an `otty agents usage` command over a local socket;
  - describing fields in the manifest instead of wasm;
  - proposing accounts and limits to ACP.
