# EmailZeno Rust SDK

Official Rust client for the [EmailZeno](https://emailzeno.com) real-time SMTP email verification API.
Every probe uses `EHLO → MAIL FROM → RCPT TO → QUIT` — no `DATA` is ever sent, so your sender reputation stays clean.

## Install

```
cargo add emailzeno
```

Async by default (`tokio` + `reqwest`). For a synchronous API (no executor required from the caller), enable the `blocking` feature:

```
cargo add emailzeno --features blocking
```

## Quickstart

```rust
use emailzeno::Client;

#[tokio::main]
async fn main() -> emailzeno::Result<()> {
    let client = Client::new("ec_live_...")?;

    let result = client.verify("someone@example.com", false).await?;
    println!("{:?} (deliverable: {})", result.status, result.is_deliverable());

    Ok(())
}
```

`VerifyResult` exposes both EmailZeno fields (`status`, `quality_score`, `signals`, …) and Emailable-compatible
aliases (`state`, `reason`, `score`, …). Use `result.is_deliverable()` / `is_risky()` / `is_valid()` for quick booleans.

### Blocking client

```rust
use emailzeno::blocking::BlockingClient;

fn main() -> emailzeno::Result<()> {
    let client = BlockingClient::new("ec_live_...")?;
    let result = client.verify("someone@example.com", false)?;
    println!("{:?}", result.status);
    Ok(())
}
```

## Bulk verification

Bulk is asynchronous: submit returns a **job handle** (not results). Poll for results.

```rust
use std::time::Duration;
use emailzeno::{Client, WaitForJobOptions};

async fn run(client: &Client) -> emailzeno::Result<()> {
    let emails = vec!["a@example.com".to_string(), "b@example.com".to_string()];
    let job = client.verify_bulk(&emails, false).await?;

    // Or, as an SDK-side convenience, split a CSV/newline-separated string first:
    // let job = client.verify_bulk_csv("a@example.com, b@example.com", false).await?;

    let job_id = job.id.as_deref().expect("live-mode submit returns a job id");
    let status = client
        .wait_for_job(
            job_id,
            WaitForJobOptions {
                poll_interval: Duration::from_secs(2),
                timeout: Duration::from_secs(300),
            },
        )
        .await?;

    let page = client.get_job_results(job_id, Some(1), Some(50)).await?;
    for row in page.data {
        println!("{:?} -> {:?}", row.email, row.status);
    }
    println!("job finished with status {:?}", status.status);
    Ok(())
}
```

> **Test mode (`ec_test_` keys):** `verify_bulk` returns HTTP 200 with results inlined on `job.results`
> instead of a job handle — check `job.is_test_mode()` before assuming `job.id` is present (CONTRACT §11).

## Error handling

```rust
use emailzeno::Error;

# async fn run(client: &emailzeno::Client) {
match client.verify("someone@example.com", false).await {
    Ok(result) => println!("{:?}", result.status),
    Err(Error::Authentication { .. }) => eprintln!("invalid API key"),
    Err(Error::InsufficientCredits { required, balance, .. }) => {
        eprintln!("need {required:?} credits, have {balance:?}")
    }
    Err(Error::Permission { code, .. }) => eprintln!("missing permission: {code:?}"),
    Err(Error::Validation { errors, .. }) => eprintln!("validation failed: {errors:?}"),
    Err(Error::RateLimit { retry_after, .. }) => eprintln!("rate limited, retry after {retry_after:?}s"),
    Err(Error::ServiceUnavailable { .. }) => eprintln!("engine unavailable, try again later"),
    Err(err) => eprintln!("request failed: {err}"),
}
# }
```

`Error` variants: `Authentication` (401), `InsufficientCredits` (402), `Permission` (403), `Validation` (422),
`RateLimit` (429, exposes `retry_after`), `ServiceUnavailable` (503/504), `Timeout`, `Connection`, `Api` (other
4xx/5xx). All implement `std::error::Error` via `thiserror`.

> **Retry note:** the SDK auto-retries only idempotent GETs (429/5xx with backoff, honoring `Retry-After`).
> `verify` / `verify_bulk` / `autoresponders().push_job` are never auto-retried (they charge credits or write
> to third parties) — handle their failures yourself.

## Autoresponders (permission-gated)

```rust
use emailzeno::PushJobRequest;

async fn push(client: &emailzeno::Client, job_id: &str) -> emailzeno::Result<()> {
    let connections = client.autoresponders().list_connections().await?;
    let connection_id = &connections.data[0].fields["id"].to_string();

    let lists = client.autoresponders().list_lists(connection_id).await?;
    let list_id = &lists.data[0].fields["id"].to_string();

    client
        .autoresponders()
        .push_job(
            job_id,
            PushJobRequest {
                connection_id,
                list_id,
                filters: None,
                tags: None,
            },
        )
        .await?;
    Ok(())
}
```

## Migrating from Emailable

Change the base URL to `https://app.emailzeno.com/api` and use an `ec_live_` key. The response includes
Emailable-style `state` / `reason` / `score` fields, so most code needs no other change.

## Get an API key

Sign up at [emailzeno.com](https://emailzeno.com) → **API & Usage**. Keys are prefixed `ec_live_`
(production) or `ec_test_` (test mode — synthetic results, no credits used).

## Links

- API docs: https://emailzeno.com/docs
- All SDKs: https://emailzeno.com/docs/sdks
- OpenAPI spec: https://emailzeno.com/openapi.yaml

## License

MIT — see [LICENSE](./LICENSE).
