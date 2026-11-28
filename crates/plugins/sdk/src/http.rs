//! HTTPS requests.

use crate::HostError;
/// The answer to a request.
pub use crate::bindings::host::otty::host::http::Response;

/// One request, built with [`Request::get`] or [`Request::post`] and its
/// headers.
///
/// ```no_run
/// use otty_plugin_sdk::http::{self, Request};
///
/// fn balance(token: &str) -> Option<Vec<u8>> {
///     let request = Request::get("https://api.example.com/v1/balance")
///         .header("authorization", &format!("Bearer {token}"));
///
///     http::request(&request).ok().map(|response| response.body)
/// }
/// ```
#[derive(Debug)]
pub struct Request {
    method: String,
    url: String,
    headers: Vec<Header>,
    body: Option<Vec<u8>>,
}

impl Request {
    /// The method, such as `GET`.
    pub fn method(&self) -> &str {
        &self.method
    }

    /// The URL.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The headers in the order they were added.
    pub fn headers(&self) -> &[Header] {
        &self.headers
    }

    /// The body, if any.
    pub fn body(&self) -> Option<&[u8]> {
        self.body.as_deref()
    }

    /// A `GET` of `url`.
    pub fn get(url: &str) -> Self {
        Self {
            method: "GET".to_string(),
            url: url.to_string(),
            headers: Vec::new(),
            body: None,
        }
    }

    /// A `POST` of `body` to `url`.
    pub fn post(url: &str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            method: "POST".to_string(),
            url: url.to_string(),
            headers: Vec::new(),
            body: Some(body.into()),
        }
    }

    /// The same request with the header `name: value`, such as
    /// `authorization: Bearer <token>`.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push(Header {
            name: name.to_string(),
            value: value.to_string(),
        });

        self
    }
}

/// One header of a [`Request`].
#[derive(Debug)]
pub struct Header {
    name: String,
    value: String,
}

impl Header {
    /// The header's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The header's value.
    pub fn value(&self) -> &str {
        &self.value
    }
}

/// Sends `request`: HTTPS only, with no redirects, within 30 s, at most 8
/// MiB of answer.
pub fn request(request: &Request) -> Result<Response, HostError> {
    #[cfg(target_arch = "wasm32")]
    {
        use crate::bindings::host::otty::host::http as wit;

        let headers = request
            .headers
            .iter()
            .map(|header| wit::Header {
                name: header.name.clone(),
                value: header.value.clone(),
            })
            .collect();
        let request = wit::Request {
            method: request.method.clone(),
            url: request.url.clone(),
            headers,
            body: request.body.clone(),
        };

        wit::send(&request)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::test_host::send(request)
    }
}
