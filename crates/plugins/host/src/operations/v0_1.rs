//! The bindings of `otty:host@0.1.0`, from the WIT files of
//! `otty-plugin-sdk`.
//!
//! The values a call of a contract takes and gives cross from OTTY to the
//! plugin process as JSON, so they are `serde` types. Three interfaces
//! are bound on their own for that: `types` and `files`, whose records
//! have no key handle, with `serde`, and the rest of the world without
//! it, since a key handle is a resource of one store and never crosses.
//! The `otty::host::types` and `otty::host::files` modules of the world
//! name the same types, so the paths stay the same.

/// `otty:host/types`: the errors and needs every contract shares.
pub mod values {
    wasmtime::component::bindgen!({
        path: "../sdk/wit/host/0.1.0",
        interfaces: "import otty:host/types@0.1.0;",
        additional_derives: [PartialEq, serde::Serialize, serde::Deserialize],
    });
}

/// `otty:host/files`: the files a part lists and reads.
pub mod files {
    wasmtime::component::bindgen!({
        path: "../sdk/wit/host/0.1.0",
        interfaces: "import otty:host/files@0.1.0;",
        additional_derives: [PartialEq, serde::Serialize, serde::Deserialize],
        with: {
            "otty:host/types@0.1.0": crate::operations::v0_1::values::otty::host::types,
            "otty:host/keys@0.1.0": crate::operations::v0_1::otty::host::keys,
        },
    });
}

wasmtime::component::bindgen!({
    path: "../sdk/wit/host/0.1.0",
    world: "otty:host/operations@0.1.0",
    with: {
        "otty:host/types@0.1.0": crate::operations::v0_1::values::otty::host::types,
        "otty:host/files@0.1.0": crate::operations::v0_1::files::otty::host::files,
        "otty:host/keys.key": crate::keys::KeyHandle,
        "otty:host/programs.talk": crate::call_programs::TalkHandle,
        "otty:host/terminal.hidden-terminal": crate::call_terminals::TerminalHandle,
    },
});
