//! Request and response types mirroring <https://mails.fit/v1/openapi.json>.
//!
//! Unknown fields are ignored and missing ones take defaults, so newer API
//! versions keep decoding. Timestamps are the RFC 3339 strings the API sends.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Whether a verification has finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum VerificationState {
    /// Still checking; poll it.
    #[default]
    Pending,
    /// Final.
    Done,
    /// A state this SDK version does not know.
    #[serde(other)]
    Other,
}

/// Result of checking one address.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Verification {
    /// Verification id, for [`crate::Client::get_verification`].
    pub id: i64,
    /// Done or pending.
    pub state: VerificationState,
    /// The address checked.
    pub email: Option<String>,
    /// `deliverable`, `risky`, `undeliverable` or `unknown`.
    pub status: Option<String>,
    /// Detailed cause, e.g. `accepted`, `user_unknown`, `catch_all`.
    pub reason: Option<String>,
    /// 0-100.
    pub score: Option<u8>,
    /// Typo fix, e.g. `jane@gmail.com` for `jane@gmial.com`.
    pub suggestion: Option<String>,
    /// Same value as `suggestion`.
    pub did_you_mean: Option<String>,
    /// Disposable provider.
    pub disposable: Option<bool>,
    /// Free mailbox provider.
    pub free: Option<bool>,
    /// Role address such as info@.
    pub role: Option<bool>,
    /// Domain accepts any address.
    pub catch_all: Option<bool>,
    /// Domain publishes MX hosts; `None` when DNS was not read.
    pub mx_found: Option<bool>,
    /// `google`, `microsoft`, `yahoo`, `mimecast` or `other`.
    pub mx_group: Option<String>,
    /// Same value as `mx_group`.
    pub smtp_provider: Option<String>,
    /// MX host that answered.
    pub mx_host: Option<String>,
    /// SMTP reply code.
    pub smtp_code: Option<u16>,
    /// `typo_domain`, `listed_domain`, `trap_local_part`: a risk signal, never a verdict.
    pub spam_trap_risk: Vec<String>,
}

impl Verification {
    /// Whether the result is final.
    pub fn is_done(&self) -> bool {
        self.state == VerificationState::Done
    }
}

/// Why a batch item was refused (and not charged).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct ItemError {
    /// Machine-readable code.
    pub code: String,
    /// Explanation.
    pub message: String,
}

/// One entry of a batch answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum BatchItem {
    /// The address was refused and not charged.
    Failed {
        /// The address as sent.
        email: String,
        /// Why it was refused.
        error: ItemError,
    },
    /// A verification, possibly still pending.
    Verification(Verification),
}

/// Answer of [`crate::Client::verify_batch`], one item per address in order.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct BatchResult {
    /// Items in request order.
    pub results: Vec<BatchItem>,
    /// Items still checking.
    pub pending: u32,
}

/// Credit balance.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Credits {
    /// Credits left.
    pub balance: i64,
}

/// Processing state of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ListStatus {
    /// Reading the upload.
    #[default]
    Ingesting,
    /// Verifying.
    Processing,
    /// Waiting for credits.
    Paused,
    /// Finished.
    Done,
    /// Could not be processed.
    Failed,
    /// A status this SDK version does not know.
    #[serde(other)]
    Other,
}

/// Address counts per outcome.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct Progress {
    pub pending: u64,
    pub queued: u64,
    pub deliverable: u64,
    pub risky: u64,
    pub undeliverable: u64,
    pub unknown: u64,
}

/// A list as returned by [`crate::Lists::list`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct ListSummary {
    /// Opaque 8-character list code.
    pub id: String,
    /// Name given on upload.
    pub name: String,
    /// Processing state.
    pub status: ListStatus,
    /// Rows in the upload.
    pub rows: u64,
    /// Distinct addresses.
    pub unique_emails: u64,
    /// Creation time.
    pub created_at: String,
    /// Finish time.
    pub finished_at: Option<String>,
}

/// A list and its progress.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct List {
    /// Opaque 8-character list code.
    pub id: String,
    /// Name given on upload.
    pub name: String,
    /// Processing state.
    pub status: ListStatus,
    /// Why the list is paused.
    pub pause_reason: Option<String>,
    /// Why the list failed.
    pub error: Option<String>,
    /// Rows in the upload.
    pub rows: u64,
    /// Distinct addresses.
    pub unique_emails: u64,
    /// Counts per outcome.
    pub progress: Progress,
    /// Seconds left; `None` while estimating.
    pub eta_seconds: Option<u64>,
    /// Creation time.
    pub created_at: String,
    /// Finish time.
    pub finished_at: Option<String>,
}

impl List {
    /// Whether the list is done or failed.
    pub fn is_final(&self) -> bool {
        matches!(self.status, ListStatus::Done | ListStatus::Failed)
    }
}

/// One re-verification run of a monitored list.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct ListMonitorRun {
    pub id: i64,
    pub checked: u64,
    pub reused: u64,
    pub probed: u64,
    pub changed: u64,
    pub newly_undeliverable: u64,
    pub unpaid: u64,
    /// `running`, `done` or `skipped`.
    pub status: String,
    pub note: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

/// Monitoring state of a list. `monitor` is untyped in the API schema (and
/// null when unmonitored), so it stays a JSON value.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct ListMonitor {
    /// Monitor settings, or `Value::Null`.
    pub monitor: Value,
    /// Run history (empty in the answer to `set_monitor`).
    pub runs: Vec<ListMonitorRun>,
}

/// REST hook events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HookEvent {
    /// A list finished.
    #[serde(rename = "list.completed")]
    ListCompleted,
    /// A `/v1/verify` request finished.
    #[serde(rename = "verify.completed")]
    VerifyCompleted,
    /// A monitored list changed on re-verification.
    #[serde(rename = "list.monitor_changed")]
    ListMonitorChanged,
    /// A blacklist monitor found a listing or delisting.
    #[serde(rename = "monitor.changed")]
    MonitorChanged,
}

/// A REST hook subscription.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Hook {
    /// Id for [`crate::Hooks::unsubscribe`].
    pub id: i64,
    /// Event name.
    pub event: String,
    /// Delivery URL.
    pub target_url: String,
}

/// A blocklist entry.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Listing {
    /// Blocklist zone.
    pub zone: String,
    /// IP or domain the list answered for.
    pub subject: String,
    /// Delisting page.
    pub delist: Option<String>,
}

/// An IP or domain watched on public blocklists.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct BlacklistMonitor {
    /// Monitor id.
    pub id: i64,
    /// `ip` or `domain`.
    pub kind: String,
    /// The IP or domain.
    pub target: String,
    /// Current listings.
    pub listed: Vec<Listing>,
    /// Last check time.
    pub last_checked_at: Option<String>,
    /// Next check time.
    pub next_check_at: String,
    /// Creation time.
    pub created_at: String,
    /// Only verified monitors are checked.
    pub verified: bool,
    /// TXT record (`mailsfit-verify=<token>`) to publish while unverified.
    pub verify_record: Option<String>,
}

/// Answer of [`crate::Monitors::list`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct MonitorList {
    /// Your monitors.
    pub data: Vec<BlacklistMonitor>,
    /// Plan cap.
    pub limit: u32,
    /// Hours between checks.
    pub interval_hours: u32,
}

/// One check run of a monitor.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct MonitorCheck {
    pub checked_at: String,
    pub listed: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Blocklists that did not answer.
    pub unanswered: u32,
}

/// A monitor with its last 50 checks.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct MonitorDetail {
    /// The monitor.
    pub monitor: BlacklistMonitor,
    /// Newest checks.
    pub checks: Vec<MonitorCheck>,
}

/// What [`crate::Client::enrich`] looks up.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EnrichParams {
    /// Domain to enrich.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Adds a Gravatar lookup (Gravatar receives its SHA-256 hash).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

/// Untrusted text read from the domain's home page; escape before rendering.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct Company {
    pub name: Option<String>,
    pub description: Option<String>,
    pub logo: Option<String>,
    pub favicon: Option<String>,
    /// `[network, url]` pairs.
    pub socials: Vec<Vec<String>>,
}

/// Mail DNS summary.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct MailSetup {
    pub mx_hosts: Vec<String>,
    pub provider: Option<String>,
    /// `ok`, `warning`, `error` or `missing`.
    pub spf: String,
    pub dmarc: String,
    pub dkim_selectors: Vec<String>,
}

/// Gravatar presence of an address.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct Gravatar {
    pub email: String,
    pub exists: Option<bool>,
    pub url: Option<String>,
}

/// Public data about a domain.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct Enrichment {
    pub domain: String,
    pub website: Option<String>,
    pub website_error: Option<String>,
    pub company: Company,
    pub mail: MailSetup,
    pub free_provider: bool,
    pub disposable: bool,
    pub fetched_at: String,
    pub cached: bool,
    pub gravatar: Option<Gravatar>,
    /// False when the call was refunded.
    pub charged: bool,
}

/// One seed mailbox of a placement test.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct PlacementSeed {
    pub name: String,
    pub provider: String,
    pub address: String,
    /// `inbox`, `promotions`, `updates`, `spam`, `missing`, `error` or `None`.
    pub folder: Option<String>,
    pub spf: Option<String>,
    pub dkim: Option<String>,
    pub dmarc: Option<String>,
    pub found_at: Option<String>,
}

/// An inbox placement test.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct PlacementTest {
    pub id: i64,
    /// Put it in the subject or body of the message sent to every seed.
    pub token: String,
    /// `waiting` or `done`.
    pub status: String,
    /// Inbox 100, Gmail tab 75, spam or missing 0.
    pub score: Option<u8>,
    pub created_at: String,
    pub expires_at: String,
    pub seeds: Vec<PlacementSeed>,
    pub sent_at: Option<String>,
}

/// Answer of a public tool; `result` differs per tool and is untyped in the API schema.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct ToolResult {
    /// Tool slug.
    pub tool: String,
    /// Tool-specific result.
    pub result: Value,
}

/// One spam-trap risk indicator.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct SpamTrapSignal {
    pub code: String,
    pub risk: String,
    pub detail: String,
}

/// Spam-trap checker findings: a risk indicator, never a verdict.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct SpamTrapReport {
    /// `none`, `low`, `medium` or `high`.
    pub risk: String,
    pub signals: Vec<SpamTrapSignal>,
    pub registered: Option<String>,
    pub registered_days: Option<i64>,
    pub ns: Vec<String>,
    pub mx: Vec<String>,
}

/// Answer of [`crate::Tools::spam_trap_checker`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct SpamTrapResult {
    pub tool: String,
    pub result: SpamTrapReport,
}

/// A queued finder run or task.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct RunRef {
    /// Run or task id.
    pub id: i64,
    /// Path to poll.
    pub status_url: String,
}

/// The person [`crate::Tools::email_finder`] looks for. Set `domain` or `company`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct EmailFinderParams {
    /// Given name.
    pub first_name: String,
    /// Family name.
    pub last_name: String,
    /// Company domain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Company name, looked up when no domain is sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
}

/// A person lookup for [`crate::FinderTasks::create`]. Set `domain` or `company`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct FinderTaskParams {
    /// Given name.
    pub first_name: String,
    /// Family name.
    pub last_name: String,
    /// Company name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    /// Company domain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Job title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// https page where the person was seen (max 512 characters).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
}

/// State of a person lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
#[allow(missing_docs)]
pub enum FinderTaskStatus {
    #[default]
    Queued,
    Running,
    Done,
    Failed,
    /// A status this SDK version does not know.
    #[serde(other)]
    Other,
}

/// One candidate address.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct FinderResult {
    pub email: String,
    /// A verdict, `pending`, or `known`.
    pub status: String,
    pub score: u8,
    /// `pattern`, `search`, `github`, `site` or `extension`.
    pub source: String,
    pub source_url: Option<String>,
}

/// A queued person lookup and its results.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct FinderTask {
    /// Task id.
    pub id: i64,
    /// Queue state.
    pub status: FinderTaskStatus,
    /// Company domain (resolved from the name when none was sent).
    pub domain: Option<String>,
    /// Why the task failed.
    pub error: Option<String>,
    /// Candidates found.
    pub results: Vec<FinderResult>,
}

impl FinderTask {
    /// Whether the task is done or failed.
    pub fn is_final(&self) -> bool {
        matches!(self.status, FinderTaskStatus::Done | FinderTaskStatus::Failed)
    }
}

/// Addresses for [`crate::Lists::create`] (JSON bodies up to 5 MB; use upload for bigger lists).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct CreateListParams {
    /// Addresses to verify.
    pub emails: Vec<String>,
    /// List name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Receives `list.completed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webhook_url: Option<String>,
    /// Sent as `Idempotency-Key`; a random key is used when `None`.
    #[serde(skip)]
    pub idempotency_key: Option<String>,
}

/// A CSV or XLSX file for [`crate::Lists::upload`] (up to 50 MB, 1,000,000 rows).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UploadListParams {
    /// File contents.
    pub file: bytes::Bytes,
    /// File name, e.g. `leads.csv`.
    pub file_name: String,
    /// List name.
    pub name: Option<String>,
    /// Header name or 0-based index of the address column.
    pub email_column: Option<String>,
    /// Receives `list.completed`.
    pub webhook_url: Option<String>,
    /// Sent as `Idempotency-Key`; a random key is used when `None`.
    pub idempotency_key: Option<String>,
}
