//! The inspect calls: everything the engine knows about one container,
//! image, volume or network, as pretty-printed JSON for the inspector's
//! Inspect tab (spec Decision 12).
//!
//! The answer is read into bollard's model and written out again, so fields
//! bollard does not know are left out. Each call makes one request.

use bollard::query_parameters::{
    InspectContainerOptions, InspectNetworkOptions,
};

use crate::connection::{Engine, EngineError};

impl Engine {
    /// `docker container inspect` of the container with `id`, pretty
    /// printed.
    pub async fn inspect_container(
        &self,
        id: &str,
    ) -> Result<String, EngineError> {
        let answer = self
            .client()
            .inspect_container(id, None::<InspectContainerOptions>)
            .await?;

        pretty(serde_json::to_string_pretty(&answer))
    }

    /// `docker image inspect` of the image with `id`, pretty printed.
    pub async fn inspect_image(&self, id: &str) -> Result<String, EngineError> {
        let answer = self.client().inspect_image(id).await?;

        pretty(serde_json::to_string_pretty(&answer))
    }

    /// `docker volume inspect` of the volume called `name`, pretty printed.
    pub async fn inspect_volume(
        &self,
        name: &str,
    ) -> Result<String, EngineError> {
        let answer = self.client().inspect_volume(name).await?;

        pretty(serde_json::to_string_pretty(&answer))
    }

    /// `docker network inspect` of the network with `id`, pretty printed.
    pub async fn inspect_network(
        &self,
        id: &str,
    ) -> Result<String, EngineError> {
        let answer = self
            .client()
            .inspect_network(id, None::<InspectNetworkOptions>)
            .await?;

        pretty(serde_json::to_string_pretty(&answer))
    }
}

/// Writing a model bollard just read cannot really fail; if it does, it is
/// reported like an answer OTTY cannot read.
fn pretty(
    written: Result<String, serde_json::Error>,
) -> Result<String, EngineError> {
    written.map_err(|err| EngineError::Request(err.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeEngine;

    /// The path of a request line, without its query.
    fn path_of(line: &str) -> &str {
        let target = line.split(' ').nth(1).unwrap_or_default();

        target.split('?').next().unwrap_or_default()
    }

    #[tokio::test]
    async fn a_container_is_inspected_as_pretty_json() {
        let fake = FakeEngine::start(vec![(
            "200 OK",
            String::from(
                r#"{"Id":"1f3a9c2e","Name":"/web","State":{"Status":"running"}}"#,
            ),
        )]);

        let json = fake
            .engine()
            .inspect_container("1f3a9c2e")
            .await
            .expect("inspect");

        let line = &fake.requests()[0].line;
        assert!(line.starts_with("GET "), "{line}");
        assert_eq!(path_of(line), "/containers/1f3a9c2e/json");
        assert!(json.contains("\n  \"Id\": \"1f3a9c2e\""), "{json}");
        assert!(json.contains("\n    \"Status\": \"running\""), "{json}");
    }

    #[tokio::test]
    async fn an_image_is_inspected_as_pretty_json() {
        let fake = FakeEngine::start(vec![(
            "200 OK",
            String::from(r#"{"Id":"sha256:3b25","RepoTags":["busybox:1.37"]}"#),
        )]);

        let json = fake
            .engine()
            .inspect_image("sha256:3b25")
            .await
            .expect("inspect");

        let line = &fake.requests()[0].line;
        assert_eq!(path_of(line), "/images/sha256:3b25/json");
        assert!(
            json.contains("\n  \"RepoTags\": [\n    \"busybox:1.37\"\n  ]")
        );
    }

    #[tokio::test]
    async fn a_volume_is_inspected_as_pretty_json() {
        let fake = FakeEngine::start(vec![(
            "200 OK",
            String::from(
                r#"{"Name":"otty-fx-data","Driver":"local","Mountpoint":"/var/lib/docker/volumes/otty-fx-data/_data","Labels":{},"Scope":"local","Options":{}}"#,
            ),
        )]);

        let json = fake
            .engine()
            .inspect_volume("otty-fx-data")
            .await
            .expect("inspect");

        let line = &fake.requests()[0].line;
        assert_eq!(path_of(line), "/volumes/otty-fx-data");
        assert!(json.contains("\n  \"Driver\": \"local\""), "{json}");
    }

    #[tokio::test]
    async fn a_network_is_inspected_as_pretty_json() {
        let fake = FakeEngine::start(vec![(
            "200 OK",
            String::from(
                r#"{"Name":"otty-fx-net","Id":"9c1e","Driver":"bridge","Scope":"local"}"#,
            ),
        )]);

        let json = fake
            .engine()
            .inspect_network("9c1e")
            .await
            .expect("inspect");

        let line = &fake.requests()[0].line;
        assert_eq!(path_of(line), "/networks/9c1e");
        assert!(json.contains("\n  \"Name\": \"otty-fx-net\""), "{json}");
    }

    #[tokio::test]
    async fn a_missing_item_is_a_request_error_with_the_engine_message() {
        let fake = FakeEngine::start(vec![(
            "404 Not Found",
            String::from(r#"{"message":"No such container: gone"}"#),
        )]);

        let result = fake.engine().inspect_container("gone").await;

        fake.requests();
        let Err(error @ EngineError::Request(_)) = result else {
            panic!("expected a request error, got {result:?}");
        };
        assert!(error.to_string().contains("No such container"), "{error}");
    }
}
