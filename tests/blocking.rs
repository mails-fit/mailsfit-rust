//! The blocking wrapper.
#![cfg(feature = "blocking")]

mod common;

use mailsfit::Error;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn blocking_client_runs_calls() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/credits"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"balance": 7})))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/lists/nope"))
            .respond_with(
                ResponseTemplate::new(404)
                    .set_body_json(json!({"error": {"code": "not_found", "message": "Not found."}})),
            )
            .mount(&server)
            .await;
        server
    });
    let client = mailsfit::blocking::Client::from_async(common::client(&server)).unwrap();
    // Call from a plain thread, outside any runtime.
    std::thread::spawn(move || {
        assert_eq!(client.credits().unwrap().balance, 7);
        assert!(matches!(client.lists().get("nope"), Err(Error::NotFound(_))));
    })
    .join()
    .unwrap();
    drop(rt);
}
