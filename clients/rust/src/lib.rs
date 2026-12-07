//! Client-side SDK for abacus. It evaluates flags and, with a generator key, mints short-lived access keys.
//! It cannot call admin endpoints or mint any other kind of key.
//!
//! [`Client`] is async. With the default `blocking` feature, [`blocking::Client`] offers the same methods without
//! an async runtime.
//!
//! # Logging
//!
//! Events go to the [`tracing`] facade under the target `abacus_flags_client`; install a subscriber to see them.
//! `DEBUG`: every request (method, path, status, milliseconds) and every evaluation (flag, variant, reason,
//! version). `INFO`: a generator key minted an access key. `WARN`: the server could not be reached, answered 5xx,
//! or answered 401 or 403. Errors are returned, not also logged. Keys, access keys and subject ids are never logged.
//!
//! ```no_run
//! # async fn run() -> Result<(), abacus_flags_client::Error> {
//! use abacus_flags_client::{Client, EvaluateOptions};
//! let abacus = Client::builder("https://abacus.example.com", "abc_...").environment("prod").build()?;
//! let options = EvaluateOptions::default().set_subject_id("user-42").set_region("US-CA");
//! let r = abacus.evaluate("new-checkout", &options).await?;
//! if r.value == serde_json::json!(true) { /* ... */ }
//! # Ok(()) }
//! ```
use std::time::{Duration, Instant};

use derive_setters::Setters;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::RwLock;

#[cfg(feature = "blocking")]
pub mod blocking;

/// A minted access key is renewed this long before it expires.
const REFRESH_MARGIN: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The API answered with an error status.
    #[error("abacus {status}: {message}")]
    Api { status: u16, message: String },
    /// The API could not be reached, or its answer could not be read.
    #[error("abacus: {0}")]
    Transport(#[from] reqwest::Error),
    /// The client was built with an empty base URL or key.
    #[error("abacus: {0}")]
    Config(&'static str),
}

/// The kind of flag you expect. A mismatch is a 400.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Boolean,
    Multivariate,
}

/// Optional inputs of `evaluate`. Everything starts as `None` and is set only through the `set_*` methods,
/// which take the plain value:
///
/// ```
/// # use abacus_flags_client::EvaluateOptions;
/// let options = EvaluateOptions::default().set_region("US-CA").set_plan("pro");
/// ```
#[derive(Debug, Default, Clone, Serialize, Setters)]
#[setters(prefix = "set_", strip_option, into)]
pub struct EvaluateOptions {
    /// Hash input for stickiness and rotation. Most strategies need it.
    #[serde(skip_serializing_if = "Option::is_none")]
    subject_id: Option<String>,
    /// 1-based, required by rotation flags.
    #[serde(skip_serializing_if = "Option::is_none")]
    attempt: Option<u32>,
    /// ISO 3166-1 alpha-2, e.g. `US`.
    #[serde(skip_serializing_if = "Option::is_none")]
    country: Option<String>,
    /// e.g. `US-CA`.
    #[serde(skip_serializing_if = "Option::is_none")]
    region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan: Option<String>,
    /// Echoed back and logged by the server.
    #[serde(skip_serializing_if = "Option::is_none")]
    event_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<Kind>,
    /// Overrides the client's namespace for this call.
    #[serde(skip_serializing_if = "Option::is_none")]
    namespace: Option<String>,
    /// Set by the client, never per call.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[setters(skip)]
    environment: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Evaluation {
    pub flag: String,
    pub namespace: String,
    pub environment: String,
    pub variant: String,
    /// The variant's JSON value.
    pub value: Value,
    pub reason: String,
    pub version: i64,
    /// 0-based index of the targeting rule that matched.
    pub rule: Option<u32>,
    pub event_id: Option<String>,
}

/// A short-lived `aba_` key.
#[derive(Debug, Clone, Deserialize)]
pub struct AccessToken {
    pub token: String,
    pub expires_at: String,
    pub expires_in: u64,
}

/// Built by [`Client::builder`]. Finish with [`build`](Self::build) (async) or, with the `blocking` feature,
/// [`build_blocking`](Self::build_blocking).
#[derive(Clone)]
pub struct ClientBuilder {
    base_url: String,
    api_key: String,
    namespace: Option<String>,
    environment: Option<String>,
    client_name: Option<String>,
    defaults: EvaluateOptions,
    timeout: Duration,
}

impl ClientBuilder {
    pub fn namespace(mut self, v: impl Into<String>) -> Self {
        self.namespace = Some(v.into());
        self
    }
    pub fn environment(mut self, v: impl Into<String>) -> Self {
        self.environment = Some(v.into());
        self
    }
    /// Default country for every evaluation; a per-call value wins.
    pub fn country(mut self, v: impl Into<String>) -> Self {
        self.defaults.country = Some(v.into());
        self
    }
    /// Default region for every evaluation; a per-call value wins.
    pub fn region(mut self, v: impl Into<String>) -> Self {
        self.defaults.region = Some(v.into());
        self
    }
    /// Default plan for every evaluation; a per-call value wins.
    pub fn plan(mut self, v: impl Into<String>) -> Self {
        self.defaults.plan = Some(v.into());
        self
    }
    /// Sent as `X-Client-Name`, shown in the access log.
    pub fn client_name(mut self, v: impl Into<String>) -> Self {
        self.client_name = Some(v.into());
        self
    }
    pub fn timeout(mut self, v: Duration) -> Self {
        self.timeout = v;
        self
    }
    pub fn build(self) -> Result<Client, Error> {
        let http = reqwest::Client::builder().timeout(self.timeout).build()?;
        Ok(Client {
            core: self.into_core()?,
            http,
            token: RwLock::new(TokenCache::default()),
        })
    }
    #[cfg(feature = "blocking")]
    pub fn build_blocking(self) -> Result<blocking::Client, Error> {
        blocking::Client::new(self)
    }
    #[cfg(feature = "blocking")]
    pub(crate) fn timeout_value(&self) -> Duration {
        self.timeout
    }
    pub(crate) fn into_core(self) -> Result<Core, Error> {
        if self.base_url.is_empty() || self.api_key.is_empty() {
            return Err(Error::Config("base URL and API key are required"));
        }
        Ok(Core {
            base: self.base_url.trim_end_matches('/').to_string(),
            key: self.api_key,
            namespace: self.namespace,
            environment: self.environment,
            client_name: self.client_name,
            defaults: self.defaults,
        })
    }
}

fn builder(base_url: impl Into<String>, api_key: impl Into<String>) -> ClientBuilder {
    ClientBuilder {
        base_url: base_url.into(),
        api_key: api_key.into(),
        namespace: None,
        environment: None,
        client_name: None,
        defaults: EvaluateOptions::default(),
        timeout: Duration::from_secs(10),
    }
}

/// What the async and blocking clients share.
pub(crate) struct Core {
    base: String,
    key: String,
    namespace: Option<String>,
    environment: Option<String>,
    client_name: Option<String>,
    defaults: EvaluateOptions,
}

impl Core {
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
    pub(crate) fn key(&self) -> &str {
        &self.key
    }
    pub(crate) fn client_name(&self) -> Option<&str> {
        self.client_name.as_deref()
    }
    pub(crate) fn is_generator(&self) -> bool {
        self.key.starts_with("abg_")
    }
    pub(crate) fn eval_body(&self, flag: &str, o: &EvaluateOptions) -> Value {
        let mut o = o.clone();
        o.namespace = o.namespace.or_else(|| self.namespace.clone());
        o.environment = self.environment.clone();
        o.country = o.country.or_else(|| self.defaults.country.clone());
        o.region = o.region.or_else(|| self.defaults.region.clone());
        o.plan = o.plan.or_else(|| self.defaults.plan.clone());
        let mut body = serde_json::to_value(&o).expect("options serialize");
        body.as_object_mut()
            .expect("options are an object")
            .insert("flag".into(), json!(flag));
        body
    }
    pub(crate) fn mint_body(ttl_seconds: u32) -> Value {
        json!({ "ttl_seconds": ttl_seconds })
    }
}

/// Logs one finished request. 401/403 mean the key or its address rule is wrong and 5xx the server is unwell: callers
/// that fall back to a default would otherwise hide it. Other 4xx (unknown flag, bad input) are the caller's to handle.
pub(crate) fn log_request(
    method: &reqwest::Method,
    path: &str,
    started: Instant,
    outcome: &Result<u16, &reqwest::Error>,
) {
    let ms = started.elapsed().as_millis() as u64;
    match outcome {
        Err(e) => tracing::warn!(%method, path, ms, error = %e, "abacus request failed"),
        Ok(s @ (401 | 403 | 500..)) => {
            tracing::warn!(%method, path, status = *s, ms, "abacus request")
        }
        Ok(s) => tracing::debug!(%method, path, status = *s, ms, "abacus request"),
    }
}

pub(crate) fn log_evaluated(e: &Evaluation) {
    tracing::debug!(
        flag = %e.flag, namespace = %e.namespace, environment = %e.environment,
        variant = %e.variant, reason = %e.reason, version = e.version, "abacus evaluated"
    );
}

/// Maps a non-success answer to an [`Error`].
pub(crate) fn api_error(status: u16, text: String) -> Error {
    // framework errors (400/415/422) are plain text
    let message = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| v.get("error")?.as_str().map(String::from))
        .unwrap_or(text);
    Error::Api { status, message }
}

#[derive(Default)]
pub(crate) struct TokenCache(Option<(String, Instant)>);

impl TokenCache {
    pub(crate) fn get(&self) -> Option<String> {
        self.0
            .as_ref()
            .filter(|(_, until)| Instant::now() < *until)
            .map(|(t, _)| t.clone())
    }
    pub(crate) fn set(&mut self, m: AccessToken) -> String {
        let until =
            Instant::now() + Duration::from_secs(m.expires_in).saturating_sub(REFRESH_MARGIN);
        tracing::info!(expires_in = m.expires_in, "abacus minted access key");
        self.0 = Some((m.token.clone(), until));
        m.token
    }
}

/// Async client. Share it between tasks (wrap in `Arc`).
pub struct Client {
    core: Core,
    http: reqwest::Client,
    token: RwLock<TokenCache>,
}

impl Client {
    /// `api_key` is any key that may evaluate (`abk_`, `abc_`, `abu_`, `aba_`). A generator key (`abg_`) makes
    /// the client mint and renew an access key by itself. Namespace and environment are optional: the key's
    /// defaults apply when both are unset.
    pub fn builder(base_url: impl Into<String>, api_key: impl Into<String>) -> ClientBuilder {
        builder(base_url, api_key)
    }

    pub async fn evaluate(
        &self,
        flag: &str,
        options: &EvaluateOptions,
    ) -> Result<Evaluation, Error> {
        let body = self.core.eval_body(flag, options);
        let token = self.bearer().await?;
        let res = self
            .send(
                reqwest::Method::POST,
                "/v1/evaluate",
                Some(&body),
                Some(&token),
            )
            .await?;
        let e: Evaluation = res.json().await?;
        log_evaluated(&e);
        Ok(e)
    }

    /// Checks that the server is reachable and healthy (`GET /healthz`). No key is sent.
    pub async fn ping(&self) -> Result<(), Error> {
        self.send(reqwest::Method::GET, "/healthz", None, None)
            .await
            .map(drop)
    }

    /// Checks that the configured key is valid (`GET /v1/ping`).
    ///
    /// A key that cannot be used (unknown, revoked, expired, deleted, or not allowed from this address) always gives
    /// `Error::Api { status: 401, message: "key does not exist" }`; the server gives no more detail. `Error::Transport`
    /// means the server could not be reached. For a generator key this tests the generator itself.
    pub async fn authenticated_ping(&self) -> Result<(), Error> {
        self.send(
            reqwest::Method::GET,
            "/v1/ping",
            None,
            Some(self.core.key()),
        )
        .await
        .map(drop)
    }

    /// Exchanges a generator key (`abg_`) for a short-lived access key. `ttl_seconds` is 60 to 3600.
    pub async fn mint_access_token(&self, ttl_seconds: u32) -> Result<AccessToken, Error> {
        let body = Core::mint_body(ttl_seconds);
        Ok(self
            .send(
                reqwest::Method::POST,
                "/v1/access-tokens",
                Some(&body),
                Some(self.core.key()),
            )
            .await?
            .json()
            .await?)
    }

    async fn bearer(&self) -> Result<String, Error> {
        if !self.core.is_generator() {
            return Ok(self.core.key().to_string());
        }
        // Fast path: many readers can check the cache at once.
        let cached = self.token.read().await.get();
        if let Some(t) = cached {
            return Ok(t);
        }
        let mut cache = self.token.write().await;
        // Another task may have minted while this one waited for the write lock.
        if let Some(t) = cache.get() {
            return Ok(t);
        }
        Ok(cache.set(self.mint_access_token(3600).await?))
    }

    /// Returns the response if the status is a success.
    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
        token: Option<&str>,
    ) -> Result<reqwest::Response, Error> {
        let method_for_log = method.clone();
        let mut req = self.http.request(method, self.core.url(path));
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        if let Some(n) = self.core.client_name() {
            req = req.header("X-Client-Name", n);
        }
        let started = Instant::now();
        let sent = req.send().await;
        log_request(
            &method_for_log,
            path,
            started,
            &sent.as_ref().map(|r| r.status().as_u16()),
        );
        let res = sent?;
        let status = res.status();
        if status.is_success() {
            return Ok(res);
        }
        Err(api_error(
            status.as_u16(),
            res.text().await.unwrap_or_default(),
        ))
    }
}
