<p align="center">
  <a href="https://mails.fit"><img src="https://raw.githubusercontent.com/mails-fit/mailsfit-rust/main/assets/logo.png" width="96" height="96" alt="mails.fit logo"></a>
</p>

# mails.fit Rust SDK – Email Verification API client

[![crates.io](https://img.shields.io/crates/v/mailsfit)](https://crates.io/crates/mailsfit)
[![crates.io downloads](https://img.shields.io/crates/d/mailsfit)](https://crates.io/crates/mailsfit)
[![docs.rs](https://img.shields.io/docsrs/mailsfit)](https://docs.rs/mailsfit)
[![CI](https://github.com/mails-fit/mailsfit-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/mails-fit/mailsfit-rust/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/mails-fit/mailsfit-rust/blob/main/LICENSE)

The official Rust client for the [mails.fit](https://mails.fit) email verification API. Verify
email addresses in real time or clean whole email lists in bulk: every address gets an SMTP
mailbox check plus catch-all, disposable, role-account and typo detection. The same client finds
email addresses with the email finder and domain search, runs DNS, SPF, DKIM, DMARC and blacklist
checks, watches your IPs and domains on blocklists, runs inbox placement tests, and verifies signed
webhooks. mails.fit also runs an MCP server, so AI assistants can verify email addresses too.

Async (Tokio + reqwest with rustls) with an optional `blocking` feature, typed models that
tolerate new fields, typed errors (`thiserror`) and automatic retries. Minimum Rust version: 1.89.

## Why mails.fit

- **Clear verdicts.** Each address comes back `deliverable`, `risky`, `undeliverable` or `unknown`,
  with a reason, a 0–100 score, disposable / role / free / catch-all flags and a typo suggestion.
  See what is checked on [mails.fit](https://mails.fit).
- **Bulk email list cleaning.** Send addresses or upload a CSV/XLSX file, get a webhook when the
  list is done, download only the rows you want, and re-verify the list every 7 or 30 days.
- **Find and check, not just verify.** Email finder, domain search, domain enrichment, DNS / SPF /
  DKIM / DMARC / blacklist / spam-trap tools, blacklist monitors and inbox placement tests share
  one API key.
- **Start free.** Every account starts with 100 free credits, no credit card needed; pack credits
  never expire. See [pricing](https://mails.fit/pricing).
- **Documented API.** Guides at [mails.fit/docs](https://mails.fit/docs) and the full REST
  reference at [mails.fit/docs/api](https://mails.fit/docs/api).

## Install

```toml
[dependencies]
mailsfit = "0.1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
# or, without async: mailsfit = { version = "0.1", features = ["blocking"] }
```

Create an API key in the [mails.fit dashboard](https://mails.fit) and export it as
`MAILSFIT_API_KEY`.

## Quickstart

```rust
use mailsfit::Client;

#[tokio::main]
async fn main() -> mailsfit::Result<()> {
    let client = Client::from_env()?; // reads MAILSFIT_API_KEY

    let v = client.verify("jane@example.com", &Default::default()).await?;
    println!("{:?} {:?} {:?}", v.status, v.reason, v.score); // deliverable accepted 95
    Ok(())
}
```

The snippets below run inside an async function returning `mailsfit::Result<()>`, with `client`
from the quickstart.

## Features

### Verify email addresses

`verify` waits for the final result, polling if the SMTP check takes a while. `verify_batch`
checks up to 100 addresses in one call.

```rust
let r = client.verify("jane@gmial.com", &Default::default()).await?;
if let Some(fix) = &r.suggestion {
    println!("Did you mean {fix}?");
}
println!("{:?} {:?} {:?} {:?}", r.disposable, r.role, r.free, r.catch_all);

let emails = vec!["a@example.com".to_string(), "b@example.com".to_string()];
let batch = client.verify_batch(&emails, &Default::default()).await?;
let credits = client.credits().await?;
```

### Bulk email list cleaning

Create a list from addresses or upload a CSV/XLSX file, wait for it, then stream the results CSV,
filtered to the rows you want.

```rust
use mailsfit::CreateListParams;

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

// Re-verify the list every 30 days and get "list.monitor_changed" events.
client.lists().set_monitor(&list.id, 30).await?;
```

Upload a CSV or XLSX file with
`client.lists().upload(&UploadListParams { file, file_name: "leads.csv".into(), ..Default::default() })`.
The file is held in memory so a retry can resend it (the API caps files at 50 MB).

### Email finder

Find a person's work address from their name and a domain (or a company name). The run is queued;
poll it with `tools().get_run`, or use finder tasks with a wait helper.

```rust
use mailsfit::{EmailFinderParams, FinderTaskParams};

let run = client
    .tools()
    .email_finder(&EmailFinderParams {
        first_name: "Jane".into(),
        last_name: "Doe".into(),
        domain: Some("example.com".into()),
        ..Default::default()
    })
    .await?;
let found = client.tools().get_run(run.id).await?; // serde_json::Value

let task = client
    .finder_tasks()
    .create(&FinderTaskParams {
        first_name: "Jane".into(),
        last_name: "Doe".into(),
        company: Some("Example Inc".into()),
        ..Default::default()
    })
    .await?;
let done = client.finder_tasks().wait_until_done(task.id, &Default::default()).await?;
for c in &done.results {
    println!("{} {} {}", c.email, c.status, c.score);
}
```

### Domain search

```rust
let search = client.tools().domain_search("example.com").await?;
let addresses = client.tools().get_run(search.id).await?;
```

### DNS, SPF, DKIM, DMARC and blacklist checks

Seven public tools need no API key and use no credits (they are rate-limited per client IP):
`mx-lookup`, `dns-lookup`, `spf-checker`, `dkim-checker`, `dmarc-checker`, `blacklist-checker`
and `spam-trap-checker`.

```rust
let spf = client.tools().run("spf-checker", "example.com", None).await?;
let dkim = client.tools().run("dkim-checker", "example.com", Some("google")).await?;
let listed = client.tools().run("blacklist-checker", "203.0.113.7", None).await?;
let trap = client.tools().spam_trap_checker("info@example.com").await?;
println!("{} {}", spf.result, trap.result.risk);
```

### Webhooks and signature verification

Subscribe a URL to an event (`ListCompleted`, `VerifyCompleted`, `MonitorChanged`,
`ListMonitorChanged`):

```rust
use mailsfit::HookEvent;

let hook = client
    .hooks()
    .subscribe("https://example.com/hooks/mailsfit", HookEvent::ListCompleted)
    .await?;
```

Deliveries carry `X-Mailsfit-Timestamp` and `X-Mailsfit-Signature: sha256=<hex HMAC-SHA256 of
"{timestamp}.{raw body}">`, keyed with your signing secret (`whsec_...`, Dashboard → API keys).
Verify the **raw** body before parsing:

```rust
use mailsfit::{verify_webhook_signature, WEBHOOK_TOLERANCE};

fn handle(raw_body: &[u8], signature: &str, timestamp: &str, secret: &str) -> bool {
    // signature / timestamp: the X-Mailsfit-Signature / X-Mailsfit-Timestamp header values
    verify_webhook_signature(raw_body, signature, secret, timestamp, WEBHOOK_TOLERANCE).is_ok()
}
```

Stale timestamps (default tolerance 5 minutes) and mismatched signatures are rejected with
`WebhookError`; the comparison is constant-time.

### Blacklist monitors

Watch an IP or domain on public blocklists and get `monitor.changed` events when it is listed or
delisted.

```rust
let monitor = client.monitors().create("example.com").await?;
let detail = client.monitors().get(monitor.id).await?; // detail.checks: the last 50 checks
client.monitors().verify(monitor.id).await?; // prove domain ownership via the TXT record in verify_record
```

### Inbox placement tests

See whether your message lands in the inbox, a tab or spam at the major mailbox providers.

```rust
let test = client.placement_tests().create().await?;
// Send your message to every address in test.seeds with test.token in the subject or body, then:
client.placement_tests().mark_sent(test.id).await?;
let report = client.placement_tests().get(test.id).await?; // status "done", score and per-seed folder
```

### Domain enrichment

```rust
use mailsfit::EnrichParams;

let info = client
    .enrich(&EnrichParams { domain: Some("example.com".into()), ..Default::default() })
    .await?;
```

## Errors, retries and idempotency

| Variant | Status |
|---|---|
| `Error::Authentication` | 401 |
| `Error::InsufficientCredits` | 402 |
| `Error::Permission` | 403 |
| `Error::NotFound` | 404 |
| `Error::Validation` | 400, 422 |
| `Error::RateLimit` | 429 (`retry_after()`) |
| `Error::Api` | any other status |

Each carries an `ApiError` with `status`, `code`, `message`, `request_id` and `retry_after`.
`Error::Timeout` marks an attempt over the client timeout, `Error::WaitTimeout` a wait helper that
ran out of time, `Error::InvalidArgument` a parameter refused before any request, `Error::Http` /
`Error::Decode` transport and decoding failures.

```rust
match client.verify("jane@example.com", &Default::default()).await {
    Ok(v) => println!("{:?}", v.status),
    Err(mailsfit::Error::InsufficientCredits(_)) => eprintln!("top up at https://mails.fit/pricing"),
    Err(e) => eprintln!("mails.fit error (status {:?}): {e}", e.status()),
}
```

429 and 503 responses are retried with exponential backoff and jitter, honoring `Retry-After`;
network errors are retried for GET requests. `verify`, `verify_batch` and list creation send an
`Idempotency-Key` automatically (a random UUID per call, reused across that call's retries), so a
retried request is charged once.

## Configuration

```rust
use std::time::Duration;

let client = mailsfit::Client::builder()
    .api_key("mf_live_...")             // default: $MAILSFIT_API_KEY
    .base_url("https://api.mails.fit")  // https only
    .timeout(Duration::from_secs(30))   // per attempt
    .max_retries(2)
    .build()?;
```

`allow_insecure_http(true)` permits an `http://` base URL for local mock servers. The key is only
sent in the `Authorization` header (marked sensitive), and `Debug` output never shows it.

### Blocking client

```rust
let client = mailsfit::blocking::Client::from_env()?;
let v = client.verify("jane@example.com", &Default::default())?;
```

The blocking client runs its own Tokio runtime; do not call it from inside an async context.

## API coverage

| Area | Methods |
|---|---|
| Verify | `verify`, `verify_no_wait`, `verify_batch`, `get_verification`, `credits`, `enrich` |
| Lists | `lists().create`, `upload`, `list`, `get`, `download`, `download_stream`, `wait_until_done`, `get_monitor`, `set_monitor`, `delete_monitor` |
| Hooks | `hooks().subscribe`, `unsubscribe`, `verify_webhook_signature` |
| Monitors | `monitors().list`, `create`, `get`, `delete`, `verify` |
| Placement tests | `placement_tests().list`, `create`, `get`, `mark_sent` |
| Tools | `tools().run`, `spam_trap_checker`, `email_finder`, `domain_search`, `get_run` |
| Finder tasks | `finder_tasks().create`, `get`, `wait_until_done` |

Examples: [`examples/quickstart.rs`](https://github.com/mails-fit/mailsfit-rust/blob/main/examples/quickstart.rs),
[`examples/blocking.rs`](https://github.com/mails-fit/mailsfit-rust/blob/main/examples/blocking.rs).
API docs: [docs.rs/mailsfit](https://docs.rs/mailsfit).

## Use mails.fit from AI assistants (MCP)

mails.fit runs a hosted MCP server at `https://mcp.mails.fit/mcp`. Connect Claude, Cursor or any
other MCP client with your API key and the assistant can verify an address or a whole list, check a
domain's DNS and blacklist status, and find email addresses. Setup:
[mails.fit/docs/mcp](https://mails.fit/docs/mcp).

## Other SDKs

| Language | Package | Repository |
|---|---|---|
| Node.js | [`mailsfit`](https://www.npmjs.com/package/mailsfit) | [mails-fit/mailsfit-node](https://github.com/mails-fit/mailsfit-node) |
| Python | [`mailsfit`](https://pypi.org/project/mailsfit/) | [mails-fit/mailsfit-python](https://github.com/mails-fit/mailsfit-python) |
| Go | [`github.com/mails-fit/mailsfit-go`](https://pkg.go.dev/github.com/mails-fit/mailsfit-go) | [mails-fit/mailsfit-go](https://github.com/mails-fit/mailsfit-go) |
| Java | [`fit.mails:mailsfit`](https://central.sonatype.com/artifact/fit.mails/mailsfit) | [mails-fit/mailsfit-java](https://github.com/mails-fit/mailsfit-java) |
| .NET | [`MailsFit`](https://www.nuget.org/packages/MailsFit) | [mails-fit/mailsfit-dotnet](https://github.com/mails-fit/mailsfit-dotnet) |
| PHP | [`mailsfit/mailsfit`](https://packagist.org/packages/mailsfit/mailsfit) | [mails-fit/mailsfit-php](https://github.com/mails-fit/mailsfit-php) |
| Ruby | [`mailsfit`](https://rubygems.org/gems/mailsfit) | [mails-fit/mailsfit-ruby](https://github.com/mails-fit/mailsfit-ruby) |
| Rust | [`mailsfit`](https://crates.io/crates/mailsfit) | [mails-fit/mailsfit-rust](https://github.com/mails-fit/mailsfit-rust) |
| Swift | [`MailsFit`](https://swiftpackageindex.com/mails-fit/mailsfit-swift) | [mails-fit/mailsfit-swift](https://github.com/mails-fit/mailsfit-swift) |
| Dart | [`mailsfit`](https://pub.dev/packages/mailsfit) | [mails-fit/mailsfit-dart](https://github.com/mails-fit/mailsfit-dart) |

## Support

- Documentation: [mails.fit/docs](https://mails.fit/docs) · API reference: [mails.fit/docs/api](https://mails.fit/docs/api)
- Email: [support@mails.fit](mailto:support@mails.fit)
- Service status: [status.mails.fit](https://status.mails.fit)
- Bugs and feature requests: [GitHub issues](https://github.com/mails-fit/mailsfit-rust/issues)

## License

MIT © mails.fit. See [LICENSE](https://github.com/mails-fit/mailsfit-rust/blob/main/LICENSE).
