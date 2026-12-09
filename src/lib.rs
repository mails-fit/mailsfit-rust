//! Official Rust client for the [mails.fit](https://mails.fit) API.
//!
//! Verify single addresses, batches and whole lists, watch blocklists, run
//! inbox placement tests, enrich domains, find addresses and check webhook
//! signatures. The client is async (Tokio + reqwest with rustls); enable the
//! `blocking` feature for a synchronous wrapper in [`blocking`].
//!
//! ```no_run
//! # async fn run() -> mailsfit::Result<()> {
//! let client = mailsfit::Client::from_env()?; // reads MAILSFIT_API_KEY
//! let v = client.verify("jane@example.com", &Default::default()).await?;
//! println!("{:?} {:?} {:?}", v.status, v.reason, v.score);
//!
//! let list = client
//!     .lists()
//!     .create(&mailsfit::CreateListParams {
//!         emails: vec!["a@example.com".into(), "b@example.com".into()],
//!         name: Some("Q4 leads".into()),
//!         ..Default::default()
//!     })
//!     .await?;
//! let list = client.lists().wait_until_done(&list.id, &Default::default()).await?;
//! let csv = client.lists().download(&list.id, Some("deliverable")).await?;
//! # let _ = csv; Ok(()) }
//! ```
//!
//! Errors are [`Error`] variants per HTTP status; see the README and
//! <https://mails.fit/docs> for the API guides.
#![cfg_attr(docsrs, feature(doc_cfg))]

mod client;
mod error;
mod models;
mod multipart;
mod poll;
mod resources;
mod webhook;

#[cfg(feature = "blocking")]
#[cfg_attr(docsrs, doc(cfg(feature = "blocking")))]
pub mod blocking;

pub use client::{Client, ClientBuilder, DEFAULT_BASE_URL, ENV_API_KEY, VERSION};
pub use error::{ApiError, Error, Result};
pub use models::*;
pub use poll::WaitOptions;
pub use resources::{
    BatchOptions, ByteStream, FinderTasks, Hooks, Lists, Monitors, PlacementTests, Tools, VerifyOptions,
};
pub use webhook::{
    verify_webhook_signature, verify_webhook_signature_at, WebhookError, HEADER_EVENT, HEADER_SIGNATURE,
    HEADER_TIMESTAMP, WEBHOOK_TOLERANCE,
};
