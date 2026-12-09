//! Webhook signature vectors.
use std::time::Duration;

use mailsfit::{verify_webhook_signature, verify_webhook_signature_at, WebhookError, WEBHOOK_TOLERANCE};

// Computed independently: printf '%s' "$TS.$BODY" | openssl dgst -sha256 -hmac "$SECRET"
const SECRET: &str = "whsec_0123456789abcdef0123456789abcdef0123456789abcdef";
const TS: &str = "1765300000";
const NOW: u64 = 1_765_300_000;
const BODY: &[u8] = br#"{"event":"list.completed","list_id":"k3v9q2mx","status":"done"}"#;
const SIG: &str = "sha256=eb8461ba2a3b9b058d1fab7dbcef5bc498e0aa289bdfb06598678f8035a3d82d";

#[test]
fn accepts_known_vectors() {
    assert_eq!(
        verify_webhook_signature_at(BODY, SIG, SECRET, TS, WEBHOOK_TOLERANCE, NOW),
        Ok(())
    );
    // Same input as the server's own unit test (RFC 4231 case 2 data, timestamp 0).
    let rfc = "sha256=37f471929915ccd2cbbe79feb84ffcff4f2bb25e15fc41c2506687331ae179cc";
    let r = verify_webhook_signature_at(
        b"what do ya want for nothing?",
        rfc,
        "Jefe",
        "0",
        WEBHOOK_TOLERANCE,
        100,
    );
    assert_eq!(r, Ok(()));
    // Uppercase hex decodes to the same bytes.
    assert_eq!(
        verify_webhook_signature_at(
            BODY,
            &SIG.to_uppercase().replace("SHA256=", "sha256="),
            SECRET,
            TS,
            WEBHOOK_TOLERANCE,
            NOW
        ),
        Ok(())
    );
}

#[test]
fn rejects_tampering_and_stale_timestamps() {
    let t = WEBHOOK_TOLERANCE;
    let sig = |b: &[u8], s: &str, k: &str, ts: &str, now| verify_webhook_signature_at(b, s, k, ts, t, now);
    assert_eq!(sig(b"{}", SIG, SECRET, TS, NOW), Err(WebhookError::Signature));
    assert_eq!(sig(BODY, SIG, "whsec_other", TS, NOW), Err(WebhookError::Signature));
    assert_eq!(sig(BODY, &SIG[7..], SECRET, TS, NOW), Err(WebhookError::Signature));
    assert_eq!(sig(BODY, "sha256=zz", SECRET, TS, NOW), Err(WebhookError::Signature));
    assert_eq!(sig(BODY, "sha256=abc", SECRET, TS, NOW), Err(WebhookError::Signature));
    assert_eq!(sig(BODY, "", SECRET, TS, NOW), Err(WebhookError::Signature));
    assert_eq!(
        sig(BODY, SIG, SECRET, "1765300001", NOW),
        Err(WebhookError::Signature),
        "timestamp is signed"
    );
    assert_eq!(sig(BODY, SIG, SECRET, TS, NOW + 301), Err(WebhookError::Timestamp));
    assert_eq!(sig(BODY, SIG, SECRET, TS, NOW - 301), Err(WebhookError::Timestamp));
    assert_eq!(sig(BODY, SIG, SECRET, TS, NOW + 300), Ok(()));
    assert_eq!(sig(BODY, SIG, SECRET, "abc", NOW), Err(WebhookError::Timestamp));
    assert_eq!(sig(BODY, SIG, SECRET, "", NOW), Err(WebhookError::Timestamp));
    let tight = verify_webhook_signature_at(BODY, SIG, SECRET, TS, Duration::from_secs(10), NOW + 11);
    assert_eq!(tight, Err(WebhookError::Timestamp));
}

#[test]
fn uses_the_system_clock() {
    // The 2025 vector is far outside the tolerance today.
    assert_eq!(
        verify_webhook_signature(BODY, SIG, SECRET, TS, WEBHOOK_TOLERANCE),
        Err(WebhookError::Timestamp)
    );
}
