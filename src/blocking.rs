//! Synchronous wrapper around [`crate::Client`] for callers that don't run
//! their own `tokio` executor.
//!
//! Enabled via the `blocking` cargo feature. Internally owns a small
//! multi-thread `tokio` runtime and blocks on the async client for every
//! call — the HTTP transport, retry policy, and error mapping are not
//! duplicated; this is a thin synchronous facade over [`crate::Client`].

use std::time::Duration;

use serde_json::Value;

use crate::autoresponders::PushJobRequest;
use crate::client::{Client, ListJobsParams, WaitForJobOptions};
use crate::error::{Error, Result};
use crate::models::{
    AutoresponderConnection, AutoresponderList, AutoresponderPush, BulkJob, JobStatus, Page,
    PingResult, Usage, VerifyResult,
};

/// Builder for [`BlockingClient`]. Mirrors [`crate::ClientBuilder`].
pub struct BlockingClientBuilder {
    inner: crate::client::ClientBuilder,
}

impl BlockingClientBuilder {
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.inner = self.inner.base_url(base_url);
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.timeout(timeout);
        self
    }

    pub fn bulk_timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.bulk_timeout(timeout);
        self
    }

    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.inner = self.inner.max_retries(max_retries);
        self
    }

    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.inner = self.inner.user_agent(user_agent);
        self
    }

    pub fn allow_insecure(mut self, allow_insecure: bool) -> Self {
        self.inner = self.inner.allow_insecure(allow_insecure);
        self
    }

    pub fn build(self) -> Result<BlockingClient> {
        let client = self.inner.build()?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|e| Error::InvalidRequest(format!("failed to start tokio runtime: {e}")))?;
        Ok(BlockingClient { client, runtime })
    }
}

/// Synchronous EmailZeno client. Same method surface as [`crate::Client`],
/// without `async`/`.await`.
pub struct BlockingClient {
    client: Client,
    runtime: tokio::runtime::Runtime,
}

impl BlockingClient {
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        Self::builder(api_key).build()
    }

    pub fn builder(api_key: impl Into<String>) -> BlockingClientBuilder {
        BlockingClientBuilder {
            inner: Client::builder(api_key),
        }
    }

    pub fn verify(&self, email: &str, deep_probe: bool) -> Result<VerifyResult> {
        self.runtime.block_on(self.client.verify(email, deep_probe))
    }

    pub fn verify_bulk(&self, emails: &[String], deep_probe: bool) -> Result<BulkJob> {
        self.runtime
            .block_on(self.client.verify_bulk(emails, deep_probe))
    }

    pub fn verify_bulk_csv(&self, csv: &str, deep_probe: bool) -> Result<BulkJob> {
        self.runtime
            .block_on(self.client.verify_bulk_csv(csv, deep_probe))
    }

    pub fn get_job(&self, job_id: &str) -> Result<JobStatus> {
        self.runtime.block_on(self.client.get_job(job_id))
    }

    pub fn list_jobs(&self, params: ListJobsParams<'_>) -> Result<Page<JobStatus>> {
        self.runtime.block_on(self.client.list_jobs(params))
    }

    pub fn get_job_results(
        &self,
        job_id: &str,
        page: Option<u32>,
        per_page: Option<u32>,
    ) -> Result<Page<VerifyResult>> {
        self.runtime
            .block_on(self.client.get_job_results(job_id, page, per_page))
    }

    pub fn export_job_results(&self, job_id: &str) -> Result<String> {
        self.runtime
            .block_on(self.client.export_job_results(job_id))
    }

    pub fn ping(&self) -> Result<PingResult> {
        self.runtime.block_on(self.client.ping())
    }

    pub fn get_usage(&self) -> Result<Usage> {
        self.runtime.block_on(self.client.get_usage())
    }

    pub fn get_usage_series(&self, days: u32) -> Result<Value> {
        self.runtime.block_on(self.client.get_usage_series(days))
    }

    pub fn wait_for_job(&self, job_id: &str, options: WaitForJobOptions) -> Result<JobStatus> {
        self.runtime
            .block_on(self.client.wait_for_job(job_id, options))
    }

    pub fn list_connections(&self) -> Result<Page<AutoresponderConnection>> {
        self.runtime
            .block_on(self.client.autoresponders().list_connections())
    }

    pub fn list_lists(&self, connection_id: &str) -> Result<Page<AutoresponderList>> {
        self.runtime
            .block_on(self.client.autoresponders().list_lists(connection_id))
    }

    pub fn push_job(&self, job_id: &str, request: PushJobRequest<'_>) -> Result<AutoresponderPush> {
        self.runtime
            .block_on(self.client.autoresponders().push_job(job_id, request))
    }

    pub fn get_push(&self, push_id: &str) -> Result<AutoresponderPush> {
        self.runtime
            .block_on(self.client.autoresponders().get_push(push_id))
    }
}
