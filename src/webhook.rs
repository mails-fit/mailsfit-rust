//! Webhook signature checks.
//!
//! mails.fit signs each delivery with `X-Mailsfit-Signature: sha256=<hex>`, the
//! HMAC-SHA256 of `"{X-Mailsfit-Timestamp}.{raw body}"` keyed with your signing
//! secret (`whsec_...`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// Header carrying the event name.
pub const HEADER_EVENT: &str = "X-Mailsfit-Event";
/// Header carrying the unix-seconds timestamp.
pub const HEADER_TIMESTAMP: &str = "X-Mailsfit-Timestamp";
/// Header carrying `sha256=<hex>`.
pub const HEADER_SIGNATURE: &str = "X-Mailsfit-Signature";
/// Recommended tolerance for the timestamp: 5 minutes.
pub const WEBHOOK_TOLERANCE: Duration = Duration::from_secs(300);

/// Why a delivery was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum WebhookError {
    /// The timestamp is missing, not a number, or outside the tolerance.
    #[error("webhook timestamp missing, invalid or outside the tolerance")]
    Timestamp,
    /// The signature is malformed or does not match.
    #[error("webhook signature mismatch")]
    Signature,
}

/// Checks a delivery against the **raw** request body (verify before parsing).
///
/// `signature` and `timestamp` are the `X-Mailsfit-Signature` and
/// `X-Mailsfit-Timestamp` header values; `tolerance` is the largest accepted
/// clock difference (use [`WEBHOOK_TOLERANCE`]). The comparison is constant-time.
pub fn verify_webhook_signature(
    payload: &[u8],
    signature: &str,
    secret: &str,
    timestamp: &str,
    tolerance: Duration,
) -> Result<(), WebhookError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| WebhookError::Timestamp)?
        .as_secs();
    verify_webhook_signature_at(payload, signature, secret, timestamp, tolerance, now)
}

/// [`verify_webhook_signature`] with an explicit clock (`now` in unix seconds), for tests.
pub fn verify_webhook_signature_at(
    payload: &[u8],
    signature: &str,
    secret: &str,
    timestamp: &str,
    tolerance: Duration,
    now: u64,
) -> Result<(), WebhookError> {
    let sent: u64 = timestamp.parse().map_err(|_| WebhookError::Timestamp)?;
    if now.abs_diff(sent) > tolerance.as_secs() {
        return Err(WebhookError::Timestamp);
    }
    let hex_sig = signature
        .trim()
        .strip_prefix("sha256=")
        .ok_or(WebhookError::Signature)?;
    let expected = decode_hex(hex_sig).ok_or(WebhookError::Signature)?;
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).map_err(|_| WebhookError::Signature)?;
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(payload);
    mac.verify_slice(&expected).map_err(|_| WebhookError::Signature)
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}
