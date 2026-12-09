# mailsfit

[![crates.io](https://img.shields.io/crates/v/mailsfit.svg)](https://crates.io/crates/mailsfit)
[![docs.rs](https://docs.rs/mailsfit/badge.svg)](https://docs.rs/mailsfit)

Official Rust client for the [mails.fit](https://mails.fit) API: verify single addresses, batches and whole lists, watch blocklists, run inbox placement tests, enrich domains, find addresses and check webhook signatures.

- Async (Tokio + reqwest with rustls); optional `blocking` feature
- Automatic retries on 429/503 (honouring `Retry-After`) and on network errors for GETs
- Automatic `Idempotency-Key` on verify, batch and list creation, reused across retries
- Typed errors (`thiserror`) and typed models that tolerate new fields

Full API guides: https://mails.fit/docs

## Install

```toml
[dependencies]
mailsfit = "0.1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
# or, without async: mailsfit = { version = "0.1", features = ["blocking"] }
```

Minimum Rust version: 1.89.

## Quickstart

```rust,no_run
use mailsfit::{Client, CreateListParams};

#[tokio::main]
async fn main() -> mailsfit::Result<()> {
    let client = Client::from_env()?; // reads MAILSFIT_API_KEY

    // Verify one address. Pending results are polled until final.
    let v = client.verify("jane@example.com", &Default::default()).await?;
    println!("{:?} {:?} {:?}", v.status, v.reason, v.score);

    // Verify a list and stream the results CSV.
    let list = client
        .lists()
        .create(&CreateListParams {
            emails: vec!["a@example.com".into(), "b@example.com".into()],
            name: Some("Q4 leads".into()),
            ..Default::default()
        })
        .await?;
    let list = client.lists().wait_until_done(&list.id, &Default::default()).await?;
    let mut csv = client.lists().download_stream(&list.id, Some("deliverable")).await?;
    while let Some(chunk) = csv.next_chunk().await? {
        print!("{}", String::from_utf8_lossy(&chunk));
    }
    Ok(())
}
```

Upload a CSV or XLSX file with `client.lists().upload(&UploadListParams { file, file_name: "leads.csv".into(), ..Default::default() })`. The file is held in memory so a retry can resend it (the API caps files at 50 MB).

## Webhooks

Deliveries carry `X-Mailsfit-Timestamp` and `X-Mailsfit-Signature: sha256=<hex HMAC-SHA256 of "{timestamp}.{raw body}">`, keyed with your signing secret (`whsec_...`, Dashboard → API keys). Verify the **raw** body before parsing:

```rust
use mailsfit::{verify_webhook_signature, WEBHOOK_TOLERANCE};

fn handle(raw_body: &[u8], signature: &str, timestamp: &str, secret: &str) -> bool {
    // signature / timestamp: the X-Mailsfit-Signature / X-Mailsfit-Timestamp header values
    verify_webhook_signature(raw_body, signature, secret, timestamp, WEBHOOK_TOLERANCE).is_ok()
}
```

Stale timestamps (default tolerance 5 minutes) and mismatched signatures are rejected with `WebhookError`; the comparison is constant-time. Subscribe REST hooks with `client.hooks().subscribe(url, HookEvent::ListCompleted)`.

## Error handling

| Variant | Status |
|---|---|
| `Error::Authentication` | 401 |
| `Error::InsufficientCredits` | 402 |
| `Error::Permission` | 403 |
| `Error::NotFound` | 404 |
| `Error::Validation` | 400, 422 |
| `Error::RateLimit` | 429 (`retry_after()`) |
| `Error::Api` | any other status |

Each carries an `ApiError` with `status`, `code`, `message`, `request_id` and `retry_after`. `Error::Timeout` marks an attempt over the client timeout, `Error::WaitTimeout` a wait helper that ran out of time, `Error::InvalidArgument` a parameter refused before any request, `Error::Http` / `Error::Decode` transport and decoding failures.

```rust,no_run
# async fn run(client: mailsfit::Client) {
match client.verify("jane@example.com", &Default::default()).await {
    Ok(v) => println!("{:?}", v.status),
    Err(mailsfit::Error::InsufficientCredits(_)) => eprintln!("top up at https://mails.fit"),
    Err(e) => eprintln!("mails.fit error (status {:?}): {e}", e.status()),
}
# }
```

## Configuration

```rust,no_run
# fn run() -> mailsfit::Result<()> {
use std::time::Duration;

let client = mailsfit::Client::builder()
    .api_key("mf_live_...")             // default: $MAILSFIT_API_KEY
    .base_url("https://api.mails.fit")  // https only
    .timeout(Duration::from_secs(30))   // per attempt
    .max_retries(2)
    .build()?;
# Ok(()) }
```

`allow_insecure_http(true)` permits an `http://` base URL for local mock servers. The key is only sent in the `Authorization` header (marked sensitive), and `Debug` output never shows it.

## Blocking

```rust,ignore
let client = mailsfit::blocking::Client::from_env()?;
let v = client.verify("jane@example.com", &Default::default())?;
```

The blocking client runs its own Tokio runtime; do not call it from inside an async context.

## Coverage

| Area | Methods |
|---|---|
| Verify | `verify`, `verify_no_wait`, `verify_batch`, `get_verification`, `credits`, `enrich` |
| Lists | `lists().create`, `upload`, `list`, `get`, `download`, `download_stream`, `wait_until_done`, `get_monitor`, `set_monitor`, `delete_monitor` |
| Hooks | `hooks().subscribe`, `unsubscribe`, `verify_webhook_signature` |
| Monitors | `monitors().list`, `create`, `get`, `delete`, `verify` |
| Placement tests | `placement_tests().list`, `create`, `get`, `mark_sent` |
| Tools | `tools().run`, `spam_trap_checker`, `email_finder`, `domain_search`, `get_run` |
| Finder tasks | `finder_tasks().create`, `get`, `wait_until_done` |

Examples: [`examples/quickstart.rs`](examples/quickstart.rs), [`examples/blocking.rs`](examples/blocking.rs).

## License

MIT © mails.fit
