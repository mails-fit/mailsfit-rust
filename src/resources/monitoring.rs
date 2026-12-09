use reqwest::Method;
use serde::Deserialize;

use crate::client::{Client, Req};
use crate::error::{invalid, Result};
use crate::models::{BlacklistMonitor, Hook, HookEvent, MonitorDetail, MonitorList, PlacementTest};

/// REST hooks for Zapier, Make and your own code. Get it from [`Client::hooks`].
#[derive(Debug, Clone, Copy)]
pub struct Hooks<'a> {
    pub(crate) client: &'a Client,
}

impl Hooks<'_> {
    /// Sends `event` deliveries to `target_url` (a public https URL).
    pub async fn subscribe(&self, target_url: &str, event: HookEvent) -> Result<Hook> {
        if target_url.is_empty() || target_url.len() > 2000 {
            return Err(invalid("target URL must be 1 to 2000 characters"));
        }
        let body = serde_json::json!({ "target_url": target_url, "event": event });
        self.client
            .json(Req::new(Method::POST, &["v1", "hooks"]).json(&body)?)
            .await
    }

    /// Deletes a REST hook.
    pub async fn unsubscribe(&self, id: i64) -> Result<()> {
        self.client
            .empty(Req::new(Method::DELETE, &["v1", "hooks", &id.to_string()]))
            .await
    }
}

/// Blacklist monitors. Get it from [`Client::monitors`].
#[derive(Debug, Clone, Copy)]
pub struct Monitors<'a> {
    pub(crate) client: &'a Client,
}

impl Monitors<'_> {
    /// Your monitors, the plan cap and the check interval.
    pub async fn list(&self) -> Result<MonitorList> {
        self.client.json(Req::get(&["v1", "monitors"])).await
    }

    /// Monitors a public IP address or domain.
    pub async fn create(&self, target: &str) -> Result<BlacklistMonitor> {
        super::require(target, "target")?;
        let body = serde_json::json!({ "target": target });
        self.client
            .json(Req::new(Method::POST, &["v1", "monitors"]).json(&body)?)
            .await
    }

    /// A monitor and its last 50 checks.
    pub async fn get(&self, id: i64) -> Result<MonitorDetail> {
        self.client.json(Req::get(&["v1", "monitors", &id.to_string()])).await
    }

    /// Stops monitoring.
    pub async fn delete(&self, id: i64) -> Result<()> {
        self.client
            .empty(Req::new(Method::DELETE, &["v1", "monitors", &id.to_string()]))
            .await
    }

    /// Checks the domain's TXT record (`verify_record`) to prove ownership.
    pub async fn verify(&self, id: i64) -> Result<BlacklistMonitor> {
        self.client
            .json(Req::new(Method::POST, &["v1", "monitors", &id.to_string(), "verify"]))
            .await
    }
}

/// Inbox placement tests. Get it from [`Client::placement_tests`].
#[derive(Debug, Clone, Copy)]
pub struct PlacementTests<'a> {
    pub(crate) client: &'a Client,
}

impl PlacementTests<'_> {
    /// Your placement tests.
    pub async fn list(&self) -> Result<Vec<PlacementTest>> {
        #[derive(Deserialize)]
        struct Out {
            #[serde(default)]
            data: Vec<PlacementTest>,
        }
        let out: Out = self.client.json(Req::get(&["v1", "placement-tests"])).await?;
        Ok(out.data)
    }

    /// Starts a test. Send your message with its token to every seed, then call [`Self::mark_sent`].
    pub async fn create(&self) -> Result<PlacementTest> {
        self.client
            .json(Req::new(Method::POST, &["v1", "placement-tests"]))
            .await
    }

    /// A test report.
    pub async fn get(&self, id: i64) -> Result<PlacementTest> {
        self.client
            .json(Req::get(&["v1", "placement-tests", &id.to_string()]))
            .await
    }

    /// Confirms the message was sent; starts the 30-minute search window. Idempotent.
    pub async fn mark_sent(&self, id: i64) -> Result<PlacementTest> {
        self.client
            .json(Req::new(
                Method::POST,
                &["v1", "placement-tests", &id.to_string(), "sent"],
            ))
            .await
    }
}
