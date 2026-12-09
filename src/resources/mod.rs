//! API calls, grouped like the API: verification on [`Client`], the rest on resource handles.

mod lists;
mod monitoring;
mod tools;

use std::time::Duration;

use reqwest::Method;
use serde::Serialize;

pub use lists::{ByteStream, Lists};
pub use monitoring::{Hooks, Monitors, PlacementTests};
pub use tools::{FinderTasks, Tools};

use crate::client::{Client, Req};
use crate::error::{invalid, Result};
use crate::models::{BatchResult, Credits, EnrichParams, Enrichment, Verification};
use crate::poll::{poll, WaitOptions};

/// Options for [`Client::verify`] and [`Client::verify_no_wait`].
#[derive(Debug, Clone, Default)]
pub struct VerifyOptions {
    /// Seconds (0-25) the server waits for the probe before answering pending; `None` = 25.
    pub wait: Option<u8>,
    /// Makes retries charge once (max 200 characters). When `None` a random
    /// key is generated per call and reused across that call's retries.
    pub idempotency_key: Option<String>,
    /// How [`Client::verify`] polls a pending result (default every 2 s for 2 min).
    pub poll: WaitOptions,
}

/// Options for [`Client::verify_batch`].
#[derive(Debug, Clone, Default)]
pub struct BatchOptions {
    /// Seconds (0-25) the server waits for all items.
    pub wait: Option<u8>,
    /// Key `K` makes item `i` use `K:i`, so retries charge only new items
    /// (max 190 characters). When `None` a random key is generated per call.
    pub idempotency_key: Option<String>,
}

#[derive(Serialize)]
struct VerifyBody<'a, T: ?Sized + Serialize> {
    #[serde(flatten)]
    target: &'a T,
    #[serde(skip_serializing_if = "Option::is_none")]
    wait: Option<u8>,
}

fn check_wait(wait: Option<u8>) -> Result<()> {
    match wait {
        Some(w) if w > 25 => Err(invalid("wait must be 0 to 25 seconds")),
        _ => Ok(()),
    }
}

fn check_key(key: &Option<String>, max: usize) -> Result<()> {
    match key {
        Some(k) if k.len() > max => Err(invalid(format!("idempotency key must be at most {max} characters"))),
        _ => Ok(()),
    }
}

/// The caller's key, or a fresh random UUID for this logical call.
pub(crate) fn idempotency_key(given: &Option<String>) -> String {
    given.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
}

pub(crate) fn require(value: &str, what: &str) -> Result<()> {
    if value.is_empty() {
        return Err(invalid(format!("{what} is required")));
    }
    Ok(())
}

impl Client {
    /// Checks one address; if the server answers pending, polls
    /// [`Client::get_verification`] until final or [`crate::Error::WaitTimeout`].
    pub async fn verify(&self, email: &str, options: &VerifyOptions) -> Result<Verification> {
        let first = self.verify_no_wait(email, options).await?;
        let id = first.id;
        poll(
            &options.poll,
            (Duration::from_secs(2), Duration::from_secs(120)),
            id.to_string(),
            Some(first),
            || self.get_verification(id),
            Verification::is_done,
        )
        .await
    }

    /// Checks one address and returns the answer as is, which may be pending.
    pub async fn verify_no_wait(&self, email: &str, options: &VerifyOptions) -> Result<Verification> {
        if email.is_empty() || email.len() > 254 {
            return Err(invalid("email must be 1 to 254 characters"));
        }
        check_wait(options.wait)?;
        check_key(&options.idempotency_key, 200)?;
        let body = VerifyBody {
            target: &serde_json::json!({ "email": email }),
            wait: options.wait,
        };
        let mut req = Req::new(Method::POST, &["v1", "verify"]).json(&body)?;
        req.idempotency_key = Some(idempotency_key(&options.idempotency_key));
        self.json(req).await
    }

    /// Checks 1 to 100 addresses at once. Poll pending items with [`Client::get_verification`].
    pub async fn verify_batch(&self, emails: &[String], options: &BatchOptions) -> Result<BatchResult> {
        if emails.is_empty() || emails.len() > 100 {
            return Err(invalid("emails must hold 1 to 100 addresses"));
        }
        check_wait(options.wait)?;
        check_key(&options.idempotency_key, 190)?;
        let body = VerifyBody {
            target: &serde_json::json!({ "emails": emails }),
            wait: options.wait,
        };
        let mut req = Req::new(Method::POST, &["v1", "verify", "batch"]).json(&body)?;
        req.idempotency_key = Some(idempotency_key(&options.idempotency_key));
        self.json(req).await
    }

    /// Reads an earlier verification (done or still pending).
    pub async fn get_verification(&self, id: i64) -> Result<Verification> {
        self.json(Req::get(&["v1", "verify", &id.to_string()])).await
    }

    /// The credit balance.
    pub async fn credits(&self) -> Result<Credits> {
        self.json(Req::get(&["v1", "credits"])).await
    }

    /// Public data about a domain (1 credit, refunded when nothing was found).
    pub async fn enrich(&self, params: &EnrichParams) -> Result<Enrichment> {
        if params.domain.as_deref().unwrap_or("").is_empty() && params.email.as_deref().unwrap_or("").is_empty() {
            return Err(invalid("domain or email is required"));
        }
        self.json(Req::new(Method::POST, &["v1", "enrich"]).json(params)?).await
    }

    /// Bulk list verification.
    pub fn lists(&self) -> Lists<'_> {
        Lists { client: self }
    }

    /// REST hook subscriptions.
    pub fn hooks(&self) -> Hooks<'_> {
        Hooks { client: self }
    }

    /// Blacklist monitors.
    pub fn monitors(&self) -> Monitors<'_> {
        Monitors { client: self }
    }

    /// Inbox placement tests.
    pub fn placement_tests(&self) -> PlacementTests<'_> {
        PlacementTests { client: self }
    }

    /// Public tools, email finder and domain search.
    pub fn tools(&self) -> Tools<'_> {
        Tools { client: self }
    }

    /// Queued person lookups.
    pub fn finder_tasks(&self) -> FinderTasks<'_> {
        FinderTasks { client: self }
    }
}
