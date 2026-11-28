//! The requests to GitHub: the releases list and the release files, with
//! no login.
//!
//! The request is behind [`HttpClient`], so installs and updates are
//! tested with a mocked GitHub and never reach the network. [`UreqClient`]
//! makes the real one. Its body comes as an [`HttpBody`], read here within
//! a size limit and with how much came so far (issue 27 of spec
//! 2026-11-23-accounts-apart-from-profiles).

use std::io::{ErrorKind, Read};
use std::time::Duration;

/// The `User-Agent` of every request: OTTY and its version, nothing about
/// the user.
pub const USER_AGENT: &str = concat!("OTTY/", env!("CARGO_PKG_VERSION"));
/// How many more bytes of a body come between two reports of how much
/// came, so a large file does not send a report for each read.
pub(crate) const REPORT_EVERY: u64 = 64 * 1024;
/// How long one request may take, from the connection to the last byte.
const TIMEOUT: Duration = Duration::from_secs(60);
/// How many redirects a download follows: GitHub sends release files from
/// another host. No request carries a login, so following them is safe;
/// a redirect to `http` is refused.
const MAX_REDIRECTS: u32 = 5;
/// How many bytes one read of a body takes at most.
const READ_CHUNK: usize = 16 * 1024;

/// Why a request gave no body.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    /// GitHub refuses more requests without a login for now.
    #[error("GitHub refuses more requests from this computer for now")]
    RateLimited,
    /// Nothing at the address: a private or a missing repository or file.
    #[error("nothing is there")]
    NotFound,
    /// The body is longer than the limit of the request.
    #[error("it is larger than {0} bytes")]
    TooLarge(u64),
    /// Another status than 200.
    #[error("the server answered {0}")]
    Status(u16),
    /// No answer at all, such as no connection.
    #[error("no connection: {0}")]
    Network(String),
}

/// The body of an answer as it comes, with its length when the server
/// told it.
pub struct HttpBody {
    length: Option<u64>,
    reader: Box<dyn Read>,
}

impl HttpBody {
    /// The body `reader` gives, of `length` bytes when the server told it
    /// (`Content-Length`).
    ///
    /// # Example
    ///
    /// ```
    /// use std::io::Cursor;
    ///
    /// use otty_plugin_releases::HttpBody;
    ///
    /// let body = HttpBody::new(Some(5), Box::new(Cursor::new(b"hello")));
    /// ```
    pub fn new(length: Option<u64>, reader: Box<dyn Read>) -> Self {
        Self { length, reader }
    }

    /// The whole body, refused when longer than `limit` bytes. While it
    /// comes, `received` hears how many bytes came so far and the length
    /// of the body: each time [`REPORT_EVERY`] more bytes came, and at
    /// its end.
    pub(crate) fn read(
        mut self,
        limit: u64,
        received: &dyn Fn(u64, Option<u64>),
    ) -> Result<Vec<u8>, HttpError> {
        if self.length.is_some_and(|length| length > limit) {
            return Err(HttpError::TooLarge(limit));
        }

        let mut bytes = Vec::new();
        let mut chunk = vec![0; READ_CHUNK];
        let mut reported = 0;
        loop {
            let read = match self.reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Interrupted => {
                    continue;
                },
                Err(error) => {
                    return Err(HttpError::Network(error.to_string()));
                },
            };
            bytes.extend_from_slice(&chunk[..read]);

            let so_far = bytes.len() as u64;
            if so_far > limit {
                return Err(HttpError::TooLarge(limit));
            }
            if so_far - reported >= REPORT_EVERY {
                received(so_far, self.length);
                reported = so_far;
            }
        }

        let so_far = bytes.len() as u64;
        if so_far != reported {
            received(so_far, self.length);
        }
        Ok(bytes)
    }
}

/// Sends one `GET` request with no login.
///
/// It is a trait because it crosses into the network: installs and
/// updates are tested with a mock and no connection.
#[cfg_attr(test, mockall::automock)]
pub trait HttpClient: Send {
    /// The body at `url`, as it comes.
    fn get(&self, url: &str) -> Result<HttpBody, HttpError>;
}

/// The real request, made with `ureq` over TLS from `rustls`.
pub struct UreqClient {
    agent: ureq::Agent,
}

impl UreqClient {
    /// A client for GitHub's API and release files. It sends only `https`
    /// requests and refuses a redirect to `http`.
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .https_only(true)
            .max_redirects(MAX_REDIRECTS)
            .user_agent(USER_AGENT)
            .build();

        Self {
            agent: config.into(),
        }
    }
}

impl Default for UreqClient {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpClient for UreqClient {
    fn get(&self, url: &str) -> Result<HttpBody, HttpError> {
        let response = self
            .agent
            .get(url)
            .header("Accept", "application/vnd.github+json, */*")
            .call()
            .map_err(|error| HttpError::Network(error.to_string()))?;

        let status = response.status().as_u16();
        let rate_limited = response
            .headers()
            .get("x-ratelimit-remaining")
            .is_some_and(|remaining| remaining == "0");
        match status {
            200 => {},
            404 => return Err(HttpError::NotFound),
            429 => return Err(HttpError::RateLimited),
            403 if rate_limited => return Err(HttpError::RateLimited),
            _ => return Err(HttpError::Status(status)),
        }

        let length = response.body().content_length();
        let reader = response.into_body().into_reader();
        Ok(HttpBody::new(length, Box::new(reader)))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::sync::Mutex;

    use super::*;

    /// How much had come and the length, each time `received` heard it.
    type Heard = Vec<(u64, Option<u64>)>;

    /// What `received` heard while `body` was read within `limit`.
    fn read_heard(
        body: HttpBody,
        limit: u64,
    ) -> (Result<Vec<u8>, HttpError>, Heard) {
        let heard = Mutex::new(Vec::new());
        let received = |so_far, length| {
            heard.lock().expect("not poisoned").push((so_far, length));
        };

        let read = body.read(limit, &received);

        (read, heard.into_inner().expect("not poisoned"))
    }

    /// Issue 27 of spec 2026-11-23-accounts-apart-from-profiles: a body is
    /// reported after each 64 KiB that came and at its end, with the length
    /// the server told.
    #[test]
    fn a_body_is_reported_as_it_comes() {
        let bytes = vec![7; 150 * 1024];
        let length = Some(150 * 1024);
        let body = HttpBody::new(length, Box::new(Cursor::new(bytes.clone())));

        let (read, heard) = read_heard(body, 1024 * 1024);

        assert_eq!(read, Ok(bytes));
        assert_eq!(
            heard,
            [
                (64 * 1024, length),
                (128 * 1024, length),
                (150 * 1024, length)
            ]
        );
    }

    /// A body longer than the limit is refused, whether the server told
    /// its length or not.
    #[test]
    fn a_body_over_the_limit_is_refused() {
        let told = HttpBody::new(Some(10), Box::new(Cursor::new(vec![0; 10])));
        let untold = HttpBody::new(None, Box::new(Cursor::new(vec![0; 10])));

        let (told, _) = read_heard(told, 4);
        let (untold, heard) = read_heard(untold, 4);

        assert_eq!(told, Err(HttpError::TooLarge(4)));
        assert_eq!(untold, Err(HttpError::TooLarge(4)));
        assert!(heard.is_empty());
    }
}
