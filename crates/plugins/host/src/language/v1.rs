//! The bindings of the language receiver `otty:language@1.0.0`, from the
//! WIT files of `otty-plugin-sdk`.

wasmtime::component::bindgen!({
    path: "../sdk/wit/language/v1",
    world: "otty:language/language-receiver@1.0.0",
});
