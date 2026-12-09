use std::time::Duration;

use reqwest::Method;
use serde_json::Value;

use super::require;
use crate::client::{Client, Req};
use crate::error::{invalid, Result};
use crate::models::{EmailFinderParams, FinderTask, FinderTaskParams, RunRef, SpamTrapResult, ToolResult};
use crate::poll::{poll, WaitOptions};

/// Public tools, the email finder and domain search. Get it from [`Client::tools`].
#[derive(Debug, Clone, Copy)]
pub struct Tools<'a> {
    pub(crate) client: &'a Client,
}

impl Tools<'_> {
    /// Runs a public DNS or deliverability tool (no API key needed): `mx-lookup`,
    /// `dns-lookup`, `spf-checker`, `dkim-checker` (with `selector`),
    /// `dmarc-checker`, `blacklist-checker` or `spam-trap-checker`.
    pub async fn run(&self, slug: &str, q: &str, selector: Option<&str>) -> Result<ToolResult> {
        require(slug, "tool slug")?;
        if q.is_empty() || q.len() > 300 {
            return Err(invalid("q must be 1 to 300 characters"));
        }
        let mut req = Req::get(&["v1", "tools", slug]);
        req.query.push(("q", q.to_owned()));
        if let Some(s) = selector.filter(|s| !s.is_empty()) {
            req.query.push(("selector", s.to_owned()));
        }
        self.client.json(req).await
    }

    /// Spam-trap risk of an address or domain: a risk indicator, never a verdict.
    pub async fn spam_trap_checker(&self, q: &str) -> Result<SpamTrapResult> {
        require(q, "q")?;
        let mut req = Req::get(&["v1", "tools", "spam-trap-checker"]);
        req.query.push(("q", q.to_owned()));
        self.client.json(req).await
    }

    /// Starts looking for a person's address; poll it with [`Self::get_run`].
    pub async fn email_finder(&self, params: &EmailFinderParams) -> Result<RunRef> {
        check_person(&params.first_name, &params.last_name, &params.domain, &params.company)?;
        self.client
            .json(Req::new(Method::POST, &["v1", "tools", "email-finder"]).json(params)?)
            .await
    }

    /// Starts collecting public addresses on a domain; poll it with [`Self::get_run`].
    pub async fn domain_search(&self, domain: &str) -> Result<RunRef> {
        require(domain, "domain")?;
        let body = serde_json::json!({ "domain": domain });
        self.client
            .json(Req::new(Method::POST, &["v1", "tools", "domain-search"]).json(&body)?)
            .await
    }

    /// A finder or domain-search run (untyped in the API schema).
    pub async fn get_run(&self, id: i64) -> Result<Value> {
        self.client
            .json(Req::get(&["v1", "tools", "runs", &id.to_string()]))
            .await
    }
}

fn check_person(first: &str, last: &str, domain: &Option<String>, company: &Option<String>) -> Result<()> {
    if first.is_empty() || last.is_empty() {
        return Err(invalid("first and last name are required"));
    }
    if domain.as_deref().unwrap_or("").is_empty() && company.as_deref().unwrap_or("").is_empty() {
        return Err(invalid("domain or company is required"));
    }
    Ok(())
}

/// Queued person lookups. Get it from [`Client::finder_tasks`].
#[derive(Debug, Clone, Copy)]
pub struct FinderTasks<'a> {
    pub(crate) client: &'a Client,
}

impl FinderTasks<'_> {
    /// Queues a lookup; it counts as an email-finder run.
    pub async fn create(&self, params: &FinderTaskParams) -> Result<RunRef> {
        check_person(&params.first_name, &params.last_name, &params.domain, &params.company)?;
        if params.source_url.as_deref().is_some_and(|u| u.len() > 512) {
            return Err(invalid("source URL must be at most 512 characters"));
        }
        self.client
            .json(Req::new(Method::POST, &["v1", "finder", "tasks"]).json(params)?)
            .await
    }

    /// Status and results of a lookup.
    pub async fn get(&self, id: i64) -> Result<FinderTask> {
        self.client
            .json(Req::get(&["v1", "finder", "tasks", &id.to_string()]))
            .await
    }

    /// Polls [`Self::get`] until done or failed (default every 3 s for up to 5 min).
    pub async fn wait_until_done(&self, id: i64, options: &WaitOptions) -> Result<FinderTask> {
        poll(
            options,
            (Duration::from_secs(3), Duration::from_secs(300)),
            id.to_string(),
            None,
            || self.get(id),
            FinderTask::is_final,
        )
        .await
    }
}
