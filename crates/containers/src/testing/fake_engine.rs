//! A fake engine in memory. bollard builds its requests and reads the
//! answers as always, but each request goes over an in-memory pipe to a small
//! HTTP server instead of a socket.

use std::cell::Cell;
use std::convert::Infallible;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bollard::errors::Error as BollardError;
use bollard::models::SystemVersion;
use bollard::{BollardRequest, Docker};
use futures_util::stream::{Stream, StreamExt};
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::header::{CONTENT_TYPE, HOST, HeaderValue};
use hyper::service::service_fn;
use hyper::{Response, Uri, client, server};
use hyper_util::rt::TokioIo;
use tokio::io::DuplexStream;
use tokio::task::JoinSet;

use crate::address::EngineAddress;
use crate::connection::{Engine, REQUEST_TIMEOUT_SECS, request_api_version};
use crate::engine::EngineInfo;

/// How much of an answer waits in memory until the test reads it.
const PIPE_BYTES: usize = 8 * 1024;

type HttpAnswer = Response<UnsyncBoxBody<Bytes, Infallible>>;

/// One request the fake engine got: its request line, for example
/// `POST /containers/abc/stop HTTP/1.1`, and its body.
#[derive(Debug, Clone)]
pub(crate) struct Request {
    pub(crate) line: String,
    pub(crate) body: String,
}

/// What the fake engine does with one request.
pub(crate) enum Answer {
    /// Send this answer.
    Http(HttpAnswer),
    /// Refuse the connection, as when no engine listens any more.
    Refused,
}

impl Answer {
    /// An answer with a whole `body`. `status` is an HTTP status such as
    /// `204 No Content`.
    pub(crate) fn whole(
        status: &str,
        content_type: &'static str,
        body: impl Into<Bytes>,
    ) -> Self {
        let code = status.split(' ').next().unwrap_or_default();
        let body = Full::new(body.into()).boxed_unsync();

        Self::http(code, content_type, body)
    }

    /// A `200 OK` answer that sends each item of `chunks` when it comes and
    /// ends with them. Add `stream::pending()` to keep it open.
    pub(crate) fn stream(
        content_type: &'static str,
        chunks: impl Stream<Item = Bytes> + Send + 'static,
    ) -> Self {
        let frames = chunks.map(|chunk| Ok(Frame::data(chunk)));
        let body = StreamBody::new(frames).boxed_unsync();

        Self::http("200", content_type, body)
    }

    fn http(
        code: &str,
        content_type: &'static str,
        body: UnsyncBoxBody<Bytes, Infallible>,
    ) -> Self {
        let answer = Response::builder()
            .status(code)
            .header(CONTENT_TYPE, content_type)
            .body(body)
            .expect("a valid answer");

        Self::Http(answer)
    }
}

/// A JSON answer: an HTTP status such as `204 No Content` and a body.
impl From<(&'static str, String)> for Answer {
    fn from((status, body): (&'static str, String)) -> Self {
        Self::whole(status, "application/json", body)
    }
}

/// One answer a fake engine has, and the part of a request path it is for
/// when the engine answers by path.
struct PlannedAnswer {
    path: Option<&'static str>,
    answer: Answer,
}

/// A fake engine in memory. It answers each request with the next of its
/// answers, in order, or by path for requests sent at once, and records what
/// it got. A request without an answer left fails the test at once.
pub(crate) struct FakeEngine {
    /// The answers not asked for yet, in order.
    answers: Arc<Mutex<Vec<PlannedAnswer>>>,
    requests: Arc<Mutex<Vec<Request>>>,
    /// Both ends of each connection. They stop when this engine and every
    /// `Engine` made from it are dropped; a stream alone does not keep them.
    connections: Arc<Mutex<JoinSet<()>>>,
}

impl FakeEngine {
    /// The requests so far, in order. Fails when an answer was not asked for.
    pub(crate) fn requests(&self) -> Vec<Request> {
        let unused = self.answers.lock().expect("answers").len();
        let requests = self.requests.lock().expect("requests").clone();

        assert!(
            unused == 0,
            "{unused} answers nobody asked for; got {requests:?}"
        );
        requests
    }

    /// Start a fake engine that sends `answers`, one per request, in order.
    pub(crate) fn start<A: Into<Answer>>(answers: Vec<A>) -> Self {
        let answers = answers
            .into_iter()
            .map(|answer| PlannedAnswer {
                path: None,
                answer: answer.into(),
            })
            .collect();

        Self::with_answers(answers)
    }

    /// Start a fake engine that gives each request the first answer left
    /// whose path part, such as `/images/json`, is in the request path. For
    /// requests sent at once, whose order is not known.
    pub(crate) fn by_path<A: Into<Answer>>(
        answers: Vec<(&'static str, A)>,
    ) -> Self {
        let answers = answers
            .into_iter()
            .map(|(path, answer)| PlannedAnswer {
                path: Some(path),
                answer: answer.into(),
            })
            .collect();

        Self::with_answers(answers)
    }

    fn with_answers(answers: Vec<PlannedAnswer>) -> Self {
        Self {
            answers: Arc::new(Mutex::new(answers)),
            requests: Arc::default(),
            connections: Arc::default(),
        }
    }

    /// A connection to this engine as a Docker with API 1.44.
    pub(crate) fn engine(&self) -> Engine {
        self.engine_with_version(r#"{"Version":"1.0","ApiVersion":"1.44"}"#)
    }

    /// A connection to this engine, which said `version` (the JSON of a
    /// `/version` answer) when it was found.
    pub(crate) fn engine_with_version(&self, version: &str) -> Engine {
        let version: SystemVersion =
            serde_json::from_str(version).expect("version answer");
        let address = EngineAddress::Unix(PathBuf::from("in memory"));
        let info = EngineInfo::from_version(&version, address);

        let answers = Arc::clone(&self.answers);
        let requests = Arc::clone(&self.requests);
        let connections = Arc::clone(&self.connections);
        let transport = move |request: BollardRequest| {
            let answer = take_answer(&answers, request.uri().path());
            let Some(answer) = answer else {
                let (method, uri) = (request.method(), request.uri());
                panic!("the fake engine has no answer for {method} {uri}");
            };

            send(
                request,
                answer,
                Arc::clone(&requests),
                Arc::clone(&connections),
            )
        };
        let client = Docker::connect_with_custom_transport(
            transport,
            Some("http://fake-engine"),
            REQUEST_TIMEOUT_SECS,
            &request_api_version(info.api_version()),
        )
        .expect("a client without a connection");

        Engine::with_client(&info, client)
    }
}

/// Take the answer for a request to `path`: the first one left that is for
/// any path or for a part of this one.
fn take_answer(
    answers: &Mutex<Vec<PlannedAnswer>>,
    path: &str,
) -> Option<Answer> {
    let mut answers = answers.lock().expect("answers");
    let index = answers.iter().position(|planned| {
        planned.path.is_none_or(|part| path.contains(part))
    })?;

    Some(answers.remove(index).answer)
}

/// Send `request` over a new connection to a server that gives `answer`.
async fn send(
    mut request: BollardRequest,
    answer: Answer,
    requests: Arc<Mutex<Vec<Request>>>,
    connections: Arc<Mutex<JoinSet<()>>>,
) -> Result<Response<Incoming>, BollardError> {
    let Answer::Http(answer) = answer else {
        return Err(io::Error::from(io::ErrorKind::ConnectionRefused).into());
    };

    // A real client sends only the path, and the host in its header.
    let path = request.uri().path_and_query().expect("a path").clone();
    *request.uri_mut() = Uri::from(path);
    let host = HeaderValue::from_static("fake-engine");
    request.headers_mut().insert(HOST, host);

    let (client_end, server_end) = tokio::io::duplex(PIPE_BYTES);
    let (mut sender, connection) =
        client::conn::http1::handshake(TokioIo::new(client_end)).await?;
    {
        let mut connections = connections.lock().expect("connections");
        connections.spawn(serve(server_end, answer, requests));
        connections.spawn(async move {
            // Its errors reach the test through the answer.
            let _ = connection.await;
        });
    }

    Ok(sender.send_request(request).await?)
}

/// Record the one request that comes over `stream`, then send `answer`.
async fn serve(
    stream: DuplexStream,
    answer: HttpAnswer,
    requests: Arc<Mutex<Vec<Request>>>,
) {
    let answer = Cell::new(Some(answer));
    let service = service_fn(move |request: hyper::Request<Incoming>| {
        let answer = answer.take().expect("one request per connection");
        let requests = Arc::clone(&requests);

        async move {
            let (method, uri) = (request.method(), request.uri());
            let line = format!("{method} {uri} {:?}", request.version());
            let body = request.into_body().collect().await?.to_bytes();
            let body = String::from_utf8_lossy(&body).into_owned();
            requests
                .lock()
                .expect("requests")
                .push(Request { line, body });

            Ok::<_, hyper::Error>(answer)
        }
    });

    // Fails when the test drops a stream before its end, which is fine.
    let _ = server::conn::http1::Builder::new()
        .serve_connection(TokioIo::new(stream), service)
        .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::DOCKER_CONTAINERS;

    const NO_CONTENT: &str = "204 No Content";

    fn pong() -> Answer {
        Answer::whole("200 OK", "text/plain", "OK")
    }

    #[tokio::test]
    #[should_panic(expected = "no answer for POST")]
    async fn a_request_without_an_answer_fails_at_once() {
        let fake = FakeEngine::start(Vec::<Answer>::new());

        let _ = fake.engine().start_container("abc").await;
    }

    #[tokio::test]
    async fn answers_by_path_go_to_their_requests_in_any_order() {
        let fake = FakeEngine::by_path(vec![
            (
                "/containers/json",
                Answer::from(("200 OK", String::from(DOCKER_CONTAINERS))),
            ),
            ("/_ping", pong()),
        ]);
        let engine = fake.engine();

        let pong = engine.client().ping().await.expect("pong");
        let containers = engine.containers().await.expect("containers");

        assert_eq!(pong, "OK");
        assert_eq!(containers.len(), 6);
        assert_eq!(fake.requests().len(), 2);
    }

    #[tokio::test]
    #[should_panic(expected = "no answer for GET http://fake-engine/_ping")]
    async fn a_request_with_an_unknown_path_fails_at_once() {
        let fake = FakeEngine::by_path(vec![(
            "/containers/json",
            ("200 OK", String::from(DOCKER_CONTAINERS)),
        )]);

        let _ = fake.engine().client().ping().await;
    }

    #[tokio::test]
    #[should_panic(expected = "answers nobody asked for")]
    async fn an_answer_nobody_asked_for_fails_at_once() {
        let fake = FakeEngine::start(vec![(NO_CONTENT, String::new())]);

        fake.requests();
    }
}
