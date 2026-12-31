//! The Servarr client: one service's versioned API, asked with the key lemonfiber wrote
//! for the adapter in front of it.

use std::sync::Arc;

use lemonfiber_adapter_kit::credential::Holding;
use lemonfiber_adapter_kit::endpoint::Endpoint;
use lemonfiber_ports::http::{Http, Method, Request, Response, JSON};
use lemonfiber_ports::service::{Failure, Identity};
use serde::Deserialize;

/// The header a Servarr service reads its API key from.
pub const API_KEY_HEADER: &str = "X-Api-Key";

const CONTENT_TYPE: &str = "Content-Type";

const NOT_SERVED: u16 = 404;

const SAID_PER_FAILURE: &str = "errorMessage";

const SAID_BETWEEN: &str = "; ";

const PING: &str = "/ping";

const STATUS: &str = "/system/status";

const NO_KEY: &str = "this adapter could not read its key for the service in upstream.json";

const NOT_SPOKEN: &str =
    "it does not serve what was asked of it; it may be a release this adapter does not speak";

/// A client for one Servarr service, presenting the key `held` supplies on every call.
pub struct Servarr {
    endpoint: Endpoint,
    service: String,
    held: Arc<dyn Holding>,
    version: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    #[serde(default)]
    instance_name: String,
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    version: String,
}

impl Servarr {
    /// The service named `service`, reached at `base` over `http`, speaking its API
    /// `version` with the key `held` supplies.
    pub fn new(
        http: Arc<dyn Http>,
        base: impl Into<String>,
        held: Arc<dyn Holding>,
        service: impl Into<String>,
        version: u32,
    ) -> Self {
        let service = service.into();
        Self {
            endpoint: Endpoint::new(http, base, service.clone()),
            service,
            held,
            version,
        }
    }

    /// The endpoint every call is sent through.
    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// The service every failure is blamed on.
    #[must_use]
    pub fn service(&self) -> &str {
        &self.service
    }

    /// Something the service does not do, for `detail`.
    #[must_use]
    pub fn unsupported(&self, detail: &'static str) -> Failure {
        self.unsupported_in_parts(&[detail])
    }

    /// Something the service does not do, for the sentence `parts` make together.
    #[must_use]
    pub fn unsupported_in_parts(&self, parts: &[&'static str]) -> Failure {
        match self.endpoint.refused_in_parts(parts) {
            Failure::Refused { service, detail } => Failure::Unsupported {
                service,
                detail,
                behind: None,
            },
            other => other,
        }
    }

    /// Whether the service answers what it answers without a key.
    pub async fn answers(&self) -> bool {
        let ping = Request {
            method: Method::Get,
            url: self.endpoint.url(PING),
            headers: Vec::new(),
            body: None,
            pinned: None,
            deadline: None,
        };
        self.endpoint
            .send(&ping)
            .await
            .is_ok_and(|response| response.is_success())
    }

    /// The key presented on every call, for an answer that hands it on.
    ///
    /// # Errors
    ///
    /// No key held, in words that name no part of one.
    pub fn key(&self) -> Result<String, Failure> {
        self.held
            .key()
            .map_err(|_| self.endpoint.refused_itself(NO_KEY))
    }

    /// `path` under the versioned API asked with `method` and `body`, a versioned prefix
    /// the service does not serve read as an API version it does not speak.
    ///
    /// # Errors
    ///
    /// No key held, nothing answering, or the versioned prefix not served.
    pub async fn ask(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<Response, Failure> {
        let response = self.sent(method, path, body).await?;
        if response.status == NOT_SERVED {
            return Err(self.unsupported(NOT_SPOKEN));
        }
        Ok(said_as_one(response))
    }

    async fn sent(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<Response, Failure> {
        let key = self.key()?;
        let mut headers = vec![(API_KEY_HEADER.to_owned(), key)];
        if body.is_some() {
            headers.push((CONTENT_TYPE.to_owned(), JSON.to_owned()));
        }
        let request = Request {
            method,
            url: self.endpoint.url(&format!("/api/v{}{path}", self.version)),
            headers,
            body,
            pinned: None,
            deadline: None,
        };
        self.endpoint.send(&request).await
    }

    /// `path` under the versioned API asked with `method` and `body`, and taken.
    ///
    /// # Errors
    ///
    /// What [`Servarr::ask`] refuses, or the refusal a non-success status amounts to.
    pub async fn done(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<(), Failure> {
        let response = self.ask(method, path, body).await?;
        self.endpoint.expect_success(&response)
    }

    /// What `path` under the versioned API holds, read as `T`; `what` names it where it
    /// cannot be read.
    ///
    /// # Errors
    ///
    /// What [`Servarr::ask`] refuses, or an answer not in the shape of `T`.
    pub async fn read<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        what: &str,
    ) -> Result<T, Failure> {
        let response = self.ask(Method::Get, path, None).await?;
        self.endpoint
            .decode(&response, &format!("{what} could not be read"))
    }

    /// What `path` under the versioned API holds, read as `T`, or none where the service
    /// holds nothing there while its versioned prefix is served; `what` names it where it
    /// cannot be read.
    ///
    /// # Errors
    ///
    /// What [`Servarr::ask`] refuses, or an answer not in the shape of `T`.
    pub async fn find<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        what: &str,
    ) -> Result<Option<T>, Failure> {
        let response = self.sent(Method::Get, path, None).await?;
        if response.status == NOT_SERVED {
            return self.holding_nothing().await.map(|()| None);
        }
        self.endpoint
            .decode(&said_as_one(response), &format!("{what} could not be read"))
            .map(Some)
    }

    /// `path` under the versioned API deleted, or found holding nothing there already while
    /// its versioned prefix is served.
    ///
    /// # Errors
    ///
    /// No key held, nothing answering, the versioned prefix not served, or the refusal a
    /// non-success status amounts to.
    pub async fn removed(&self, path: &str) -> Result<(), Failure> {
        let response = self.sent(Method::Delete, path, None).await?;
        if response.status == NOT_SERVED {
            return self.holding_nothing().await;
        }
        self.endpoint.expect_success(&said_as_one(response))
    }

    async fn holding_nothing(&self) -> Result<(), Failure> {
        let status = self.sent(Method::Get, STATUS, None).await?;
        if status.status == NOT_SERVED {
            Err(self.unsupported(NOT_SPOKEN))
        } else {
            Ok(())
        }
    }

    /// Who the service is and which release it runs.
    ///
    /// # Errors
    ///
    /// What [`Servarr::read`] refuses, or a status naming neither the service nor its
    /// release.
    pub async fn identity(&self) -> Result<Identity, Failure> {
        let status: Status = self.read(STATUS, "the status").await?;
        let name = if status.instance_name.is_empty() {
            status.app_name
        } else {
            status.instance_name
        };
        if name.is_empty() || status.version.is_empty() {
            return Err(self
                .endpoint
                .refused_itself("the service named neither itself nor its version"));
        }
        Ok(Identity {
            name,
            version: status.version,
        })
    }
}

/// A refusal whose body lists Servarr's validation failures, read as one message of
/// their words joined, so the refusal carries them and none of the values beside them.
fn said_as_one(mut response: Response) -> Response {
    if response.is_success() {
        return response;
    }
    if let Ok(serde_json::Value::Array(failures)) = serde_json::from_str(&response.body) {
        let said = failures
            .iter()
            .filter_map(|failure| failure.get(SAID_PER_FAILURE)?.as_str())
            .collect::<Vec<_>>()
            .join(SAID_BETWEEN);
        response.body = serde_json::json!({ "message": said }).to_string();
    }
    response
}

#[cfg(test)]
mod tests;
