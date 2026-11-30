//! HTTPS requests.

use std::fmt;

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
///
/// Printed for a log, it shows the body only as its length and the
/// headers without their values: either can carry a key.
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

impl fmt::Debug for Request {
    /// The body as its length only: a body is never shown.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let body = self
            .body
            .as_ref()
            .map(|body| format!("{} bytes", body.len()));

        formatter
            .debug_struct("Request")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &self.headers)
            .field("body", &body)
            .finish()
    }
}

/// One header of a [`Request`]. Printed for a log, it shows its name
/// only: a value such as `Bearer <token>` is a key.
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

impl fmt::Debug for Header {
    /// The name only: a value is never shown.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Header")
            .field("name", &self.name)
            .field("value", &"hidden")
            .finish()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A request printed for a log shows the name of each header but
    /// never its value, which can be a key.
    #[test]
    fn a_request_printed_for_a_log_hides_its_header_values() {
        let request = Request::get("https://api.example.com/v1/balance")
            .header("authorization", "Bearer ex-made-up-key");

        let printed = format!("{request:?}");

        assert!(printed.contains("authorization"), "{printed}");
        assert!(printed.contains("https://api.example.com"), "{printed}");
        assert!(!printed.contains("ex-made-up-key"), "{printed}");
    }

    /// A request printed for a log shows only how long its body is: a
    /// body, such as that of a token refresh, can carry a key.
    #[test]
    fn a_request_printed_for_a_log_shows_only_the_length_of_its_body() {
        let request = Request::post(
            "https://auth.example.com/token",
            "refresh_token=ex-made-up-token",
        );

        let printed = format!("{request:?}");

        assert!(printed.contains("30 bytes"), "{printed}");
        assert!(!printed.contains("ex-made-up-token"), "{printed}");
        assert!(!printed.contains("114"), "{printed}");
    }
}
