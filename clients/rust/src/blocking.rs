//! Synchronous client, behind the `blocking` feature (on by default). It has the same methods as the async
//! [`Client`](crate::Client). Do not call it from inside an async runtime thread: use the async client there.
use std::{sync::RwLock, time::Instant};

use serde_json::Value;

use crate::{
    api_error, log_evaluated, log_request, AccessToken, ClientBuilder, Core, Error,
    EvaluateOptions, Evaluation, TokenCache,
};

/// Blocking client. `Send + Sync`, so it can be shared between threads (wrap in `Arc`).
pub struct Client {
    core: Core,
    http: reqwest::blocking::Client,
    token: RwLock<TokenCache>,
}

impl Client {
    /// Same builder as the async client; finish it with `build_blocking()`.
    pub fn builder(base_url: impl Into<String>, api_key: impl Into<String>) -> ClientBuilder {
        crate::Client::builder(base_url, api_key)
    }

    pub(crate) fn new(b: ClientBuilder) -> Result<Self, Error> {
        let http = reqwest::blocking::Client::builder()
            .timeout(b.timeout_value())
            .build()?;
        Ok(Self {
            core: b.into_core()?,
            http,
            token: RwLock::new(TokenCache::default()),
        })
    }

    pub fn evaluate(&self, flag: &str, options: &EvaluateOptions) -> Result<Evaluation, Error> {
        let body = self.core.eval_body(flag, options);
        let token = self.bearer()?;
        let res = self.send(
            reqwest::Method::POST,
            "/v1/evaluate",
            Some(&body),
            Some(&token),
        )?;
        let e: Evaluation = res.json()?;
        log_evaluated(&e);
        Ok(e)
    }

    /// Checks that the server is reachable and healthy (`GET /healthz`). No key is sent.
    pub fn ping(&self) -> Result<(), Error> {
        self.send(reqwest::Method::GET, "/healthz", None, None)
            .map(drop)
    }

    /// Checks that the configured key is valid (`GET /v1/ping`). See [`crate::Client::authenticated_ping`].
    pub fn authenticated_ping(&self) -> Result<(), Error> {
        self.send(
            reqwest::Method::GET,
            "/v1/ping",
            None,
            Some(self.core.key()),
        )
        .map(drop)
    }

    /// Exchanges a generator key (`abg_`) for a short-lived access key. `ttl_seconds` is 60 to 3600.
    pub fn mint_access_token(&self, ttl_seconds: u32) -> Result<AccessToken, Error> {
        let body = Core::mint_body(ttl_seconds);
        Ok(self
            .send(
                reqwest::Method::POST,
                "/v1/access-tokens",
                Some(&body),
                Some(self.core.key()),
            )?
            .json()?)
    }

    fn bearer(&self) -> Result<String, Error> {
        if !self.core.is_generator() {
            return Ok(self.core.key().to_string());
        }
        // Fast path: many readers can check the cache at once.
        let cached = self.token.read().unwrap_or_else(|e| e.into_inner()).get();
        if let Some(t) = cached {
            return Ok(t);
        }
        let mut cache = self.token.write().unwrap_or_else(|e| e.into_inner());
        // Another thread may have minted while this one waited for the write lock.
        if let Some(t) = cache.get() {
            return Ok(t);
        }
        Ok(cache.set(self.mint_access_token(3600)?))
    }

    fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
        token: Option<&str>,
    ) -> Result<reqwest::blocking::Response, Error> {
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
        let sent = req.send();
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
        Err(api_error(status.as_u16(), res.text().unwrap_or_default()))
    }
}
