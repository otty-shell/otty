//! The bindings `wit-bindgen` makes from `wit/`: the host operations once,
//! and one binding per trait a plugin exports. A plugin that exports
//! several traits uses several bindings; `wit-component` joins their
//! worlds when the component is made, so a set of them needs no binding
//! of its own.

/// The host operations of `otty:host@1.0.0` and the values the contracts
/// of every domain share.
pub mod host {
    wit_bindgen::generate!({
        path: "wit/host/v1",
        world: "otty:host/operations@1.0.0",
        // The contracts use values of `types` no operation uses.
        generate_unused_types: true,
        // Plugin tests compare values.
        additional_derives: [PartialEq],
    });
}

/// The agent contract of the `agents` domain, `otty:agents-agent@1.0.0`,
/// with the domain's shared values, `otty:agents-agent/types`.
pub mod agents_agent {
    wit_bindgen::generate!({
        path: ["wit/host/v1", "wit/agents-agent/v1"],
        world: "otty:agents-agent/agent-part@1.0.0",
        // The provider contract uses values of `types` no agent function
        // uses.
        generate_unused_types: true,
        with: {
            "otty:host/types@1.0.0": crate::bindings::host::otty::host::types,
            "otty:host/files@1.0.0": crate::bindings::host::otty::host::files,
            "otty:host/sqlite@1.0.0": crate::bindings::host::otty::host::sqlite,
            "otty:host/http@1.0.0": crate::bindings::host::otty::host::http,
            "otty:host/programs@1.0.0": crate::bindings::host::otty::host::programs,
            "otty:host/terminal@1.0.0": crate::bindings::host::otty::host::terminal,
            "otty:host/keyring@1.0.0": crate::bindings::host::otty::host::keyring,
            "otty:host/env@1.0.0": crate::bindings::host::otty::host::env,
            "otty:host/clock@1.0.0": crate::bindings::host::otty::host::clock,
            "otty:host/log@1.0.0": crate::bindings::host::otty::host::log,
        },
        additional_derives: [PartialEq],
        pub_export_macro: true,
        export_macro_name: "export_agent",
        default_bindings_module: "otty_plugin_sdk::bindings::agents_agent",
    });
}

/// The provider contract of the `agents` domain,
/// `otty:agents-provider@1.0.0`, v1 of the provider contract.
pub mod agents_provider {
    wit_bindgen::generate!({
        path: ["wit/host/v1", "wit/agents-agent/v1", "wit/agents-provider/v1"],
        world: "otty:agents-provider/provider-part@1.0.0",
        with: {
            "otty:host/types@1.0.0": crate::bindings::host::otty::host::types,
            "otty:host/files@1.0.0": crate::bindings::host::otty::host::files,
            "otty:host/http@1.0.0": crate::bindings::host::otty::host::http,
            "otty:host/programs@1.0.0": crate::bindings::host::otty::host::programs,
            "otty:host/terminal@1.0.0": crate::bindings::host::otty::host::terminal,
            "otty:host/env@1.0.0": crate::bindings::host::otty::host::env,
            "otty:host/clock@1.0.0": crate::bindings::host::otty::host::clock,
            "otty:host/log@1.0.0": crate::bindings::host::otty::host::log,
            "otty:agents-agent/types@1.0.0": crate::bindings::agents_agent::otty::agents_agent::types,
            "otty:agents-agent/prices@1.0.0": crate::bindings::agents_agent::otty::agents_agent::prices,
        },
        additional_derives: [PartialEq],
        pub_export_macro: true,
        export_macro_name: "export_provider",
        default_bindings_module: "otty_plugin_sdk::bindings::agents_provider",
    });
}

/// The language receiver `otty:language@1.0.0`, which imports nothing
/// and belongs to no domain.
pub mod language {
    wit_bindgen::generate!({
        path: "wit/language/v1",
        world: "otty:language/language-receiver@1.0.0",
        pub_export_macro: true,
        export_macro_name: "export_language",
        default_bindings_module: "otty_plugin_sdk::bindings::language",
    });
}
