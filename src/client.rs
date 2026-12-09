use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE, RETRY_AFTER};
use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::error::{invalid, ApiError, Error, Result};

/// Crate version, sent in the `User-Agent` header.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Production API endpoint.
pub const DEFAULT_BASE_URL: &str = "https://api.mails.fit";
/// Environment variable read when no API key is given.
pub const ENV_API_KEY: &str = "MAILSFIT_API_KEY";

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RETRIES: u32 = 2;
/// A longer `Retry-After` (e.g. a daily quota) is returned as an error instead of waited for.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Async client for the mails.fit API. Cheap to clone; clones share a connection pool.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

struct Inner {
    http: reqwest::Client,
    base: Url,
    auth: Option<HeaderValue>,
    timeout: Duration,
    max_retries: u32,
    retry_base: Duration,
    retry_cap: Duration,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never print the key.
        f.debug_struct("Client")
            .field("base_url", &self.inner.base.as_str())
            .field("has_api_key", &self.inner.auth.is_some())
            .field("timeout", &self.inner.timeout)
            .field("max_retries", &self.inner.max_retries)
            .finish()
    }
}

/// Configures a [`Client`].
#[derive(Debug, Clone)]
pub struct ClientBuilder {
    api_key: Option<String>,
    base_url: String,
    timeout: Duration,
    max_retries: u32,
    allow_insecure_http: bool,
    retry_base: Duration,
    retry_cap: Duration,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            api_key: None,
            base_url: DEFAULT_BASE_URL.to_owned(),
            timeout: DEFAULT_TIMEOUT,
            max_retries: DEFAULT_MAX_RETRIES,
            allow_insecure_http: false,
            retry_base: Duration::from_millis(500),
            retry_cap: Duration::from_secs(8),
        }
    }
}

impl ClientBuilder {
    /// Sets the API key (`mf_live_...`). Without it `MAILSFIT_API_KEY` is read;
    /// the public tools also work with no key at all.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    /// Overrides the endpoint. It must be https unless [`Self::allow_insecure_http`] is set.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// Bounds each attempt's wait for response headers, and again the body read (default 30 s).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// How many times a failed request is retried (default 2).
    pub fn max_retries(mut self, n: u32) -> Self {
        self.max_retries = n;
        self
    }

    /// Allows a plain `http://` base URL, for local mock servers only.
    pub fn allow_insecure_http(mut self, allow: bool) -> Self {
        self.allow_insecure_http = allow;
        self
    }

    /// Exponential backoff between retries without `Retry-After`: starts at
    /// `base`, doubles per attempt, capped at `cap`, with jitter (default 500 ms / 8 s).
    pub fn retry_backoff(mut self, base: Duration, cap: Duration) -> Self {
        self.retry_base = base;
        self.retry_cap = cap;
        self
    }

    /// Builds the client.
    pub fn build(self) -> Result<Client> {
        let key = self
            .api_key
            .or_else(|| std::env::var(ENV_API_KEY).ok())
            .filter(|k| !k.is_empty());
        let auth = match key {
            Some(k) => {
                let mut v = HeaderValue::from_str(&format!("Bearer {k}"))
                    .map_err(|_| invalid("API key contains characters not allowed in a header"))?;
                v.set_sensitive(true);
                Some(v)
            }
            None => None,
        };
        let base =
            Url::parse(self.base_url.trim_end_matches('/')).map_err(|e| invalid(format!("invalid base URL: {e}")))?;
        let scheme_ok = base.scheme() == "https" || (self.allow_insecure_http && base.scheme() == "http");
        if !scheme_ok || base.cannot_be_a_base() || base.host_str().is_none() {
            return Err(invalid(
                "base URL must be an https URL (allow_insecure_http permits http for local testing)",
            ));
        }
        let http = reqwest::Client::builder()
            .user_agent(format!("mailsfit-rust/{VERSION}"))
            .build()?;
        Ok(Client {
            inner: Arc::new(Inner {
                http,
                base,
                auth,
                timeout: self.timeout,
                max_retries: self.max_retries,
                retry_base: self.retry_base,
                retry_cap: self.retry_cap,
            }),
        })
    }
}

/// One API call. The body is kept as bytes so retries can resend it.
pub(crate) struct Req {
    pub method: Method,
    pub path: Vec<String>,
    pub query: Vec<(&'static str, String)>,
    pub body: Option<(Bytes, String)>,
    pub idempotency_key: Option<String>,
}

impl Req {
    pub fn new(method: Method, path: &[&str]) -> Self {
        Self {
            method,
            path: path.iter().map(|s| (*s).to_owned()).collect(),
            query: Vec::new(),
            body: None,
            idempotency_key: None,
        }
    }

    pub fn get(path: &[&str]) -> Self {
        Self::new(Method::GET, path)
    }

    pub fn json<T: serde::Serialize + ?Sized>(mut self, body: &T) -> Result<Self> {
        self.body = Some((serde_json::to_vec(body)?.into(), "application/json".to_owned()));
        Ok(self)
    }
}

impl Client {
    /// A client with the given API key and default settings.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        Self::builder().api_key(api_key).build()
    }

    /// A client reading the key from `MAILSFIT_API_KEY`.
    pub fn from_env() -> Result<Self> {
        Self::builder().build()
    }

    /// Starts configuring a client.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Runs `req` and decodes the JSON answer.
    pub(crate) async fn json<T: DeserializeOwned>(&self, req: Req) -> Result<T> {
        let resp = self.send(&req).await?;
        let body = self.read_body(resp).await?;
        Ok(serde_json::from_slice(&body)?)
    }

    /// Runs `req` and ignores the answer body (204s).
    pub(crate) async fn empty(&self, req: Req) -> Result<()> {
        let resp = self.send(&req).await?;
        self.read_body(resp).await.map(drop)
    }

    /// Runs `req` and returns the whole body.
    pub(crate) async fn bytes(&self, req: Req) -> Result<Bytes> {
        let resp = self.send(&req).await?;
        self.read_body(resp).await
    }

    async fn read_body(&self, resp: reqwest::Response) -> Result<Bytes> {
        match tokio::time::timeout(self.inner.timeout, resp.bytes()).await {
            Ok(r) => Ok(r?),
            Err(_) => Err(Error::Timeout),
        }
    }

    /// Sends `req` with retries; returns a 2xx/3xx response with its body unread.
    pub(crate) async fn send(&self, req: &Req) -> Result<reqwest::Response> {
        let mut attempt = 0;
        loop {
            let can_retry = attempt < self.inner.max_retries;
            let resp = match self.attempt(req).await {
                Ok(resp) => resp,
                // Only GETs are safe to resend after a network failure.
                Err(e) if can_retry && req.method == Method::GET => {
                    drop(e);
                    tokio::time::sleep(self.backoff(attempt)).await;
                    attempt += 1;
                    continue;
                }
                Err(e) => return Err(e),
            };
            let status = resp.status();
            if !status.is_client_error() && !status.is_server_error() {
                return Ok(resp);
            }
            let headers = resp.headers().clone();
            // Best effort: a failed body read still reports the status.
            let body = self.read_body(resp).await.unwrap_or_default();
            let err = decode_error(status, &headers, &body);
            let retryable = status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE;
            if retryable && can_retry {
                let wait = err.retry_after.unwrap_or_else(|| self.backoff(attempt));
                if wait <= MAX_RETRY_AFTER {
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                    continue;
                }
            }
            return Err(Error::from_api(err));
        }
    }

    async fn attempt(&self, req: &Req) -> Result<reqwest::Response> {
        let mut url = self.inner.base.clone();
        {
            let mut segs = url
                .path_segments_mut()
                .map_err(|()| invalid("base URL cannot hold a path"))?;
            segs.pop_if_empty();
            segs.extend(&req.path);
        }
        if !req.query.is_empty() {
            url.query_pairs_mut().extend_pairs(&req.query);
        }
        let mut rb = self
            .inner
            .http
            .request(req.method.clone(), url)
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(auth) = &self.inner.auth {
            rb = rb.header(AUTHORIZATION, auth.clone());
        }
        if let Some(key) = &req.idempotency_key {
            rb = rb.header("Idempotency-Key", key);
        }
        if let Some((body, content_type)) = &req.body {
            rb = rb.header(CONTENT_TYPE, content_type).body(body.clone());
        }
        match tokio::time::timeout(self.inner.timeout, rb.send()).await {
            Ok(r) => Ok(r?),
            Err(_) => Err(Error::Timeout),
        }
    }

    /// Exponential backoff with jitter in [d/2, d].
    fn backoff(&self, attempt: u32) -> Duration {
        let d = self
            .inner
            .retry_base
            .checked_mul(1 << attempt.min(16))
            .unwrap_or(self.inner.retry_cap)
            .min(self.inner.retry_cap);
        // RandomState is seeded randomly per instance: enough for jitter, no rand crate.
        let r = RandomState::new().build_hasher().finish();
        let half = d / 2;
        half + half.mul_f64((r % 1000) as f64 / 1000.0)
    }
}

/// Reads either `{"error": {"code", "message"}}` or `{"error": "message", "retry_after": n}`.
fn decode_error(status: StatusCode, headers: &HeaderMap, body: &[u8]) -> ApiError {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Inner {
        Obj {
            code: Option<String>,
            message: Option<String>,
        },
        Text(String),
    }
    #[derive(Deserialize)]
    struct Envelope {
        error: Option<Inner>,
        retry_after: Option<f64>,
    }
    let env = serde_json::from_slice::<Envelope>(body).ok();
    let (code, mut message) = match env.as_ref().and_then(|e| e.error.as_ref()) {
        Some(Inner::Obj { code, message }) => (code.clone(), message.clone().unwrap_or_default()),
        Some(Inner::Text(m)) => (None, m.clone()),
        None => (None, String::new()),
    };
    if message.is_empty() {
        let text = String::from_utf8_lossy(body).trim().to_owned();
        message = if text.is_empty() || text.len() > 200 {
            status.canonical_reason().unwrap_or("error").to_owned()
        } else {
            text
        };
    }
    let header = |name| headers.get(name).and_then(|v: &HeaderValue| v.to_str().ok());
    let retry_after = header(RETRY_AFTER.as_str())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs)
        .or_else(|| {
            env.and_then(|e| e.retry_after)
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map(Duration::from_secs_f64)
        });
    ApiError {
        status: status.as_u16(),
        code: code.filter(|c| !c.is_empty()),
        message,
        request_id: header("x-request-id").map(str::to_owned),
        retry_after,
    }
}
