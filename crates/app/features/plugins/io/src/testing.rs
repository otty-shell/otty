//! Test values of the I/O of Plugins mode: a network that answers nothing,
//! so no test reaches the registry.

use mockall::mock;
use otty_plugin_releases::{HttpBody, HttpClient, HttpError};

mock! {
    /// The requests to the registry.
    pub(crate) Http {}

    impl HttpClient for Http {
        fn get(&self, url: &str) -> Result<HttpBody, HttpError>;
    }
}

/// A client with no network: every request fails.
pub(crate) fn offline() -> Box<dyn HttpClient> {
    let mut http = MockHttp::new();
    http.expect_get()
        .returning(|_| Err(HttpError::Network(String::from("no network"))));

    Box::new(http)
}
