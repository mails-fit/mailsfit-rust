//! Client construction, errors, retries and timeouts.
mod common;

use std::time::Duration;

use mailsfit::{Client, Error};
use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

#[test]
fn refuses_plain_http_without_flag() {
    let err = Client::builder()
        .api_key("k")
        .base_url("http://api.example.com")
        .build()
        .unwrap_err();
    assert!(matches!(err, Error::InvalidArgument(_)));
    assert!(Client::builder()
        .api_key("k")
        .base_url("http://localhost:1")
        .allow_insecure_http(true)
        .build()
        .is_ok());
    assert!(Client::builder().base_url("not a url").build().is_err());
    assert!(Client::builder().api_key("a\nb").build().is_err());
}

#[test]
fn debug_output_hides_the_key() {
    let c = Client::new("mf_live_secret").unwrap();
    let dbg = format!("{c:?}");
    assert!(
        !dbg.contains("mf_live_secret") && dbg.contains("has_api_key: true"),
        "{dbg}"
    );
}

#[tokio::test]
async fn sends_auth_and_user_agent() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/credits"))
        .and(header("authorization", "Bearer mf_live_test"))
        .and(header(
            "user-agent",
            format!("mailsfit-rust/{}", mailsfit::VERSION).as_str(),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"balance": 42, "new_field": 1})))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(common::client(&server).credits().await.unwrap().balance, 42);
}

#[tokio::test]
async fn maps_statuses_to_errors() {
    for status in [400u16, 401, 402, 403, 404, 409, 422, 429, 500] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(status)
                    .insert_header("x-request-id", "req_1")
                    .insert_header("retry-after", "3600")
                    .set_body_json(json!({"error": {"code": "some_code", "message": "nope"}})),
            )
            .mount(&server)
            .await;
        let err = common::client(&server).credits().await.unwrap_err();
        let ok = match status {
            401 => matches!(err, Error::Authentication(_)),
            402 => matches!(err, Error::InsufficientCredits(_)),
            403 => matches!(err, Error::Permission(_)),
            404 => matches!(err, Error::NotFound(_)),
            400 | 422 => matches!(err, Error::Validation(_)),
            429 => matches!(err, Error::RateLimit(_)) && err.retry_after() == Some(Duration::from_secs(3600)),
            _ => matches!(err, Error::Api(_)),
        };
        assert!(ok, "{status}: {err:?}");
        let api = err.api_error().unwrap();
        assert_eq!(
            (api.status, api.code.as_deref(), api.message.as_str()),
            (status, Some("some_code"), "nope")
        );
        assert_eq!(api.request_id.as_deref(), Some("req_1"));
        assert!(!err.to_string().contains("mf_live_test"));
    }
}

#[tokio::test]
async fn reads_plain_string_errors() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(422).set_body_json(json!({"error": "Invalid input"})))
        .mount(&server)
        .await;
    let err = common::client(&server).tools().domain_search("x").await.unwrap_err();
    let api = err.api_error().unwrap();
    assert!(matches!(err, Error::Validation(_)));
    assert_eq!((api.code.as_deref(), api.message.as_str()), (None, "Invalid input"));
}

#[tokio::test]
async fn retries_429_and_503_with_same_idempotency_key() {
    for status in [429u16, 503] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).insert_header("retry-after", "0"))
            .up_to_n_times(2)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": 1, "state": "done"})))
            .mount(&server)
            .await;
        let v = common::client(&server)
            .verify_no_wait("a@b.co", &Default::default())
            .await
            .unwrap();
        assert!(v.is_done());
        let reqs = server.received_requests().await.unwrap();
        assert_eq!(reqs.len(), 3);
        let keys: Vec<_> = reqs
            .iter()
            .map(|r| r.headers.get("idempotency-key").unwrap().clone())
            .collect();
        assert_eq!(keys[0].len(), 36, "random UUID key");
        assert!(keys.iter().all(|k| *k == keys[0]), "key reused across retries");
    }
}

#[tokio::test]
async fn gives_up_after_max_retries_and_on_long_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .expect(3)
        .mount(&server)
        .await;
    assert!(matches!(common::client(&server).credits().await, Err(Error::Api(_))));

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(429).set_body_json(json!({"error": "Daily runs used up", "retry_after": 86400})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let err = common::client(&server)
        .tools()
        .domain_search("acme.com")
        .await
        .unwrap_err();
    assert_eq!(err.retry_after(), Some(Duration::from_secs(86400)));
}

#[tokio::test]
async fn times_out_and_retries_only_gets_on_network_errors() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(2)))
        .expect(3)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(2)))
        .expect(1)
        .mount(&server)
        .await;
    let c = common::builder(&server)
        .timeout(Duration::from_millis(50))
        .build()
        .unwrap();
    assert!(matches!(c.credits().await, Err(Error::Timeout)));
    assert!(matches!(c.placement_tests().create().await, Err(Error::Timeout)));
}

#[tokio::test]
async fn rejects_bad_arguments_without_requests() {
    let server = MockServer::start().await;
    let c = common::client(&server);
    let opts = mailsfit::VerifyOptions {
        wait: Some(26),
        ..Default::default()
    };
    assert!(matches!(
        c.verify_no_wait("a@b.co", &opts).await,
        Err(Error::InvalidArgument(_))
    ));
    assert!(matches!(
        c.verify_no_wait("", &Default::default()).await,
        Err(Error::InvalidArgument(_))
    ));
    let many = vec!["a@b.co".to_owned(); 101];
    assert!(matches!(
        c.verify_batch(&many, &Default::default()).await,
        Err(Error::InvalidArgument(_))
    ));
    assert!(matches!(
        c.lists().set_monitor("x", 14).await,
        Err(Error::InvalidArgument(_))
    ));
    assert!(matches!(
        c.enrich(&Default::default()).await,
        Err(Error::InvalidArgument(_))
    ));
    let finder = mailsfit::EmailFinderParams {
        first_name: "A".into(),
        last_name: "B".into(),
        ..Default::default()
    };
    assert!(matches!(
        c.tools().email_finder(&finder).await,
        Err(Error::InvalidArgument(_))
    ));
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn escapes_path_segments() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(|req: &Request| {
            assert_eq!(req.url.path(), "/v1/lists/a%2Fb");
            ResponseTemplate::new(404).set_body_json(json!({"error": {"code": "not_found", "message": "Not found."}}))
        })
        .mount(&server)
        .await;
    assert!(matches!(
        common::client(&server).lists().get("a/b").await,
        Err(Error::NotFound(_))
    ));
}
