//! Lets the tests' fake engine connect an [`Engine`] through an in-memory
//! transport instead of a real address.

use bollard::errors::Error as BollardError;
use bollard::{BollardRequest, Docker};
use hyper::Response;
use hyper::body::Incoming;

use super::{Engine, REQUEST_TIMEOUT_SECS, request_api_version};
use crate::engine::EngineInfo;

impl Engine {
    /// Like [`Self::connect`], but every request goes through `transport`
    /// instead of the address in `info`.
    pub(crate) fn connect_through<T, R>(info: &EngineInfo, transport: T) -> Self
    where
        T: Fn(BollardRequest) -> R + Send + Sync + 'static,
        R: Future<Output = Result<Response<Incoming>, BollardError>>
            + Send
            + 'static,
    {
        let client = Docker::connect_with_custom_transport(
            transport,
            Some("http://fake-engine"),
            REQUEST_TIMEOUT_SECS,
            &request_api_version(info.api_version()),
        )
        .expect("a client without a connection");

        Self {
            info: info.clone(),
            client,
        }
    }
}
