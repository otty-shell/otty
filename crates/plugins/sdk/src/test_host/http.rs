//! Canned HTTP answers, and the requests the plugin sent.

use crate::HostError;
use crate::http::{Request, Response};
use crate::test_host::{HostState, SentRequest};

/// Sends `request` to its canned answer; only an `https` address is
/// sent, as in OTTY.
pub(super) fn send(
    state: &mut HostState,
    request: &Request,
) -> Result<Response, HostError> {
    let url = request.url();
    if !is_https(url) {
        return Err(HostError::NotAllowed(format!("not HTTPS: {url}")));
    }

    let headers = request
        .headers()
        .iter()
        .map(|header| (header.name().to_string(), header.value().to_string()))
        .collect();
    state.requests.push(SentRequest {
        method: request.method().to_string(),
        url: url.to_string(),
        headers,
        body: request.body().map(<[u8]>::to_vec),
    });

    let answer = state
        .answers
        .iter()
        .find(|answer| answer.method == request.method() && answer.url == url)
        .ok_or_else(|| {
            HostError::Failed(format!(
                "no canned answer for {} {url}",
                request.method()
            ))
        })?;

    Ok(Response {
        status: answer.status,
        headers: Vec::new(),
        body: answer.body.clone(),
    })
}

/// Whether `url` is an `https://` address with a host and no user.
fn is_https(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];

    !authority.is_empty() && !authority.contains('@')
}
