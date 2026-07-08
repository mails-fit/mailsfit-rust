//! Error taxonomy for the EmailZeno SDK.
//!
//! Every API error maps to an [`Error`] variant. See `sdks/CONTRACT.md` §4
//! for the canonical status-code mapping this module implements.

use std::collections::HashMap;

use serde_json::Value;

/// All errors returned by this crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// HTTP 401 — invalid or missing API key.
    #[error("authentication failed: {message}")]
    Authentication {
        message: String,
        body: Option<Value>,
    },

    /// HTTP 402 — account lacks credits for the request.
    #[error("insufficient credits: {message}")]
    InsufficientCredits {
        message: String,
        required: Option<f64>,
        balance: Option<f64>,
        body: Option<Value>,
    },

    /// HTTP 403 — the API key lacks a required permission.
    #[error("permission denied: {message}")]
    Permission {
        message: String,
        code: Option<String>,
        body: Option<Value>,
    },

    /// HTTP 422 — request failed server-side validation.
    #[error("validation failed: {message}")]
    Validation {
        message: String,
        errors: HashMap<String, Vec<String>>,
        body: Option<Value>,
    },

    /// HTTP 429 — rate limit exceeded.
    #[error("rate limited: {message}")]
    RateLimit {
        message: String,
        retry_after: Option<f64>,
        body: Option<Value>,
    },

    /// HTTP 503/504 — engine/SMTP unavailable, or upstream timeout.
    #[error("service unavailable: {message}")]
    ServiceUnavailable {
        message: String,
        status: u16,
        body: Option<Value>,
    },

    /// The client-configured request timeout elapsed.
    #[error("request timed out: {message}")]
    Timeout { message: String },

    /// Transport/connection failure (DNS, TCP refused, TLS, etc).
    #[error("connection failed: {message}")]
    Connection { message: String },

    /// Any other 4xx/5xx API response not covered above.
    #[error("EmailZeno API error ({status}): {message}")]
    Api {
        status: u16,
        code: Option<String>,
        message: String,
        body: Option<Value>,
    },

    /// A request could not be built (invalid input, e.g. empty email list).
    #[error("invalid request: {0}")]
    InvalidRequest(String),

    /// A job reached a terminal failure state while polled by `wait_for_job`.
    #[error("job {job_id} ended with status {status:?}")]
    JobFailed { job_id: String, status: String },

    /// `wait_for_job` exceeded its timeout before reaching a terminal state.
    #[error(
        "timed out after {timeout_secs}s waiting for job {job_id} (last status: {last_status:?})"
    )]
    WaitTimeout {
        job_id: String,
        timeout_secs: f64,
        last_status: Option<String>,
    },
}

impl Error {
    /// HTTP status code carried by this error, if any.
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Authentication { .. } => Some(401),
            Error::InsufficientCredits { .. } => Some(402),
            Error::Permission { .. } => Some(403),
            Error::Validation { .. } => Some(422),
            Error::RateLimit { .. } => Some(429),
            Error::ServiceUnavailable { status, .. } => Some(*status),
            Error::Api { status, .. } => Some(*status),
            _ => None,
        }
    }
}

pub(crate) fn safe_json(body: &str) -> Option<Value> {
    if body.is_empty() {
        None
    } else {
        serde_json::from_str(body).ok()
    }
}

/// Builds the correct [`Error`] variant from a non-2xx HTTP response body.
pub(crate) fn from_response(status: u16, retry_after: Option<f64>, body_text: &str) -> Error {
    let body = safe_json(body_text);
    let message = body
        .as_ref()
        .and_then(|b| b.get("message").or_else(|| b.get("error")))
        .and_then(|v| v.as_str())
        .unwrap_or("EmailZeno API error")
        .to_string();
    let code = body
        .as_ref()
        .and_then(|b| b.get("code"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    match status {
        401 => Error::Authentication { message, body },
        402 => {
            let required = body
                .as_ref()
                .and_then(|b| b.get("required"))
                .and_then(Value::as_f64);
            let balance = body
                .as_ref()
                .and_then(|b| b.get("balance"))
                .and_then(Value::as_f64);
            Error::InsufficientCredits {
                message,
                required,
                balance,
                body,
            }
        }
        403 => Error::Permission {
            message,
            code,
            body,
        },
        422 => {
            let errors = body
                .as_ref()
                .and_then(|b| b.get("errors"))
                .and_then(|v| v.as_object())
                .map(|obj| {
                    obj.iter()
                        .map(|(k, v)| {
                            let list = v
                                .as_array()
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|item| item.as_str().map(str::to_string))
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default();
                            (k.clone(), list)
                        })
                        .collect::<HashMap<_, _>>()
                })
                .unwrap_or_default();
            Error::Validation {
                message,
                errors,
                body,
            }
        }
        429 => Error::RateLimit {
            message,
            retry_after,
            body,
        },
        503 | 504 => Error::ServiceUnavailable {
            message,
            status,
            body,
        },
        _ => Error::Api {
            status,
            code,
            message,
            body,
        },
    }
}

pub type Result<T> = std::result::Result<T, Error>;
