//! Synchronous client (feature `blocking`).
//!
//! Wraps the async [`crate::Client`] with a private Tokio runtime, the same way
//! `reqwest::blocking` does. Do not call it from inside an async runtime.

use std::sync::Arc;

use bytes::Bytes;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::models::*;
use crate::poll::WaitOptions;
use crate::resources::{BatchOptions, VerifyOptions};

/// Blocking mails.fit client. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Client {
    inner: crate::Client,
    rt: Arc<tokio::runtime::Runtime>,
}

/// Generates blocking methods that run the async method of the same name.
macro_rules! blocking_methods {
    ($( $(#[$m:meta])* fn $name:ident(&self $(, $arg:ident : $ty:ty)*) -> $ret:ty; )*) => {
        $(
            $(#[$m])*
            pub fn $name(&self $(, $arg: $ty)*) -> Result<$ret> {
                self.rt().block_on(self.inner().$name($($arg),*))
            }
        )*
    };
}

/// Generates a blocking resource handle wrapping an async one.
macro_rules! blocking_resource {
    ($(#[$doc:meta])* $name:ident => $accessor:ident { $($body:tt)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy)]
        pub struct $name<'a> {
            client: &'a Client,
        }

        impl<'a> $name<'a> {
            fn rt(&self) -> &'a tokio::runtime::Runtime {
                &self.client.rt
            }
            fn inner(&self) -> crate::$name<'a> {
                self.client.inner.$accessor()
            }
            blocking_methods! { $($body)* }
        }
    };
}

impl Client {
    /// Wraps an async client built with [`crate::Client::builder`].
    pub fn from_async(inner: crate::Client) -> Result<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("mailsfit-blocking")
            .enable_all()
            .build()
            .map_err(|e| Error::InvalidArgument(format!("cannot start runtime: {e}")))?;
        Ok(Self {
            inner,
            rt: Arc::new(rt),
        })
    }

    /// A client with the given API key and default settings.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        Self::from_async(crate::Client::new(api_key)?)
    }

    /// A client reading the key from `MAILSFIT_API_KEY`.
    pub fn from_env() -> Result<Self> {
        Self::from_async(crate::Client::from_env()?)
    }

    fn rt(&self) -> &tokio::runtime::Runtime {
        &self.rt
    }

    fn inner(&self) -> &crate::Client {
        &self.inner
    }

    blocking_methods! {
        /// See [`crate::Client::verify`].
        fn verify(&self, email: &str, options: &VerifyOptions) -> Verification;
        /// See [`crate::Client::verify_no_wait`].
        fn verify_no_wait(&self, email: &str, options: &VerifyOptions) -> Verification;
        /// See [`crate::Client::verify_batch`].
        fn verify_batch(&self, emails: &[String], options: &BatchOptions) -> BatchResult;
        /// See [`crate::Client::get_verification`].
        fn get_verification(&self, id: i64) -> Verification;
        /// See [`crate::Client::credits`].
        fn credits(&self) -> Credits;
        /// See [`crate::Client::enrich`].
        fn enrich(&self, params: &EnrichParams) -> Enrichment;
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

blocking_resource! {
    /// Blocking [`crate::Lists`].
    Lists => lists {
        /// See [`crate::Lists::create`].
        fn create(&self, params: &CreateListParams) -> List;
        /// See [`crate::Lists::upload`].
        fn upload(&self, params: &UploadListParams) -> List;
        /// See [`crate::Lists::list`].
        fn list(&self) -> Vec<ListSummary>;
        /// See [`crate::Lists::get`].
        fn get(&self, id: &str) -> List;
        /// See [`crate::Lists::download`].
        fn download(&self, id: &str, filter: Option<&str>) -> Bytes;
        /// See [`crate::Lists::wait_until_done`].
        fn wait_until_done(&self, id: &str, options: &WaitOptions) -> List;
        /// See [`crate::Lists::get_monitor`].
        fn get_monitor(&self, id: &str) -> ListMonitor;
        /// See [`crate::Lists::set_monitor`].
        fn set_monitor(&self, id: &str, interval_days: u32) -> ListMonitor;
        /// See [`crate::Lists::delete_monitor`].
        fn delete_monitor(&self, id: &str) -> ();
    }
}

blocking_resource! {
    /// Blocking [`crate::Hooks`].
    Hooks => hooks {
        /// See [`crate::Hooks::subscribe`].
        fn subscribe(&self, target_url: &str, event: HookEvent) -> Hook;
        /// See [`crate::Hooks::unsubscribe`].
        fn unsubscribe(&self, id: i64) -> ();
    }
}

blocking_resource! {
    /// Blocking [`crate::Monitors`].
    Monitors => monitors {
        /// See [`crate::Monitors::list`].
        fn list(&self) -> MonitorList;
        /// See [`crate::Monitors::create`].
        fn create(&self, target: &str) -> BlacklistMonitor;
        /// See [`crate::Monitors::get`].
        fn get(&self, id: i64) -> MonitorDetail;
        /// See [`crate::Monitors::delete`].
        fn delete(&self, id: i64) -> ();
        /// See [`crate::Monitors::verify`].
        fn verify(&self, id: i64) -> BlacklistMonitor;
    }
}

blocking_resource! {
    /// Blocking [`crate::PlacementTests`].
    PlacementTests => placement_tests {
        /// See [`crate::PlacementTests::list`].
        fn list(&self) -> Vec<PlacementTest>;
        /// See [`crate::PlacementTests::create`].
        fn create(&self) -> PlacementTest;
        /// See [`crate::PlacementTests::get`].
        fn get(&self, id: i64) -> PlacementTest;
        /// See [`crate::PlacementTests::mark_sent`].
        fn mark_sent(&self, id: i64) -> PlacementTest;
    }
}

blocking_resource! {
    /// Blocking [`crate::Tools`].
    Tools => tools {
        /// See [`crate::Tools::run`].
        fn run(&self, slug: &str, q: &str, selector: Option<&str>) -> ToolResult;
        /// See [`crate::Tools::spam_trap_checker`].
        fn spam_trap_checker(&self, q: &str) -> SpamTrapResult;
        /// See [`crate::Tools::email_finder`].
        fn email_finder(&self, params: &EmailFinderParams) -> RunRef;
        /// See [`crate::Tools::domain_search`].
        fn domain_search(&self, domain: &str) -> RunRef;
        /// See [`crate::Tools::get_run`].
        fn get_run(&self, id: i64) -> Value;
    }
}

blocking_resource! {
    /// Blocking [`crate::FinderTasks`].
    FinderTasks => finder_tasks {
        /// See [`crate::FinderTasks::create`].
        fn create(&self, params: &FinderTaskParams) -> RunRef;
        /// See [`crate::FinderTasks::get`].
        fn get(&self, id: i64) -> FinderTask;
        /// See [`crate::FinderTasks::wait_until_done`].
        fn wait_until_done(&self, id: i64, options: &WaitOptions) -> FinderTask;
    }
}
