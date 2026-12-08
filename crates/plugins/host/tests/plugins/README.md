# otty-test-plugins

Small WebAssembly components for the tests of `otty-plugin-host`, built
with `otty-plugin-sdk`: a valid plugin, one whose calls never return or
grab memory, one that imports `wasi:filesystem`, and one that runs
programs and hidden terminals. They let the tests check the engine's
limits and the host operations on real components.

The built copies are kept in `../fixtures/`, so `cargo test` needs no
`wasm32-wasip2` target. After changing a source here, or the WIT files of
`otty-plugin-sdk`, run `scripts/build-test-plugins.sh` from the repository
root (it needs `rustup target add wasm32-wasip2`) and commit the new
`.wasm` files. This crate is its own cargo workspace and is never built by
the OTTY workspace.

`../fixtures/example-provider-0.1.wasm` is the example plugin as it was
built for the provider contract 0.1, before 0.2 added the usage parts a
part could not read. It stands for a plugin released for 0.1, so the
script never builds it again.
