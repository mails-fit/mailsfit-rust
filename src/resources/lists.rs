use std::time::Duration;

use bytes::Bytes;
use reqwest::Method;

use super::require;
use crate::client::{Client, Req};
use crate::error::{invalid, Result};
use crate::models::{CreateListParams, List, ListMonitor, ListSummary, UploadListParams};
use crate::poll::{poll, WaitOptions};

/// Bulk list verification. Get it from [`Client::lists`].
#[derive(Debug, Clone, Copy)]
pub struct Lists<'a> {
    pub(crate) client: &'a Client,
}

/// A results CSV read chunk by chunk, from [`Lists::download_stream`].
#[derive(Debug)]
pub struct ByteStream {
    resp: reqwest::Response,
}

impl ByteStream {
    /// The next chunk, or `None` at the end.
    pub async fn next_chunk(&mut self) -> Result<Option<Bytes>> {
        Ok(self.resp.chunk().await?)
    }
}

impl Lists<'_> {
    /// Starts verifying addresses sent as JSON.
    pub async fn create(&self, params: &CreateListParams) -> Result<List> {
        if params.emails.is_empty() {
            return Err(invalid("emails must not be empty"));
        }
        let mut req = Req::new(Method::POST, &["v1", "lists"]).json(params)?;
        req.idempotency_key = Some(super::idempotency_key(&params.idempotency_key));
        self.client.json(req).await
    }

    /// Starts verifying a CSV or XLSX file. The file is held in memory (the
    /// API caps files at 50 MB) so a retry can resend it.
    pub async fn upload(&self, params: &UploadListParams) -> Result<List> {
        if params.file.is_empty() {
            return Err(invalid("file must not be empty"));
        }
        let file_name = if params.file_name.is_empty() {
            "list.csv"
        } else {
            &params.file_name
        };
        let fields: Vec<(&str, &str)> = [
            ("name", &params.name),
            ("email_column", &params.email_column),
            ("webhook_url", &params.webhook_url),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.as_deref().map(|v| (k, v)))
        .collect();
        let (body, content_type) = crate::multipart::encode(file_name, &params.file, &fields);
        let mut req = Req::new(Method::POST, &["v1", "lists"]);
        req.body = Some((body.into(), content_type));
        req.idempotency_key = Some(super::idempotency_key(&params.idempotency_key));
        self.client.json(req).await
    }

    /// Your 100 most recent lists.
    pub async fn list(&self) -> Result<Vec<ListSummary>> {
        #[derive(serde::Deserialize)]
        struct Out {
            #[serde(default)]
            lists: Vec<ListSummary>,
        }
        let out: Out = self.client.json(Req::get(&["v1", "lists"])).await?;
        Ok(out.lists)
    }

    /// A list and its progress.
    pub async fn get(&self, id: &str) -> Result<List> {
        require(id, "list id")?;
        self.client.json(Req::get(&["v1", "lists", id])).await
    }

    fn download_req(id: &str, filter: Option<&str>) -> Result<Req> {
        require(id, "list id")?;
        let mut req = Req::get(&["v1", "lists", id, "download"]);
        if let Some(f) = filter.filter(|f| !f.is_empty()) {
            req.query.push(("filter", f.to_owned()));
        }
        Ok(req)
    }

    /// The results CSV in memory. `filter` is `all` (default) or a comma list of
    /// `deliverable`, `risky`, `undeliverable`, `unknown`. For big lists prefer
    /// [`Lists::download_stream`].
    pub async fn download(&self, id: &str, filter: Option<&str>) -> Result<Bytes> {
        self.client.bytes(Self::download_req(id, filter)?).await
    }

    /// The results CSV as a stream. The client timeout covers only the wait for headers.
    pub async fn download_stream(&self, id: &str, filter: Option<&str>) -> Result<ByteStream> {
        let resp = self.client.send(&Self::download_req(id, filter)?).await?;
        Ok(ByteStream { resp })
    }

    /// Polls [`Lists::get`] until the list is done or failed (default every 5 s for up to 6 h).
    pub async fn wait_until_done(&self, id: &str, options: &WaitOptions) -> Result<List> {
        require(id, "list id")?;
        poll(
            options,
            (Duration::from_secs(5), Duration::from_secs(6 * 3600)),
            id.to_owned(),
            None,
            || self.get(id),
            List::is_final,
        )
        .await
    }

    /// Monitoring state and run history.
    pub async fn get_monitor(&self, id: &str) -> Result<ListMonitor> {
        require(id, "list id")?;
        self.client.json(Req::get(&["v1", "lists", id, "monitor"])).await
    }

    /// Re-verifies a finished list every 7 or 30 days.
    pub async fn set_monitor(&self, id: &str, interval_days: u32) -> Result<ListMonitor> {
        require(id, "list id")?;
        if interval_days != 7 && interval_days != 30 {
            return Err(invalid("interval must be 7 or 30 days"));
        }
        let req = Req::new(Method::PUT, &["v1", "lists", id, "monitor"])
            .json(&serde_json::json!({ "interval_days": interval_days }))?;
        self.client.json(req).await
    }

    /// Stops monitoring the list.
    pub async fn delete_monitor(&self, id: &str) -> Result<()> {
        require(id, "list id")?;
        self.client
            .empty(Req::new(Method::DELETE, &["v1", "lists", id, "monitor"]))
            .await
    }
}
