//! EmailZeno async client — method surface per `sdks/CONTRACT.md` §2.

use std::time::Duration;

use reqwest::{Method, StatusCode};
use serde::Serialize;
use serde_json::Value;

use crate::autoresponders::Autoresponders;
use crate::error::{from_response, Error, Result};
use crate::models::{BulkJob, JobStatus, JobStatusEnvelope, Page, PingResult, Usage, VerifyResult};

const DEFAULT_BASE_URL: &str = "https://app.emailzeno.com/api";
const DEFAULT_TIMEOUT_SECS: u64 = 15;
const DEFAULT_BULK_TIMEOUT_SECS: u64 = 60;
const DEFAULT_MAX_RETRIES: u32 = 2;

/// `wait_for_job` polling defaults (CONTRACT §6 — mandatory timeout, never infinite).
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(2);
const DEFAULT_WAIT_TIMEOUT: Duration = Duration::from_secs(300);

const MAX_BULK_EMAILS: usize = 100_000;

const RETRYABLE_STATUSES: &[u16] = &[429, 500, 502, 503, 504];

/// Options for [`Client::wait_for_job`].
#[derive(Debug, Clone, Copy)]
pub struct WaitForJobOptions {
    pub poll_interval: Duration,
    pub timeout: Duration,
}

impl Default for WaitForJobOptions {
    fn default() -> Self {
        Self {
            poll_interval: DEFAULT_POLL_INTERVAL,
            timeout: DEFAULT_WAIT_TIMEOUT,
        }
    }
}

/// Builder for [`Client`].
pub struct ClientBuilder {
    api_key: String,
    base_url: String,
    timeout: Duration,
    bulk_timeout: Duration,
    max_retries: u32,
    user_agent: Option<String>,
    allow_insecure: bool,
}

impl ClientBuilder {
    fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: DEFAULT_BASE_URL.to_string(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            bulk_timeout: Duration::from_secs(DEFAULT_BULK_TIMEOUT_SECS),
            max_retries: DEFAULT_MAX_RETRIES,
            user_agent: None,
            allow_insecure: false,
        }
    }

    /// API base URL. Default `https://app.emailzeno.com/api`. Must be
    /// `https://` unless [`allow_insecure`](Self::allow_insecure) is set.
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Per-request timeout for standard requests. Default 15s.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Per-request timeout for `verify_bulk`. Default 60s (test-mode bulk
    /// calls inline synchronous verification and can take longer).
    pub fn bulk_timeout(mut self, timeout: Duration) -> Self {
        self.bulk_timeout = timeout;
        self
    }

    /// Max retry attempts for idempotent GET requests only. POSTs are never
    /// auto-retried (CONTRACT §5). Default 2.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Custom `User-Agent` header value.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// Permit a non-HTTPS `base_url` (e.g. local development). Off by
    /// default — the Bearer key rides every request and must never be sent
    /// over a downgraded scheme.
    pub fn allow_insecure(mut self, allow_insecure: bool) -> Self {
        self.allow_insecure = allow_insecure;
        self
    }

    /// Build the [`Client`].
    ///
    /// # Errors
    /// Returns [`Error::InvalidRequest`] if `api_key` is empty, or if
    /// `base_url` is not `https://` and `allow_insecure` is `false`.
    pub fn build(self) -> Result<Client> {
        if self.api_key.is_empty() {
            return Err(Error::InvalidRequest("api_key is required".to_string()));
        }
        if !self.allow_insecure && !self.base_url.starts_with("https://") {
            return Err(Error::InvalidRequest(
                "base_url must use https:// (the Bearer key is sent on every request; \
                 call .allow_insecure(true) to override for local development)"
                    .to_string(),
            ));
        }

        let base_url = self.base_url.trim_end_matches('/').to_string();
        let user_agent = self
            .user_agent
            .unwrap_or_else(|| format!("emailzeno-rust/{}", env!("CARGO_PKG_VERSION")));

        let http = reqwest::Client::builder()
            .timeout(self.timeout)
            .build()
            .map_err(|e| Error::InvalidRequest(format!("failed to build HTTP client: {e}")))?;

        Ok(Client {
            http,
            base_url,
            api_key: self.api_key,
            timeout: self.timeout,
            bulk_timeout: self.bulk_timeout,
            max_retries: self.max_retries,
            user_agent,
        })
    }
}

/// Client for the EmailZeno bulk SMTP email verification API.
///
/// ```no_run
/// # async fn run() -> emailzeno::Result<()> {
/// let client = emailzeno::Client::new("ec_live_...")?;
/// let result = client.verify("someone@example.com", false).await?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct Client {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
    timeout: Duration,
    bulk_timeout: Duration,
    max_retries: u32,
    user_agent: String,
}

impl Client {
    /// Construct a client with default options. See [`ClientBuilder`] to
    /// customize `base_url`, timeouts, retries, or `user_agent`.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        Self::builder(api_key).build()
    }

    /// Start a [`ClientBuilder`].
    pub fn builder(api_key: impl Into<String>) -> ClientBuilder {
        ClientBuilder::new(api_key)
    }

    /// Namespace for `autoresponders.*` methods (permission-gated).
    pub fn autoresponders(&self) -> Autoresponders<'_> {
        Autoresponders::new(self)
    }

    // -- Core -------------------------------------------------------------

    /// Verify a single email address.
    ///
    /// Credit-mutating — never auto-retried on failure (CONTRACT §5).
    pub async fn verify(&self, email: &str, deep_probe: bool) -> Result<VerifyResult> {
        if email.trim().is_empty() {
            return Err(Error::InvalidRequest(
                "email must be a non-empty string".to_string(),
            ));
        }
        #[derive(Serialize)]
        struct Payload<'a> {
            email: &'a str,
            deep_probe: bool,
        }
        self.request_json(
            Method::POST,
            "/v1/verify",
            false,
            self.default_timeout(),
            None::<&()>,
            Some(&Payload { email, deep_probe }),
        )
        .await
    }

    /// Submit a bulk verification job.
    ///
    /// `emails` may be up to 100,000 addresses. Returns a [`BulkJob`]
    /// handle: in live mode this is a queued-job handle (HTTP 202, no
    /// results); in test mode (`ec_test_` keys) the server responds HTTP 200
    /// with inlined `results` and no `job_id` — check
    /// [`BulkJob::is_test_mode`] to discriminate (CONTRACT §11).
    ///
    /// Credit-mutating — never auto-retried on failure (CONTRACT §5).
    pub async fn verify_bulk(&self, emails: &[String], deep_probe: bool) -> Result<BulkJob> {
        if emails.is_empty() {
            return Err(Error::InvalidRequest(
                "emails must not be empty".to_string(),
            ));
        }
        if emails.len() > MAX_BULK_EMAILS {
            return Err(Error::InvalidRequest(format!(
                "emails must not exceed {MAX_BULK_EMAILS} entries"
            )));
        }
        #[derive(Serialize)]
        struct Payload<'a> {
            emails: &'a [String],
            deep_probe: bool,
        }
        let mut job: BulkJob = self
            .request_json(
                Method::POST,
                "/v1/verify/bulk",
                false,
                self.bulk_timeout,
                None::<&()>,
                Some(&Payload { emails, deep_probe }),
            )
            .await?;
        if job.id.is_none() {
            job.id = job.job_id.map(|id| id.to_string());
        }
        Ok(job)
    }

    /// Split a CSV/newline-separated string into an email list, then submit
    /// via [`Client::verify_bulk`]. SDK-side convenience only — the server
    /// requires an array and rejects a raw string with a 422 (CONTRACT §2).
    pub async fn verify_bulk_csv(&self, csv: &str, deep_probe: bool) -> Result<BulkJob> {
        let emails = split_csv_emails(csv);
        self.verify_bulk(&emails, deep_probe).await
    }

    /// Fetch job status. The only job-status route available to API keys.
    pub async fn get_job(&self, job_id: &str) -> Result<JobStatus> {
        let path = format!("/v1/jobs/{}", urlencode(job_id));
        let envelope: JobStatusEnvelope = self
            .request_json(
                Method::GET,
                &path,
                true,
                self.default_timeout(),
                None::<&()>,
                None::<&()>,
            )
            .await?;
        Ok(envelope.job)
    }

    /// List jobs, paginated.
    pub async fn list_jobs(&self, params: ListJobsParams<'_>) -> Result<Page<JobStatus>> {
        let mut query: Vec<(&str, String)> = vec![
            ("page", params.page.unwrap_or(1).to_string()),
            ("per_page", params.per_page.unwrap_or(20).to_string()),
        ];
        if let Some(status) = params.status {
            query.push(("status", status.to_string()));
        }
        if let Some(since) = params.since {
            query.push(("since", since.to_string()));
        }
        self.request_json(
            Method::GET,
            "/v1/jobs",
            true,
            self.default_timeout(),
            Some(&query),
            None::<&()>,
        )
        .await
    }

    /// Fetch a page of per-email results for a job — the canonical
    /// bulk-results path.
    pub async fn get_job_results(
        &self,
        job_id: &str,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<Page<VerifyResult>> {
        let path = format!("/v1/jobs/{}/results", urlencode(job_id));
        let query = [
            ("page", page.unwrap_or(1).to_string()),
            ("per_page", per_page.unwrap_or(50).to_string()),
        ];
        self.request_json(
            Method::GET,
            &path,
            true,
            self.default_timeout(),
            Some(&query),
            None::<&()>,
        )
        .await
    }

    /// Fetch raw CSV export of job results.
    pub async fn export_job_results(&self, job_id: &str) -> Result<String> {
        let path = format!("/v1/jobs/{}/results/export", urlencode(job_id));
        self.request_text(Method::GET, &path, true, self.default_timeout())
            .await
    }

    /// Lightweight auth/account check. Does not consume credits.
    pub async fn ping(&self) -> Result<PingResult> {
        self.request_json(
            Method::GET,
            "/v1/ping",
            true,
            self.default_timeout(),
            None::<&()>,
            None::<&()>,
        )
        .await
    }

    /// Account credits, plan, and daily quota. Use this for balance checks
    /// (there is no API-key `/account` route).
    pub async fn get_usage(&self) -> Result<Usage> {
        self.request_json(
            Method::GET,
            "/v1/usage",
            true,
            self.default_timeout(),
            None::<&()>,
            None::<&()>,
        )
        .await
    }

    /// Daily verification + push counts for the last `days` days (1-90).
    pub async fn get_usage_series(&self, days: u32) -> Result<Value> {
        if !(1..=90).contains(&days) {
            return Err(Error::InvalidRequest(
                "days must be between 1 and 90".to_string(),
            ));
        }
        let query = [("days", days.to_string())];
        self.request_json(
            Method::GET,
            "/v1/usage/series",
            true,
            self.default_timeout(),
            Some(&query),
            None::<&()>,
        )
        .await
    }

    // -- Helpers ------------------------------------------------------------

    /// Poll `get_job` until the job reaches a terminal state.
    ///
    /// Exits on ANY terminal state (`completed`, `failed`, `cancelled`).
    /// Returns on `completed`; errors on `failed`/`cancelled`. Always
    /// bounded by `options.timeout` — a failed job never transitions to
    /// `completed`, so unconditional polling would hang forever; in-flight
    /// jobs are also lost on engine restart by design.
    pub async fn wait_for_job(
        &self,
        job_id: &str,
        options: WaitForJobOptions,
    ) -> Result<JobStatus> {
        if options.poll_interval.is_zero() {
            return Err(Error::InvalidRequest(
                "poll_interval must be positive".to_string(),
            ));
        }
        if options.timeout.is_zero() {
            return Err(Error::InvalidRequest(
                "timeout must be positive".to_string(),
            ));
        }

        let deadline = tokio::time::Instant::now() + options.timeout;
        loop {
            let job = self.get_job(job_id).await?;
            match job.status.as_deref() {
                Some("completed") => return Ok(job),
                Some("failed") | Some("cancelled") => {
                    return Err(Error::JobFailed {
                        job_id: job_id.to_string(),
                        status: job.status.clone().unwrap_or_default(),
                    });
                }
                _ => {}
            }

            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Err(Error::WaitTimeout {
                    job_id: job_id.to_string(),
                    timeout_secs: options.timeout.as_secs_f64(),
                    last_status: job.status.clone(),
                });
            }
            let sleep_for = std::cmp::min(options.poll_interval, deadline - now);
            tokio::time::sleep(sleep_for).await;
        }
    }

    // -- Internal transport ---------------------------------------------

    fn default_timeout(&self) -> Duration {
        self.timeout
    }

    /// Standard per-request timeout, exposed for the `autoresponders`
    /// sub-module which shares this client's transport.
    pub(crate) fn default_timeout_pub(&self) -> Duration {
        self.timeout
    }

    pub(crate) async fn request_json<Q, B, T>(
        &self,
        method: Method,
        path: &str,
        retryable: bool,
        timeout: Duration,
        query: Option<&Q>,
        body: Option<&B>,
    ) -> Result<T>
    where
        Q: Serialize + ?Sized,
        B: Serialize + ?Sized,
        T: serde::de::DeserializeOwned,
    {
        let text = self
            .send(method, path, retryable, timeout, query, body)
            .await?;
        serde_json::from_str(&text).map_err(|e| Error::Api {
            status: 200,
            code: None,
            message: format!("failed to decode response body: {e}"),
            body: from_response_body_preview(&text),
        })
    }

    async fn request_text(
        &self,
        method: Method,
        path: &str,
        retryable: bool,
        timeout: Duration,
    ) -> Result<String> {
        self.send(method, path, retryable, timeout, None::<&()>, None::<&()>)
            .await
    }

    async fn send<Q, B>(
        &self,
        method: Method,
        path: &str,
        retryable: bool,
        timeout: Duration,
        query: Option<&Q>,
        body: Option<&B>,
    ) -> Result<String>
    where
        Q: Serialize + ?Sized,
        B: Serialize + ?Sized,
    {
        let url = format!("{}{}", self.base_url, path);
        let max_attempts = if retryable { self.max_retries + 1 } else { 1 };
        let mut attempt = 0u32;

        loop {
            attempt += 1;
            let mut req = self
                .http
                .request(method.clone(), &url)
                .timeout(timeout)
                .bearer_auth(&self.api_key)
                .header("Accept", "application/json")
                .header("User-Agent", &self.user_agent);
            if let Some(q) = query {
                req = req.query(q);
            }
            if let Some(b) = body {
                req = req.json(b);
            }

            let send_result = req.send().await;

            let response = match send_result {
                Ok(resp) => resp,
                Err(err) => {
                    let is_timeout = err.is_timeout();
                    if retryable && attempt < max_attempts {
                        tokio::time::sleep(backoff_duration(attempt)).await;
                        continue;
                    }
                    return Err(if is_timeout {
                        Error::Timeout {
                            message: err.to_string(),
                        }
                    } else {
                        Error::Connection {
                            message: err.to_string(),
                        }
                    });
                }
            };

            let status = response.status();
            if retryable && attempt < max_attempts && is_retryable_status(status) {
                let retry_after = parse_retry_after(&response);
                let wait = if status == StatusCode::TOO_MANY_REQUESTS {
                    retry_after
                        .map(Duration::from_secs_f64)
                        .unwrap_or_else(|| backoff_duration(attempt))
                } else {
                    backoff_duration(attempt)
                };
                tokio::time::sleep(wait).await;
                continue;
            }

            if status.is_success() {
                return response.text().await.map_err(|e| Error::Connection {
                    message: e.to_string(),
                });
            }

            let retry_after = parse_retry_after(&response);
            let status_code = status.as_u16();
            let body_text = response.text().await.unwrap_or_default();
            return Err(from_response(status_code, retry_after, &body_text));
        }
    }
}

fn from_response_body_preview(text: &str) -> Option<Value> {
    if text.is_empty() {
        None
    } else {
        Some(Value::String(text.chars().take(500).collect()))
    }
}

fn is_retryable_status(status: StatusCode) -> bool {
    RETRYABLE_STATUSES.contains(&status.as_u16())
}

fn parse_retry_after(response: &reqwest::Response) -> Option<f64> {
    response
        .headers()
        .get("Retry-After")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<f64>().ok())
}

fn backoff_duration(attempt: u32) -> Duration {
    let secs = 0.5_f64 * 2f64.powi(attempt as i32 - 1);
    Duration::from_secs_f64(secs.min(8.0))
}

fn urlencode(value: &str) -> String {
    // Path segments here are job IDs / connection IDs (numeric or opaque
    // tokens) — percent-encode conservatively without pulling in a full
    // URL-encoding crate.
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub(crate) fn split_csv_emails(csv: &str) -> Vec<String> {
    csv.replace('\n', ",")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Query parameters for [`Client::list_jobs`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ListJobsParams<'a> {
    pub status: Option<&'a str>,
    pub since: Option<&'a str>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}
