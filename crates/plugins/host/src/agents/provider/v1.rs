//! The bindings of v1 of the provider contract,
//! `otty:agents-provider@1.0.0`, from the WIT files of `otty-plugin-sdk`.
//! Its usage names the parts a part could not read (spec
//! 2026-11-16-agents-mode, Decision 19). The domain's shared values and
//! OTTY's price list are those of the agent contract's bindings.

wasmtime::component::bindgen!({
    path: [
        "../sdk/wit/host/v1",
        "../sdk/wit/agents-agent/v1",
        "../sdk/wit/agents-provider/v1",
    ],
    world: "otty:agents-provider/provider-part@1.0.0",
    additional_derives: [PartialEq, serde::Serialize, serde::Deserialize],
    with: {
        "otty:host@1.0.0": crate::operations::v1::otty::host,
        "otty:agents-agent/types@1.0.0": crate::agents::agent::v1::otty::agents_agent::types,
        "otty:agents-agent/prices@1.0.0": crate::agents::agent::v1::otty::agents_agent::prices,
    },
});
