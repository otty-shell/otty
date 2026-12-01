//! The bindings of `otty:host@0.1.0`, from the WIT files of
//! `otty-plugin-sdk`.
//!
//! The values a call of a contract takes and gives cross from OTTY to the
//! plugin process as JSON, so they are `serde` types. Two interfaces
//! are bound on their own for that, `types` and `files`, with `serde`,
//! and the rest of the world without it, since a talk or a hidden
//! terminal is a resource of one store and never crosses.
//! The `otty::host::types` and `otty::host::files` modules of the world
//! name the same types, so the paths stay the same.
//!
//! The operations that may fail return the host's own
//! [`OperationError`]; the bindings turn it into the WIT `host-error` the
//! part gets, through `types::Host::convert_host_error`.
//!
//! [`OperationError`]: crate::operations::OperationError

/// `otty:host/types`: the errors and needs every contract shares.
pub mod values {
    wasmtime::component::bindgen!({
        path: "../sdk/wit/host/0.1.0",
        interfaces: "import otty:host/types@0.1.0;",
        additional_derives: [PartialEq, serde::Serialize, serde::Deserialize],
        trappable_error_type: {
            "otty:host/types.host-error" => crate::operations::OperationError,
        },
    });
}

/// `otty:host/files`: the files a part lists and reads.
pub mod files {
    wasmtime::component::bindgen!({
        path: "../sdk/wit/host/0.1.0",
        interfaces: "import otty:host/files@0.1.0;",
        additional_derives: [PartialEq, serde::Serialize, serde::Deserialize],
        imports: { "otty:host/files": trappable },
        trappable_error_type: {
            "otty:host/types.host-error" => crate::operations::OperationError,
        },
        with: {
            "otty:host/types@0.1.0": crate::operations::v0_1::values::otty::host::types,
        },
    });
}

wasmtime::component::bindgen!({
    path: "../sdk/wit/host/0.1.0",
    world: "otty:host/operations@0.1.0",
    imports: {
        "otty:host/sqlite": trappable,
        "otty:host/http": trappable,
        "otty:host/programs": trappable,
        "otty:host/terminal": trappable,
        "otty:host/keyring": trappable,
    },
    trappable_error_type: {
        "otty:host/types.host-error" => crate::operations::OperationError,
    },
    with: {
        "otty:host/types@0.1.0": crate::operations::v0_1::values::otty::host::types,
        "otty:host/files@0.1.0": crate::operations::v0_1::files::otty::host::files,
        "otty:host/programs.talk": crate::call_programs::TalkHandle,
        "otty:host/terminal.hidden-terminal": crate::call_terminals::TerminalHandle,
    },
});
