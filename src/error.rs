use std::fmt;
use std::time::Duration;

/// Result alias used across the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Details of a non-2xx answer from the API.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ApiError {
    /// HTTP status code.
    pub status: u16,
    /// Machine-readable code, e.g. `insufficient_credits`. `None` for
    /// endpoints that answer `{"error": "message"}`.
    pub code: Option<String>,
    /// Human-readable explanation.
    pub message: String,
    /// The `X-Request-Id` response header, when present.
    pub request_id: Option<String>,
    /// The wait the server asked for on 429/503 (`Retry-After`).
    pub retry_after: Option<Duration>,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.status)?;
        if let Some(code) = &self.code {
            write!(f, " {code}")?;
        }
        write!(f, ": {}", self.message)?;
        if let Some(id) = &self.request_id {
            write!(f, " (request id {id})")?;
        }
        Ok(())
    }
}

/// Everything that can go wrong in a call.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 401: missing or unknown API key.
    #[error("mails.fit authentication failed: {0}")]
    Authentication(ApiError),
    /// 402: not enough credits.
    #[error("mails.fit insufficient credits: {0}")]
    InsufficientCredits(ApiError),
    /// 403: missing scope or unconfirmed email address.
    #[error("mails.fit permission denied: {0}")]
    Permission(ApiError),
    /// 404: no such resource.
    #[error("mails.fit not found: {0}")]
    NotFound(ApiError),
    /// 400 or 422: the request was refused as invalid.
    #[error("mails.fit validation failed: {0}")]
    Validation(ApiError),
    /// 429: rate limited; see [`ApiError::retry_after`].
    #[error("mails.fit rate limited: {0}")]
    RateLimit(ApiError),
    /// Any other non-2xx status.
    #[error("mails.fit API error: {0}")]
    Api(ApiError),
    /// A request attempt exceeded the client timeout.
    #[error("mails.fit request timed out")]
    Timeout,
    /// A wait helper ran out of time before the resource was final.
    #[error("mails.fit: timed out waiting for {id} to finish")]
    WaitTimeout {
        /// Id of the verification, list or task still running.
        id: String,
    },
    /// A parameter was refused before any request was sent.
    #[error("mails.fit invalid argument: {0}")]
    InvalidArgument(String),
    /// Network or protocol failure.
    #[error("mails.fit HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    /// The response body was not the expected JSON.
    #[error("mails.fit response could not be decoded: {0}")]
    Decode(#[from] serde_json::Error),
}

impl Error {
    pub(crate) fn from_api(e: ApiError) -> Self {
        match e.status {
            401 => Self::Authentication(e),
            402 => Self::InsufficientCredits(e),
            403 => Self::Permission(e),
            404 => Self::NotFound(e),
            400 | 422 => Self::Validation(e),
            429 => Self::RateLimit(e),
            _ => Self::Api(e),
        }
    }

    /// The API error details, for any status-based variant.
    pub fn api_error(&self) -> Option<&ApiError> {
        match self {
            Self::Authentication(e)
            | Self::InsufficientCredits(e)
            | Self::Permission(e)
            | Self::NotFound(e)
            | Self::Validation(e)
            | Self::RateLimit(e)
            | Self::Api(e) => Some(e),
            _ => None,
        }
    }

    /// The HTTP status, for any status-based variant.
    pub fn status(&self) -> Option<u16> {
        self.api_error().map(|e| e.status)
    }

    /// The wait the server asked for, when it sent one.
    pub fn retry_after(&self) -> Option<Duration> {
        self.api_error().and_then(|e| e.retry_after)
    }
}

pub(crate) fn invalid(msg: impl Into<String>) -> Error {
    Error::InvalidArgument(msg.into())
}
