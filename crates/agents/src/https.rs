//! The HTTPS request of the LiteLLM price table, and how its answer is
//! read.
//!
//! The request is behind [`HttpsGet`], so the sources are tested with a
//! mocked request and never reach the network. [`UreqClient`] makes the
//! real one.

use std::time::Duration;

use crate::error::{SourceError, Unexpected};

/// The `User-Agent` of every request: OTTY and its version, nothing about
/// the user.
const USER_AGENT: &str = concat!("otty/", env!("CARGO_PKG_VERSION"));
/// How long one request may take, from the connection to the last byte.
const TIMEOUT: Duration = Duration::from_secs(30);
/// The largest body read, in place of ureq's own 10 MB limit: the only
/// request is the LiteLLM price table, about 5 MB in November 2026, so
/// this leaves it room to grow.
const MAX_BODY_BYTES: u64 = 32 * 1024 * 1024;

/// One `GET` request: the address and the headers.
///
/// A plain parameter bag. The headers may hold a login token: the request
/// is dropped as soon as it was sent, and it is never logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HttpsRequest {
    pub(crate) url: String,
    pub(crate) headers: Vec<(&'static str, String)>,
}

/// What the server answered: the status code and the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HttpsAnswer {
    pub(crate) status: u16,
    pub(crate) body: Vec<u8>,
}

/// Sends one `GET` request.
///
/// It is a trait because it crosses into the network: the sources are
/// tested with a mock and no connection.
#[cfg_attr(test, mockall::automock)]
pub(crate) trait HttpsGet: Send {
    /// The answer of the server, whatever its status. No answer at all,
    /// such as no connection, is a [`SourceError::Network`] that says why.
    fn get(&self, request: &HttpsRequest) -> Result<HttpsAnswer, SourceError>;
}

/// The real request, made with `ureq` over TLS from `rustls`.
///
/// It follows no redirect, so the login token goes only to the address
/// asked for, and it sends no header but the ones of the request, the
/// `User-Agent` and what HTTP itself needs.
pub(crate) struct UreqClient {
    agent: ureq::Agent,
}

impl UreqClient {
    /// A client for the requests of one read.
    pub(crate) fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .max_redirects(0)
            .user_agent(USER_AGENT)
            .build();

        Self {
            agent: config.into(),
        }
    }
}

impl HttpsGet for UreqClient {
    fn get(&self, request: &HttpsRequest) -> Result<HttpsAnswer, SourceError> {
        let mut call = self.agent.get(&request.url);
        for (name, value) in &request.headers {
            call = call.header(*name, value);
        }

        let mut response = call
            .call()
            .map_err(|error| SourceError::Network(error.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()
            .map_err(body_error)?;

        Ok(HttpsAnswer { status, body })
    }
}

/// The body of the answer to a request that needs no login, such as the
/// LiteLLM price table.
///
/// No answer at all is a network failure. Any status but 200 is an
/// unexpected answer.
pub(crate) fn ok_body(
    answer: Result<HttpsAnswer, SourceError>,
) -> Result<Vec<u8>, SourceError> {
    let answer = answer?;

    match answer.status {
        200 => Ok(answer.body),
        status => Err(SourceError::UnexpectedAnswer(Unexpected::ServerStatus(
            status,
        ))),
    }
}

/// Why the body of an answer could not be read: past [`MAX_BODY_BYTES`]
/// it is a price table that is too large, else the network library's own
/// reason.
fn body_error(error: ureq::Error) -> SourceError {
    match error {
        ureq::Error::BodyExceedsLimit(_) => {
            SourceError::UnexpectedAnswer(Unexpected::PriceTableTooLarge)
        },
        _ => SourceError::Network(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, body: &str) -> Result<HttpsAnswer, SourceError> {
        Ok(HttpsAnswer {
            status,
            body: body.as_bytes().to_vec(),
        })
    }

    #[test]
    fn a_body_is_given_only_with_status_200() {
        assert_eq!(ok_body(answer(200, "{")), Ok(b"{".to_vec()));
        assert_eq!(
            ok_body(answer(403, "")),
            Err(SourceError::UnexpectedAnswer(Unexpected::ServerStatus(403)))
        );
    }

    /// Issue 07 of spec 2026-11-27-plugins-on-trust: a body past OTTY's
    /// own limit is a price table that is too large, not a network error.
    #[test]
    fn a_body_past_the_limit_is_a_price_table_too_large() {
        let too_large =
            body_error(ureq::Error::BodyExceedsLimit(MAX_BODY_BYTES));
        let no_connection = body_error(ureq::Error::ConnectionFailed);

        assert_eq!(
            too_large,
            SourceError::UnexpectedAnswer(Unexpected::PriceTableTooLarge)
        );
        assert!(
            matches!(no_connection, SourceError::Network(_)),
            "{no_connection:?}"
        );
    }

    #[test]
    fn the_user_agent_names_only_otty_and_its_version() {
        assert_eq!(USER_AGENT, format!("otty/{}", env!("CARGO_PKG_VERSION")));
    }
}
