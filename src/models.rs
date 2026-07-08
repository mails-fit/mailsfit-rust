//! Typed response models for the EmailZeno SDK.
//!
//! All models are tolerant of unknown/missing fields (forward-compat, and to
//! absorb the reduced test-mode response shapes described in
//! `sdks/CONTRACT.md` §11). Every field beyond a model's minimal core is
//! `Option<>` so a response from an `ec_test_` key deserializes cleanly.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

/// A single verification signal (from [`VerifyResult::signals`]).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Signal {
    pub key: Option<String>,
    pub label: Option<String>,
    pub kind: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
}

/// Result of a single-email verification.
///
/// Exposes both the EmailZeno v1 field set and the Emailable-compatible
/// alias fields (additive). Fields beyond the test-mode reduced core
/// (`email, status, flags, smtp_code, smtp_message, mx_host, duration_ms,
/// test_mode, credit_charged, credit_skip_reason`) are `Option<>` so a
/// response from an `ec_test_` key deserializes cleanly (CONTRACT §11).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct VerifyResult {
    // v1 core
    pub email: Option<String>,
    pub status: Option<String>,
    #[serde(default)]
    pub flags: Vec<String>,
    pub smtp_code: Option<i64>,
    pub smtp_message: Option<String>,
    pub mx_host: Option<String>,
    pub duration_ms: Option<i64>,
    pub quality_score: Option<f64>,
    pub quality_band: Option<String>,
    pub mx_provider: Option<String>,
    pub is_free_mailbox: Option<bool>,
    #[serde(default)]
    pub signals: Vec<Signal>,
    pub credit_charged: Option<f64>,
    pub credit_skip_reason: Option<String>,

    // Emailable-compat aliases (additive)
    pub state: Option<String>,
    pub reason: Option<String>,
    pub score: Option<f64>,
    pub free: Option<bool>,
    pub role: Option<bool>,
    pub disposable: Option<bool>,
    pub accept_all: Option<bool>,
    pub mailbox_full: Option<bool>,
    pub smtp_provider: Option<String>,
    pub did_you_mean: Option<String>,
    pub domain: Option<String>,
    pub user: Option<String>,
    pub mx_record: Option<String>,
    pub duration: Option<f64>,

    /// Present (`true`) when the response came from an `ec_test_` key.
    pub test_mode: Option<bool>,
}

impl VerifyResult {
    /// True when `state == "deliverable"`.
    pub fn is_deliverable(&self) -> bool {
        self.state.as_deref() == Some("deliverable")
    }

    /// True when `state == "risky"`.
    pub fn is_risky(&self) -> bool {
        self.state.as_deref() == Some("risky")
    }

    /// True when `status == "valid"`.
    pub fn is_valid(&self) -> bool {
        self.status.as_deref() == Some("valid")
    }
}

/// Handle returned by `verify_bulk` (HTTP 202, live mode).
///
/// In test mode, `verify_bulk` returns HTTP 200 with inlined `results`
/// instead of a job handle (CONTRACT §11). This model accommodates both
/// shapes: `results` is populated only in the test-mode case, and
/// `job_id`/`id` are `None` in that case. Check [`BulkJob::is_test_mode`]
/// to discriminate.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct BulkJob {
    pub job_id: Option<i64>,
    /// String alias of `job_id`. Populated from `job_id` when the server
    /// omits an explicit `id` field.
    #[serde(default)]
    pub id: Option<String>,
    pub email_count: Option<i64>,
    pub status: Option<String>,
    pub message: Option<String>,
    pub credits_used: Option<f64>,

    // Test-mode-only fields (CONTRACT §11)
    pub test_mode: Option<bool>,
    #[serde(default)]
    pub results: Vec<VerifyResult>,
}

impl BulkJob {
    /// True when this handle came from an `ec_test_` key's inlined response.
    pub fn is_test_mode(&self) -> bool {
        self.test_mode.unwrap_or(false)
    }
}

/// Job status enveloped as `{"job": {...}}` — already unwrapped by the client.
pub const NON_TERMINAL_STATUSES: &[&str] = &["queued", "pending", "processing"];
pub const TERMINAL_STATUSES: &[&str] = &["completed", "failed", "cancelled"];

/// Job status from `get_job(id)` — the `jobResource` shape.
///
/// The raw API response is enveloped as `{"job": {...}}`; the client
/// unwraps the `job` key before returning this type.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct JobStatus {
    #[serde(deserialize_with = "deserialize_flexible_id", default)]
    pub id: Option<String>,
    pub status: Option<String>,
    pub total_emails: Option<i64>,
    pub processed_emails: Option<i64>,
    pub progress_pct: Option<f64>,
    pub summary: Option<Value>,
    pub queued_at: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub duration_seconds: Option<f64>,
    pub credits_consumed: Option<f64>,
    pub error_message: Option<String>,
    pub created_at: Option<String>,
    pub file_upload: Option<Value>,
}

impl JobStatus {
    /// True when `status` is one of `{completed, failed, cancelled}`.
    pub fn is_terminal(&self) -> bool {
        self.status
            .as_deref()
            .is_some_and(|s| TERMINAL_STATUSES.contains(&s))
    }
}

/// Envelope wrapping [`JobStatus`] under a `job` key, as returned by `getJob`.
#[derive(Debug, Clone, Deserialize)]
pub struct JobStatusEnvelope {
    pub job: JobStatus,
}

fn deserialize_flexible_id<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value: Option<Value> = Option::deserialize(deserializer)?;
    Ok(value.and_then(|v| match v {
        Value::String(s) => Some(s),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }))
}

/// Per-email row from `get_job_results` — same field vocabulary as [`VerifyResult`].
pub type JobResultRow = VerifyResult;

/// Generic paginated list envelope (Laravel-style `data` + `meta`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Page<T> {
    #[serde(default)]
    pub data: Vec<T>,
    pub meta: Option<PageMeta>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PageMeta {
    pub current_page: Option<i64>,
    pub per_page: Option<i64>,
    pub total: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DailyQuota {
    pub limit: Option<i64>,
    pub used: Option<i64>,
    pub remaining: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Plan {
    pub name: Option<String>,
    pub code: Option<String>,
    pub billing_period: Option<String>,
}

/// Account usage from `get_usage()` — credits + plan + daily quota.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Usage {
    pub credits_balance: Option<f64>,
    pub plan: Option<Plan>,
    pub daily_quota: Option<DailyQuota>,
}

/// `{ ok, account_email, account_name, credits_balance, api_key_label, api_key_is_public }`
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PingResult {
    pub ok: Option<bool>,
    pub account_email: Option<String>,
    pub account_name: Option<String>,
    pub credits_balance: Option<f64>,
    pub api_key_label: Option<String>,
    pub api_key_is_public: Option<bool>,
}

/// One day's worth of the `get_usage_series` response.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct UsageSeriesPoint {
    #[serde(flatten)]
    pub fields: HashMap<String, Value>,
}

// -- Autoresponders -----------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AutoresponderConnection {
    #[serde(flatten)]
    pub fields: HashMap<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AutoresponderList {
    #[serde(flatten)]
    pub fields: HashMap<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AutoresponderPush {
    #[serde(flatten)]
    pub fields: HashMap<String, Value>,
}
