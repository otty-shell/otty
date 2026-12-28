//! A connection to one reached engine and the list calls on it.

use std::path::PathBuf;

use bollard::query_parameters::{
    ListContainersOptions, ListImagesOptions, ListVolumesOptions,
};
use bollard::{API_DEFAULT_VERSION, ClientVersion, Docker};
use futures_util::future::try_join4;

mod container_actions;
mod container_run;
mod image_pull;
mod resource_actions;

use crate::address::EngineAddress;
use crate::container::Container;
use crate::engine::EngineInfo;
use crate::image::Image;
use crate::network::Network;
use crate::resources::Resources;
use crate::volume::Volume;

/// An API version every engine OTTY supports accepts: 1.40 (Docker 19.03)
/// is inside the range of every Docker from 19.03 to 29, and Podman accepts
/// any version. Used to ask `/version`, and for an engine that did not say
/// which version it speaks.
pub(crate) const BASELINE_API_VERSION: ClientVersion = ClientVersion {
    major_version: 1,
    minor_version: 40,
};
/// bollard's limit for one request, in seconds.
pub(crate) const REQUEST_TIMEOUT_SECS: u64 = 30;

/// Why talking to an engine failed.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// bollard takes socket paths as text.
    #[error("socket path is not valid UTF-8: {0:?}")]
    PathNotUtf8(PathBuf),
    /// This system has no unix sockets for bollard to connect through.
    #[cfg(not(unix))]
    #[error("unix sockets are not supported on this system: {0:?}")]
    UnixSocketUnsupported(PathBuf),
    /// This system has no Windows named pipes for bollard to connect through.
    #[cfg(not(windows))]
    #[error("named pipes are not supported on this system: {0}")]
    NamedPipeUnsupported(String),
    /// The engine could not be reached, answered with an error, or sent
    /// something OTTY cannot read; the text says which.
    #[error(transparent)]
    Request(#[from] bollard::errors::Error),
}

impl EngineError {
    /// The text to show the user: the engine's own words when it refused a
    /// request (for example "cannot remove container: it is running"),
    /// otherwise the whole error text.
    pub fn message(&self) -> String {
        match self {
            Self::Request(
                bollard::errors::Error::DockerResponseServerError {
                    message,
                    ..
                },
            ) => message.clone(),
            Self::Request(bollard::errors::Error::DockerStreamError {
                error,
            }) => error.clone(),
            _ => self.to_string(),
        }
    }
}

/// A connection to one engine found by [`crate::discover`].
///
/// The client is set to the engine's own API version, capped at the newest
/// one bollard knows (1.53). Docker refuses a URL version outside its range,
/// and 1.53 is newer than every Docker before 29. bollard 0.21.1 in fact
/// sends no version in the URL (the engine then answers at its newest
/// version); the cap keeps old Docker working if a later bollard sends it.
///
/// Making it does not talk to the engine; each call does, once, with no
/// retries. Cloning is cheap and shares the connection pool. Calls need a
/// tokio runtime.
///
/// ```no_run
/// # async fn run() -> Result<(), otty_containers::EngineError> {
/// use otty_containers::{Diagnosis, Engine, discover};
///
/// let discovery = discover().await;
/// if let Diagnosis::Engines(engines) = discovery.diagnosis() {
///     for info in engines {
///         let engine = Engine::connect(info)?;
///         let resources = engine.resources().await?;
///         println!("{} containers", resources.containers().len());
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct Engine {
    info: EngineInfo,
    client: Docker,
}

impl Engine {
    /// The engine this connection talks to.
    pub fn info(&self) -> &EngineInfo {
        &self.info
    }

    /// The bollard client, for the calls kept in their own files
    /// (the `inspect` and `logs` modules).
    pub(crate) fn client(&self) -> &Docker {
        &self.client
    }

    /// Prepare a connection to a reached engine.
    pub fn connect(info: &EngineInfo) -> Result<Self, EngineError> {
        let version = request_api_version(info.api_version());

        let client =
            open_client(info.address(), REQUEST_TIMEOUT_SECS, &version)?;

        Ok(Self::with_client(info, client))
    }

    /// A connection that sends its requests through `client`.
    pub(crate) fn with_client(info: &EngineInfo, client: Docker) -> Self {
        Self {
            info: info.clone(),
            client,
        }
    }

    /// Load all four lists at once (entering Containers mode, Refresh). The four
    /// requests run at the same time; "used by" comes from the container
    /// list of the same load.
    pub async fn resources(&self) -> Result<Resources, EngineError> {
        let (container_list, image_list, volume_list, network_list) =
            try_join4(
                self.client.list_containers(Some(all_containers())),
                self.client.list_images(None::<ListImagesOptions>),
                self.client.list_volumes(None::<ListVolumesOptions>),
                self.client.list_networks(None),
            )
            .await?;

        Ok(Resources::from_answers(
            &container_list,
            &image_list,
            volume_list.volumes.as_deref().unwrap_or_default(),
            &network_list,
        ))
    }

    /// Every container, running or not.
    pub async fn containers(&self) -> Result<Vec<Container>, EngineError> {
        let list = self.client.list_containers(Some(all_containers())).await?;

        Ok(list.iter().map(Container::from_summary).collect())
    }

    /// Every top-level image, one row per `repository:tag`. "Used by" counts
    /// come from `containers`, the container list the caller already has.
    pub async fn images(
        &self,
        containers: &[Container],
    ) -> Result<Vec<Image>, EngineError> {
        let list = self.client.list_images(None::<ListImagesOptions>).await?;

        Ok(list
            .iter()
            .flat_map(|image| Image::rows_from_summary(image, containers))
            .collect())
    }

    /// Every volume. Who uses each comes from `containers`.
    pub async fn volumes(
        &self,
        containers: &[Container],
    ) -> Result<Vec<Volume>, EngineError> {
        let answer =
            self.client.list_volumes(None::<ListVolumesOptions>).await?;

        Ok(answer
            .volumes
            .iter()
            .flatten()
            .map(|volume| Volume::from_volume(volume, containers))
            .collect())
    }

    /// Every network. Who is attached comes from `containers`.
    pub async fn networks(
        &self,
        containers: &[Container],
    ) -> Result<Vec<Network>, EngineError> {
        let list = self.client.list_networks(None).await?;

        Ok(list
            .iter()
            .map(|network| Network::from_network(network, containers))
            .collect())
    }
}

/// Make a bollard client for an address. bollard does not connect yet.
pub(crate) fn open_client(
    address: &EngineAddress,
    timeout_secs: u64,
    version: &ClientVersion,
) -> Result<Docker, EngineError> {
    let client = match address {
        #[cfg(unix)]
        EngineAddress::Unix(path) => {
            let text = path
                .to_str()
                .ok_or_else(|| EngineError::PathNotUtf8(path.clone()))?;
            Docker::connect_with_unix(text, timeout_secs, version)?
        },
        #[cfg(not(unix))]
        EngineAddress::Unix(path) => {
            return Err(EngineError::UnixSocketUnsupported(path.clone()));
        },
        #[cfg(windows)]
        EngineAddress::NamedPipe(pipe) => {
            Docker::connect_with_named_pipe(pipe, timeout_secs, version)?
        },
        #[cfg(not(windows))]
        EngineAddress::NamedPipe(pipe) => {
            return Err(EngineError::NamedPipeUnsupported(pipe.clone()));
        },
        EngineAddress::Tcp(host) => {
            Docker::connect_with_http(host, timeout_secs, version)?
        },
    };

    Ok(client)
}

/// The API version for the client: what the engine reported, at most
/// bollard's default; the baseline when the engine said nothing readable.
pub(crate) fn request_api_version(reported: Option<&str>) -> ClientVersion {
    let Some(reported) = reported.and_then(parse_api_version) else {
        return BASELINE_API_VERSION;
    };

    if reported < *API_DEFAULT_VERSION {
        reported
    } else {
        *API_DEFAULT_VERSION
    }
}

/// Read `major.minor`, for example `1.44`.
fn parse_api_version(text: &str) -> Option<ClientVersion> {
    let (major, minor) = text.trim().split_once('.')?;

    Some(ClientVersion {
        major_version: major.parse().ok()?,
        minor_version: minor.parse().ok()?,
    })
}

/// Ask for stopped containers too.
fn all_containers() -> ListContainersOptions {
    ListContainersOptions {
        all: true,
        ..ListContainersOptions::default()
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::ffi::OsStr;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use bollard::models::SystemVersion;

    use super::*;
    use crate::testing::{DOCKER_CONTAINERS, FakeEngine, PODMAN_CONTAINERS};

    const DOCKER_IMAGES: &str =
        include_str!("../../tests/fixtures/docker-images.json");
    const DOCKER_VOLUMES: &str =
        include_str!("../../tests/fixtures/docker-volumes.json");
    const DOCKER_NETWORKS: &str =
        include_str!("../../tests/fixtures/docker-networks.json");
    const PODMAN_IMAGES: &str =
        include_str!("../../tests/fixtures/podman-images.json");
    const PODMAN_VOLUMES: &str =
        include_str!("../../tests/fixtures/podman-volumes.json");
    const PODMAN_NETWORKS: &str =
        include_str!("../../tests/fixtures/podman-networks.json");

    /// The four list answers of one fake engine.
    struct Answers {
        containers: &'static str,
        images: &'static str,
        volumes: &'static str,
        networks: &'static str,
    }

    const DOCKER: Answers = Answers {
        containers: DOCKER_CONTAINERS,
        images: DOCKER_IMAGES,
        volumes: DOCKER_VOLUMES,
        networks: DOCKER_NETWORKS,
    };
    const PODMAN: Answers = Answers {
        containers: PODMAN_CONTAINERS,
        images: PODMAN_IMAGES,
        volumes: PODMAN_VOLUMES,
        networks: PODMAN_NETWORKS,
    };

    fn version(major: usize, minor: usize) -> ClientVersion {
        ClientVersion {
            major_version: major,
            minor_version: minor,
        }
    }

    fn info(path: &Path, api_version: &str) -> EngineInfo {
        let answer: SystemVersion = serde_json::from_str(&format!(
            r#"{{"Version":"1.0","ApiVersion":"{api_version}"}}"#
        ))
        .expect("version answer");

        EngineInfo::from_version(
            &answer,
            EngineAddress::Unix(path.to_path_buf()),
        )
    }

    /// An engine found at a TCP address, which nothing listens on.
    fn tcp_info(api_version: &str) -> EngineInfo {
        let answer: SystemVersion = serde_json::from_str(&format!(
            r#"{{"ApiVersion":"{api_version}"}}"#
        ))
        .expect("version answer");

        EngineInfo::from_version(
            &answer,
            EngineAddress::Tcp(String::from("127.0.0.1:1")),
        )
    }

    /// An engine that gives `answers`, each to the request for its list.
    /// `resources` sends the four requests at once, so their order is not
    /// known.
    fn lists(answers: Answers) -> FakeEngine {
        let paths = [
            ("/containers/json", answers.containers),
            ("/images/json", answers.images),
            ("/volumes", answers.volumes),
            ("/networks", answers.networks),
        ];

        FakeEngine::by_path(
            paths
                .map(|(path, body)| (path, ("200 OK", String::from(body))))
                .into(),
        )
    }

    /// The path of a request line without its query. bollard 0.21.1 sends
    /// no `/v1.xx` prefix (it joins an absolute path onto the versioned
    /// base); if a later bollard sends one, it must be `version`.
    fn plain_path(line: &str, version: &str) -> String {
        let target = line.split(' ').nth(1).unwrap_or_default();
        let path = target.split('?').next().unwrap_or_default();
        let prefix = format!("/v{version}");

        path.strip_prefix(&prefix).unwrap_or(path).to_owned()
    }

    #[test]
    fn newer_engine_gets_bollards_default_version() {
        assert_eq!(request_api_version(Some("1.56")), version(1, 53));
        assert_eq!(request_api_version(Some("2.0")), version(1, 53));
    }

    #[test]
    fn older_engine_gets_its_own_version() {
        assert_eq!(request_api_version(Some("1.44")), version(1, 44));
        assert_eq!(request_api_version(Some("1.53")), version(1, 53));
        assert_eq!(request_api_version(Some(" 1.41 ")), version(1, 41));
    }

    #[test]
    fn unknown_version_gets_the_baseline() {
        assert_eq!(request_api_version(None), version(1, 40));
        assert_eq!(request_api_version(Some("")), version(1, 40));
        assert_eq!(request_api_version(Some("1.44.1")), version(1, 40));
        assert_eq!(request_api_version(Some("one.two")), version(1, 40));
    }

    #[cfg(unix)]
    #[test]
    fn socket_path_that_is_not_utf8_is_an_error() {
        let path = Path::new(OsStr::from_bytes(b"/tmp/\xff.sock"));

        let result = Engine::connect(&info(path, "1.44"));

        assert!(
            matches!(result, Err(EngineError::PathNotUtf8(_))),
            "{result:?}"
        );
    }

    #[cfg(not(unix))]
    #[test]
    fn unix_socket_engine_is_unsupported_outside_unix() {
        let path = Path::new("/var/run/docker.sock");

        let result = Engine::connect(&info(path, "1.44"));

        assert!(
            matches!(result, Err(EngineError::UnixSocketUnsupported(_))),
            "{result:?}"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn named_pipe_engine_is_unsupported_outside_windows() {
        let answer: SystemVersion =
            serde_json::from_str(r#"{"ApiVersion":"1.44"}"#).expect("answer");
        let info = EngineInfo::from_version(
            &answer,
            EngineAddress::NamedPipe(String::from(r"\\.\pipe\docker_engine")),
        );

        let result = Engine::connect(&info);

        assert!(
            matches!(result, Err(EngineError::NamedPipeUnsupported(_))),
            "{result:?}"
        );
    }

    #[test]
    fn an_error_that_is_not_an_engine_answer_keeps_its_whole_text() {
        let error = EngineError::PathNotUtf8(PathBuf::from("/tmp/x.sock"));

        assert_eq!(error.message(), error.to_string());
    }

    #[test]
    fn a_stream_error_is_the_engines_own_message() {
        let error =
            EngineError::Request(bollard::errors::Error::DockerStreamError {
                error: String::from("manifest unknown"),
            });

        assert_eq!(error.message(), "manifest unknown");
    }

    #[test]
    fn tcp_engine_connects_without_talking_to_it() {
        let info = tcp_info("1.44");

        let engine = Engine::connect(&info).expect("tcp client");

        assert_eq!(engine.info(), &info);
    }

    #[test]
    fn connect_asks_at_the_version_the_engine_supports() {
        let newer = Engine::connect(&tcp_info("1.56")).expect("tcp client");
        let older = Engine::connect(&tcp_info("1.44")).expect("tcp client");

        assert_eq!(newer.client.client_version(), version(1, 53));
        assert_eq!(older.client.client_version(), version(1, 44));
    }

    #[tokio::test]
    async fn docker_resources_are_loaded_at_its_capped_version() {
        let fake = lists(DOCKER);
        let engine = fake.engine_with_version(r#"{"ApiVersion":"1.56"}"#);

        let resources = engine.resources().await.expect("resources");

        assert_eq!(resources.containers().len(), 6);
        assert_eq!(resources.images().len(), 3);
        assert_eq!(resources.volumes().len(), 2);
        assert_eq!(resources.networks().len(), 4);
        let busybox = resources
            .images()
            .iter()
            .find(|image| image.reference() == Some("busybox:1.37"))
            .expect("busybox");
        assert_eq!(busybox.containers(), 6);
        assert_eq!(engine.client.client_version(), version(1, 53));
        let mut paths: Vec<String> = fake
            .requests()
            .iter()
            .map(|request| plain_path(&request.line, "1.53"))
            .collect();
        paths.sort();
        assert_eq!(
            paths,
            ["/containers/json", "/images/json", "/networks", "/volumes"]
        );
    }

    #[tokio::test]
    async fn container_list_asks_for_stopped_containers_too() {
        let fake = FakeEngine::start(vec![(
            "200 OK",
            String::from(DOCKER_CONTAINERS),
        )]);

        fake.engine().containers().await.expect("containers");

        let requests = fake.requests();
        assert_eq!(requests.len(), 1);
        let line = &requests[0].line;
        assert!(line.contains("all=true"), "{line}");
    }

    #[tokio::test]
    async fn podman_lists_are_loaded_one_by_one_at_its_version() {
        let fake = lists(PODMAN);
        let engine = fake.engine_with_version(r#"{"ApiVersion":"1.44"}"#);

        let containers = engine.containers().await.expect("containers");
        let images = engine.images(&containers).await.expect("images");
        let volumes = engine.volumes(&containers).await.expect("volumes");
        let networks = engine.networks(&containers).await.expect("networks");

        assert_eq!(containers.len(), 6);
        assert_eq!(
            images.iter().filter(|image| image.is_dangling()).count(),
            1
        );
        assert_eq!(
            volumes
                .iter()
                .filter(|volume| volume.is_anonymous())
                .count(),
            1
        );
        assert_eq!(networks.len(), 2);
        assert_eq!(engine.client.client_version(), version(1, 44));
        let paths: Vec<String> = fake
            .requests()
            .iter()
            .map(|request| plain_path(&request.line, "1.44"))
            .collect();
        assert_eq!(
            paths,
            ["/containers/json", "/images/json", "/volumes", "/networks"]
        );
    }

    #[tokio::test]
    async fn engine_error_answer_is_a_request_error_with_its_message() {
        let fake = FakeEngine::start(vec![(
            "500 Internal Server Error",
            String::from(r#"{"message":"storage is broken"}"#),
        )]);

        let result = fake.engine().containers().await;

        let Err(error @ EngineError::Request(_)) = result else {
            panic!("expected a request error, got {result:?}");
        };
        assert!(error.to_string().contains("storage is broken"), "{error}");
    }
}
