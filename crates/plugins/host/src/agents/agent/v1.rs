//! The bindings of the agent contract `otty:agents-agent@1.0.0` and the
//! domain's shared values `otty:agents-agent/types`, from the WIT files of
//! `otty-plugin-sdk`.

wasmtime::component::bindgen!({
    path: ["../sdk/wit/host/v1", "../sdk/wit/agents-agent/v1"],
    world: "otty:agents-agent/agent-part@1.0.0",
    with: {
        "otty:host@1.0.0": crate::operations::v1::otty::host,
    },
    additional_derives: [PartialEq, serde::Serialize, serde::Deserialize],
});
