# 03 A registry decides what can be installed

Status: needs-triage

## Why

ADR 0002, point 2. With full access, what protects the user is a
reviewed list of what can be installed, as Zed has with
`zed-industries/extensions`.

## The registry repository

- **The repo.** `otty-shell/plugins` holds one file, `plugins.toml`:

  ```toml
  [anthropic]
  repository = "https://github.com/otty-shell/otty-plugin-anthropic"
  official = true

  [[anthropic.versions]]
  tag = "v0.1.0"
  manifest_sha256 = "…"
  wasm_sha256 = "…"          # absent for a manifest-only plugin

  [[anthropic.versions]]
  tag = "v0.1.1"
  manifest_sha256 = "…"
  wasm_sha256 = "…"
  yanked = "why, shown to the user"
  ```

- **CI on every pull request.**
  - For each new or changed version, check that the repository has a
    release with that tag.
  - Check that the hashes of its `otty-plugin.toml` and of the wasm the
    manifest names match.
  - Check that the manifest parses and that its id and version match the
    entry.
- **Review.** A person reviews the code between the tags and merges.

## OTTY

- **Catalog.**
  - Plugins mode reads `plugins.toml` from the registry, through the raw
    file URL or the GitHub API, and shows it as a catalog.
  - Install by id.
  - An official plugin is marked.
- **Install.** Download the release files and refuse them unless their
  hashes match the registry's. `plugins.json` keeps the hashes; the check
  at every load stays.
- **Updates.**
  - Look up the newest version in the registry that this OTTY can run.
    Its manifest is downloaded to check the contract version; the wasm
    only of the version picked.
  - This replaces listing 100 GitHub releases (`releases/src/github.rs`,
    `choose.rs`).
- **Yanked versions.** Never installed. An installed yanked version
  shows the reason, and OTTY offers to update or remove it.
- **A link that is not in the registry** installs after the warning "This
  plugin is not in the registry; nobody reviewed it." A local folder stays
  for plugin authors, as now.
- **Tests.** Parsing the registry; hash match and mismatch; yanked; the
  newest runnable version; the warning for an unknown link.

## Open questions (owner)

1. **Repository and Actions.** The owner created
   https://github.com/otty-shell/plugins on 2026-11-27, empty. Still open:
   who adds `plugins.toml` and the GitHub Actions check. Pushing there is
   an outward-facing step, so the coordinator does it only with the
   owner's go-ahead.
2. **Where OTTY reads the file:** the raw URL of the default branch, or a
   tagged copy?
3. **How often OTTY refreshes the catalog:** once a day with the update
   check, and on opening Plugins mode?

## Comments
