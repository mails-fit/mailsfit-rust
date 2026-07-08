//! Official Rust client for the [EmailZeno](https://emailzeno.com) real-time
//! SMTP email verification API.
//!
//! Every probe uses `EHLO -> MAIL FROM -> RCPT TO -> QUIT` — no `DATA` is
//! ever sent, so your sender reputation stays clean.
//!
//! ```no_run
//! # async fn run() -> emailzeno::Result<()> {
//! use emailzeno::Client;
//!
//! let client = Client::new("ec_live_...")?;
//! let result = client.verify("someone@example.com", false).await?;
//! println!("{:?} (deliverable: {})", result.status, result.is_deliverable());
//! # Ok(())
//! # }
//! ```
//!
//! See the crate [README](https://github.com/emailzeno/emailzeno-sdks/blob/main/sdks/rust/README.md)
//! for a bulk-verification walkthrough and the full error taxonomy.
//!
//! Enable the `blocking` feature for a synchronous [`blocking::BlockingClient`]
//! that doesn't require a `tokio` executor in the caller.

pub mod autoresponders;
#[cfg(feature = "blocking")]
pub mod blocking;
mod client;
mod error;
pub mod models;

pub use autoresponders::{Autoresponders, PushJobRequest};
pub use client::{Client, ClientBuilder, ListJobsParams, WaitForJobOptions};
pub use error::{Error, Result};
pub use models::{
    AutoresponderConnection, AutoresponderList, AutoresponderPush, BulkJob, DailyQuota,
    JobResultRow, JobStatus, Page, PingResult, Plan, Signal, Usage, VerifyResult,
    NON_TERMINAL_STATUSES, TERMINAL_STATUSES,
};
