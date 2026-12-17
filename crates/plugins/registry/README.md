# otty-plugin-registry

The tool of the plugin registry, the repository `otty-shell/plugins`
(ADR 0002, point 2). Its workflows install it from the commit OTTY's `main`
branch is at (`cargo install --git https://github.com/otty-shell/otty
--rev <commit of main> otty-plugin-registry`) and call it to check a pull request, to collect the files of a built
version and to build `registry.json`. It lives in OTTY so that OTTY and
the registry follow one rule for the manifest, the contracts a `.wasm`
exports and the format of `registry.json`, which OTTY reads with this
crate's library.

It works on local files only: the workflows do every git, build and
GitHub step. It must not depend on wasmtime, the network or any crate
under `crates/app/`, so it builds quickly.

```text
otty-plugin-registry check-change --id <id> --new <path> [--old <path>]
otty-plugin-registry check-manifest --entry <plugins/id.toml> --version <v> --source <plugin folder>
otty-plugin-registry collect --entry <plugins/id.toml> --version <v> --source <plugin folder> --wasm <built .wasm> --out <folder>
otty-plugin-registry unreleased --plugins <plugins folder> --releases <file of release tags>
otty-plugin-registry index --plugins <plugins folder> --releases <folder of release folders> --download <url> --out <registry.json>
otty-plugin-registry lock-diff --old <Cargo.lock> --new <Cargo.lock>
```

`check-change` prints `<id> <version> <commit> <repository> <previous>`
for each new version that is not blocked, where `<previous>` is the commit
of the newest older version to compare with, or `-` for the first one;
`unreleased` prints `<id> <version> <commit> <repository>` for each version
with no release yet, and `lock-diff` prints Markdown lines for the pull
request comment. `collect` writes the manifest, the `.wasm`, the icons,
`SHA256SUMS` and `CONTRACTS`: one line `<contract> <version>` per
contract the `.wasm` exports, such as `agents.agent v1`. A failure prints
why and exits with 1.

`index` reads three files from each release folder `<id>-v<version>`:
`SHA256SUMS`, `CONTRACTS` and `otty-plugin.toml`, which must be the
manifest `SHA256SUMS` lists; a release folder with no manifest is refused.
A release whose `CONTRACTS` names a version of the old form
`<major>.<minor>`, such as `agents.agent 0.1` of a release made before
v1, is left out of the catalog with a warning, and the rest is built; any
other line `index` does not read refuses the build. OTTY itself keeps a
contract version of another form in `registry.json` as written and
leaves only that version out.
From the manifest each version of `registry.json` gets an optional
`icon`: the file name of the icon of the plugin's first part, agents
first, the rule OTTY shows an installed plugin by
(`Manifest::icon` in `otty-plugin-manifest`). It is written only when the
version lists that file, so OTTY can download it from the release before
an install and check it against its SHA-256. A catalog with no `icon`
still reads.
