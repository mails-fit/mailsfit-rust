//! Integration tests against a mocked HTTP server (wiremock).
//!
//! Covers: happy verify, error status mapping (401/402/403/422/429/503),
//! no-resubmit-on-503 for credit-mutating POSTs, non-https rejection,
//! wait_for_job failed/timeout, CSV split, and test-mode response shapes.
//! Fixtures use the obvious fake key `ec_test_EXAMPLE` — never a live key.

use std::time::Duration;

use emailzeno::{Client, Error, ListJobsParams, WaitForJobOptions};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TEST_KEY: &str = "ec_test_EXAMPLE";

async fn client_for(server: &MockServer) -> Client {
    Client::builder(TEST_KEY)
        .base_url(server.uri())
        .allow_insecure(true)
        .max_retries(2)
        .build()
        .expect("client should build against a mock http server")
}

#[tokio::test]
async fn verify_happy_path_deserializes_full_shape() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "email": "someone@example.com",
            "status": "valid",
            "flags": [],
            "smtp_code": 250,
            "smtp_message": "OK",
            "mx_host": "mx.example.com",
            "duration_ms": 120,
            "quality_score": 92,
            "quality_band": "excellent",
            "mx_provider": "google",
            "is_free_mailbox": false,
            "signals": [{"key": "syntax", "label": "Valid syntax", "kind": "ok"}],
            "credit_charged": 1,
            "credit_skip_reason": null,
            "state": "deliverable",
            "reason": "accepted_email",
            "score": 92,
            "free": false,
            "role": false,
            "disposable": false,
            "accept_all": false,
            "mailbox_full": false,
            "smtp_provider": "google",
            "did_you_mean": null,
            "domain": "example.com",
            "user": "someone",
            "mx_record": "mx.example.com",
            "duration": 0.12
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let result = client.verify("someone@example.com", false).await.unwrap();

    assert_eq!(result.email.as_deref(), Some("someone@example.com"));
    assert_eq!(result.status.as_deref(), Some("valid"));
    assert!(result.is_valid());
    assert!(result.is_deliverable());
    assert!(!result.is_risky());
    assert_eq!(result.signals.len(), 1);
    assert_eq!(result.signals[0].key.as_deref(), Some("syntax"));
}

#[tokio::test]
async fn verify_test_mode_reduced_shape_deserializes_cleanly() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "email": "someone@example.com",
            "status": "valid",
            "flags": [],
            "smtp_code": 250,
            "smtp_message": "OK (test mode)",
            "mx_host": "mx.example.com",
            "duration_ms": 5,
            "test_mode": true,
            "credit_charged": 0,
            "credit_skip_reason": "test_mode"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let result = client.verify("someone@example.com", false).await.unwrap();

    assert_eq!(result.test_mode, Some(true));
    assert_eq!(result.status.as_deref(), Some("valid"));
    // Fields absent from the reduced test-mode shape must deserialize as None.
    assert!(result.quality_score.is_none());
    assert!(result.quality_band.is_none());
    assert!(result.mx_provider.is_none());
    assert!(result.is_free_mailbox.is_none());
    assert!(result.signals.is_empty());
    assert!(result.state.is_none());
}

#[tokio::test]
async fn verify_bulk_test_mode_inlines_results_without_job_id() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify/bulk"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "completed",
            "email_count": 2,
            "results": [
                {"email": "a@example.com", "status": "valid", "test_mode": true},
                {"email": "b@example.com", "status": "invalid", "test_mode": true}
            ],
            "test_mode": true
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let job = client
        .verify_bulk(
            &["a@example.com".to_string(), "b@example.com".to_string()],
            false,
        )
        .await
        .unwrap();

    assert!(job.is_test_mode());
    assert!(job.job_id.is_none());
    assert!(job.id.is_none());
    assert_eq!(job.results.len(), 2);
    assert_eq!(job.results[0].email.as_deref(), Some("a@example.com"));
}

#[tokio::test]
async fn verify_bulk_live_mode_returns_job_handle_with_string_id_alias() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify/bulk"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({
            "job_id": 42,
            "email_count": 2,
            "status": "queued",
            "message": "Job queued",
            "credits_used": 2
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let job = client
        .verify_bulk(
            &["a@example.com".to_string(), "b@example.com".to_string()],
            false,
        )
        .await
        .unwrap();

    assert_eq!(job.job_id, Some(42));
    assert_eq!(job.id.as_deref(), Some("42"));
    assert!(job.results.is_empty());
    assert!(!job.is_test_mode());
}

#[tokio::test]
async fn verify_bulk_rejects_empty_and_oversized_lists_without_a_request() {
    let server = MockServer::start().await;
    // No mocks registered: any HTTP call would fail with a routing panic
    // from wiremock, proving these are rejected client-side.
    let client = client_for(&server).await;

    let err = client.verify_bulk(&[], false).await.unwrap_err();
    assert!(matches!(err, Error::InvalidRequest(_)));

    let too_many: Vec<String> = (0..100_001)
        .map(|i| format!("user{i}@example.com"))
        .collect();
    let err = client.verify_bulk(&too_many, false).await.unwrap_err();
    assert!(matches!(err, Error::InvalidRequest(_)));
}

#[tokio::test]
async fn verify_bulk_csv_splits_on_comma_and_newline() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify/bulk"))
        .respond_with(|req: &wiremock::Request| {
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
            let emails = body["emails"].as_array().unwrap();
            assert_eq!(emails.len(), 3);
            assert_eq!(emails[0], "a@example.com");
            assert_eq!(emails[1], "b@example.com");
            assert_eq!(emails[2], "c@example.com");
            ResponseTemplate::new(202).set_body_json(json!({
                "job_id": 1, "email_count": 3, "status": "queued", "message": "ok", "credits_used": 3
            }))
        })
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let job = client
        .verify_bulk_csv("a@example.com, b@example.com\nc@example.com\n", false)
        .await
        .unwrap();
    assert_eq!(job.email_count, Some(3));
}

async fn assert_status_maps_to_error<F>(status: u16, body: serde_json::Value, assert_fn: F)
where
    F: FnOnce(&Error),
{
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify"))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let err = client
        .verify("someone@example.com", false)
        .await
        .unwrap_err();
    assert_fn(&err);
}

#[tokio::test]
async fn error_401_maps_to_authentication() {
    assert_status_maps_to_error(401, json!({"message": "Invalid API key"}), |err| {
        assert!(matches!(err, Error::Authentication { .. }));
        assert_eq!(err.status(), Some(401));
    })
    .await;
}

#[tokio::test]
async fn error_402_maps_to_insufficient_credits_with_fields() {
    assert_status_maps_to_error(
        402,
        json!({"message": "Not enough credits", "required": 1, "balance": 0}),
        |err| match err {
            Error::InsufficientCredits {
                required, balance, ..
            } => {
                assert_eq!(*required, Some(1.0));
                assert_eq!(*balance, Some(0.0));
            }
            other => panic!("expected InsufficientCredits, got {other:?}"),
        },
    )
    .await;
}

#[tokio::test]
async fn error_403_maps_to_permission_with_code() {
    assert_status_maps_to_error(
        403,
        json!({"message": "Missing permission", "code": "missing_permission"}),
        |err| match err {
            Error::Permission { code, .. } => {
                assert_eq!(code.as_deref(), Some("missing_permission"))
            }
            other => panic!("expected Permission, got {other:?}"),
        },
    )
    .await;
}

#[tokio::test]
async fn error_422_maps_to_validation_with_field_errors() {
    assert_status_maps_to_error(
        422,
        json!({"message": "Validation failed", "errors": {"email": ["must be a valid email"]}}),
        |err| match err {
            Error::Validation { errors, .. } => {
                assert_eq!(errors.get("email").unwrap()[0], "must be a valid email");
            }
            other => panic!("expected Validation, got {other:?}"),
        },
    )
    .await;
}

#[tokio::test]
async fn error_429_maps_to_rate_limit_with_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("Retry-After", "3")
                .set_body_json(json!({"message": "Too many requests"})),
        )
        .expect(1) // verify is a credit-mutating POST: never retried
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let err = client
        .verify("someone@example.com", false)
        .await
        .unwrap_err();
    match err {
        Error::RateLimit { retry_after, .. } => assert_eq!(retry_after, Some(3.0)),
        other => panic!("expected RateLimit, got {other:?}"),
    }
}

#[tokio::test]
async fn error_503_maps_to_service_unavailable() {
    assert_status_maps_to_error(503, json!({"message": "Engine unavailable"}), |err| {
        assert!(matches!(err, Error::ServiceUnavailable { status: 503, .. }));
    })
    .await;
}

#[tokio::test]
async fn verify_never_resubmits_on_503() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify"))
        .respond_with(ResponseTemplate::new(503).set_body_json(json!({"message": "down"})))
        .expect(1) // exactly one hit proves no auto-retry on a credit-mutating POST
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let err = client
        .verify("someone@example.com", false)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::ServiceUnavailable { .. }));
}

#[tokio::test]
async fn verify_bulk_never_resubmits_on_503() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/verify/bulk"))
        .respond_with(ResponseTemplate::new(503).set_body_json(json!({"message": "down"})))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let err = client
        .verify_bulk(&["a@example.com".to_string()], false)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::ServiceUnavailable { .. }));
}

#[tokio::test]
async fn get_job_retries_on_503_and_eventually_succeeds() {
    let server = MockServer::start().await;
    // First two attempts fail with 503, third succeeds — proves GETs *do*
    // retry (unlike the credit-mutating POSTs above).
    Mock::given(method("GET"))
        .and(path("/v1/jobs/7"))
        .respond_with(ResponseTemplate::new(503).set_body_json(json!({"message": "down"})))
        .up_to_n_times(2)
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/jobs/7"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "job": {"id": 7, "status": "completed", "total_emails": 1, "processed_emails": 1}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let job = client.get_job("7").await.unwrap();
    assert_eq!(job.status.as_deref(), Some("completed"));
}

#[tokio::test]
async fn non_https_base_url_is_rejected_without_allow_insecure() {
    let err = Client::builder(TEST_KEY)
        .base_url("http://example.com/api")
        .build()
        .unwrap_err();
    assert!(matches!(err, Error::InvalidRequest(_)));
}

#[tokio::test]
async fn non_https_base_url_permitted_with_allow_insecure() {
    let client = Client::builder(TEST_KEY)
        .base_url("http://example.com/api")
        .allow_insecure(true)
        .build();
    assert!(client.is_ok());
}

#[tokio::test]
async fn empty_api_key_is_rejected() {
    let err = Client::new("").unwrap_err();
    assert!(matches!(err, Error::InvalidRequest(_)));
}

#[tokio::test]
async fn wait_for_job_returns_on_completed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/jobs/9"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "job": {"id": 9, "status": "completed"}
        })))
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let job = client
        .wait_for_job(
            "9",
            WaitForJobOptions {
                poll_interval: Duration::from_millis(10),
                timeout: Duration::from_secs(5),
            },
        )
        .await
        .unwrap();
    assert_eq!(job.status.as_deref(), Some("completed"));
}

#[tokio::test]
async fn wait_for_job_errors_on_failed_status() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/jobs/10"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "job": {"id": 10, "status": "failed", "error_message": "boom"}
        })))
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let err = client
        .wait_for_job(
            "10",
            WaitForJobOptions {
                poll_interval: Duration::from_millis(10),
                timeout: Duration::from_secs(5),
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(err, Error::JobFailed { .. }));
}

#[tokio::test]
async fn wait_for_job_times_out_on_perpetually_non_terminal_status() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/jobs/11"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "job": {"id": 11, "status": "processing"}
        })))
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let err = client
        .wait_for_job(
            "11",
            WaitForJobOptions {
                poll_interval: Duration::from_millis(10),
                timeout: Duration::from_millis(50),
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(err, Error::WaitTimeout { .. }));
}

#[tokio::test]
async fn list_jobs_paginates() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/jobs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{"id": 1, "status": "completed"}],
            "meta": {"current_page": 1, "per_page": 20, "total": 1}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let page = client.list_jobs(ListJobsParams::default()).await.unwrap();
    assert_eq!(page.data.len(), 1);
    assert_eq!(page.meta.unwrap().total, Some(1));
}

#[tokio::test]
async fn ping_and_usage_deserialize() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/ping"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "ok": true, "account_email": "a@b.com", "account_name": "A",
            "credits_balance": 100, "api_key_label": "default", "api_key_is_public": false
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/usage"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "credits_balance": 100,
            "plan": {"name": "Pro", "code": "pro", "billing_period": "monthly"},
            "daily_quota": {"limit": 1000, "used": 10, "remaining": 990}
        })))
        .mount(&server)
        .await;

    let client = client_for(&server).await;
    let ping = client.ping().await.unwrap();
    assert_eq!(ping.ok, Some(true));

    let usage = client.get_usage().await.unwrap();
    assert_eq!(usage.credits_balance, Some(100.0));
    assert_eq!(usage.plan.unwrap().code.as_deref(), Some("pro"));
    assert_eq!(usage.daily_quota.unwrap().remaining, Some(990));
}
