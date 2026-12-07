use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ureq::config::Config;
use ureq::tls::{RootCerts, TlsConfig};

use crate::ReviewError;

pub struct Client {
    endpoint: String,
    token: String,
    agent: ureq::Agent,
    cancelled: Option<Arc<AtomicBool>>,
}

const CANCEL_POLL: Duration = Duration::from_millis(25);

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize)]
struct Request<'a> {
    query: &'a str,
    variables: Value,
}

#[derive(Deserialize)]
struct Envelope {
    data: Option<Value>,
    errors: Option<Vec<GraphqlError>>,
}

#[derive(Deserialize)]
struct GraphqlError {
    message: String,
}

impl Client {
    pub fn new(host: &str, token: String) -> Self {
        let endpoint = if host == "github.com" {
            "https://api.github.com/graphql".to_string()
        } else {
            format!("https://{host}/api/graphql")
        };
        Self::with_endpoint(endpoint, token)
    }

    pub fn with_endpoint(endpoint: String, token: String) -> Self {
        let config = Config::builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .tls_config(
                TlsConfig::builder()
                    .root_certs(RootCerts::PlatformVerifier)
                    .unversioned_rustls_crypto_provider(Arc::new(
                        rustls::crypto::ring::default_provider(),
                    ))
                    .build(),
            )
            .build();
        Self {
            endpoint,
            token,
            agent: config.into(),
            cancelled: None,
        }
    }

    /// A client whose requests return [`ReviewError::Cancelled`] soon after `cancelled` is
    /// raised. The request itself is not taken back, so use it for reads only: a write
    /// stopped this way may still have happened.
    #[must_use]
    pub fn stopped_by(&self, cancelled: Arc<AtomicBool>) -> Self {
        Self {
            endpoint: self.endpoint.clone(),
            token: self.token.clone(),
            agent: self.agent.clone(),
            cancelled: Some(cancelled),
        }
    }

    fn send(&self, body: String) -> Result<(u16, String), ReviewError> {
        let request = self
            .agent
            .post(&self.endpoint)
            .header("Authorization", format!("bearer {}", self.token))
            .header("User-Agent", "dumbj")
            .header("Content-Type", "application/json");
        let exchange = move || {
            let mut response = request
                .send(body)
                .map_err(|e| ReviewError::Http(e.to_string()))?;
            let text = response
                .body_mut()
                .read_to_string()
                .map_err(|e| ReviewError::Http(e.to_string()))?;
            Ok((response.status().as_u16(), text))
        };
        let Some(cancelled) = &self.cancelled else {
            return exchange();
        };
        let (sender, receiver) = mpsc::channel();
        // The thread outlives a stopped request, for at most the request timeout.
        std::thread::Builder::new()
            .name("github-request".to_owned())
            .spawn(move || {
                let _ = sender.send(exchange());
            })?;
        loop {
            if cancelled.load(Ordering::Relaxed) {
                return Err(ReviewError::Cancelled);
            }
            match receiver.recv_timeout(CANCEL_POLL) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(ReviewError::Http("the request thread stopped".to_owned()));
                }
            }
        }
    }

    pub fn mutate(&self, query: &str, variables: Value) -> Result<(), ReviewError> {
        self.graphql::<IgnoredAny>(query, variables).map(drop)
    }

    /// Returns the `data` member as `T`; a non-empty `errors` array is an error even with data.
    pub fn graphql<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: Value,
    ) -> Result<T, ReviewError> {
        let body = serde_json::to_string(&Request { query, variables })?;
        let (status, text) = self.send(body)?;
        match status {
            200..=299 => {}
            401 => return Err(ReviewError::Unauthorized),
            _ => {
                return Err(ReviewError::Http(format!(
                    "HTTP {status}: {}",
                    text.chars().take(200).collect::<String>()
                )));
            }
        }
        let envelope: Envelope = serde_json::from_str(&text)?;
        if let Some(errors) = envelope.errors.filter(|e| !e.is_empty()) {
            let messages: Vec<_> = errors.into_iter().map(|e| e.message).collect();
            return Err(ReviewError::Api(messages.join("; ")));
        }
        let data = envelope
            .data
            .ok_or_else(|| ReviewError::Decode("response has no data".to_string()))?;
        Ok(serde_json::from_value(data)?)
    }
}
