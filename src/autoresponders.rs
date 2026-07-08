//! `autoresponders.*` namespace (permission-gated: `autoresponders.view` /
//! `autoresponders.push`; needs an OAuth-connected ESP).
//!
//! A key lacking the required permission gets HTTP 403
//! `{code: "missing_permission"}`, mapped to [`crate::Error::Permission`].

use reqwest::Method;
use serde::Serialize;
use serde_json::Value;

use crate::client::Client;
use crate::error::{Error, Result};
use crate::models::{AutoresponderConnection, AutoresponderList, AutoresponderPush, Page};

/// Request body for [`Autoresponders::push_job`].
#[derive(Debug, Clone, Default)]
pub struct PushJobRequest<'a> {
    pub connection_id: &'a str,
    pub list_id: &'a str,
    pub filters: Option<Value>,
    pub tags: Option<Vec<String>>,
}

/// Namespace for `autoresponders.*` methods. Obtain via [`Client::autoresponders`].
pub struct Autoresponders<'a> {
    client: &'a Client,
}

impl<'a> Autoresponders<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self { client }
    }

    pub async fn list_connections(&self) -> Result<Page<AutoresponderConnection>> {
        self.client
            .request_json(
                Method::GET,
                "/v1/autoresponders/connections",
                true,
                self.client.default_timeout_pub(),
                None::<&()>,
                None::<&()>,
            )
            .await
    }

    pub async fn list_lists(&self, connection_id: &str) -> Result<Page<AutoresponderList>> {
        if connection_id.trim().is_empty() {
            return Err(Error::InvalidRequest(
                "connection_id is required".to_string(),
            ));
        }
        let path = format!("/v1/autoresponders/connections/{connection_id}/lists");
        self.client
            .request_json(
                Method::GET,
                &path,
                true,
                self.client.default_timeout_pub(),
                None::<&()>,
                None::<&()>,
            )
            .await
    }

    /// Push job results to a connected ESP list.
    ///
    /// Mutating (writes to a third-party ESP) — never auto-retried, per
    /// CONTRACT §5.
    pub async fn push_job(
        &self,
        job_id: &str,
        request: PushJobRequest<'_>,
    ) -> Result<AutoresponderPush> {
        if job_id.trim().is_empty() {
            return Err(Error::InvalidRequest("job_id is required".to_string()));
        }
        #[derive(Serialize)]
        struct Payload<'a> {
            connection_id: &'a str,
            list_id: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            filters: Option<Value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            tags: Option<Vec<String>>,
        }
        let path = format!("/v1/autoresponders/jobs/{job_id}/push");
        self.client
            .request_json(
                Method::POST,
                &path,
                false,
                self.client.default_timeout_pub(),
                None::<&()>,
                Some(&Payload {
                    connection_id: request.connection_id,
                    list_id: request.list_id,
                    filters: request.filters,
                    tags: request.tags,
                }),
            )
            .await
    }

    pub async fn get_push(&self, push_id: &str) -> Result<AutoresponderPush> {
        if push_id.trim().is_empty() {
            return Err(Error::InvalidRequest("push_id is required".to_string()));
        }
        let path = format!("/v1/autoresponders/pushes/{push_id}");
        self.client
            .request_json(
                Method::GET,
                &path,
                true,
                self.client.default_timeout_pub(),
                None::<&()>,
                None::<&()>,
            )
            .await
    }
}
