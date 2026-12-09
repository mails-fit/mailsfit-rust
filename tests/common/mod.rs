#![allow(dead_code)]

use std::time::Duration;

use mailsfit::{Client, WaitOptions};
use wiremock::MockServer;

pub fn client(server: &MockServer) -> Client {
    builder(server).build().unwrap()
}

pub fn builder(server: &MockServer) -> mailsfit::ClientBuilder {
    Client::builder()
        .api_key("mf_live_test")
        .base_url(server.uri())
        .allow_insecure_http(true)
        .retry_backoff(Duration::from_millis(1), Duration::from_millis(5))
}

pub fn fast() -> WaitOptions {
    WaitOptions {
        interval: Some(Duration::from_millis(1)),
        timeout: Some(Duration::from_secs(2)),
    }
}
