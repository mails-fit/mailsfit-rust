# Changelog

All notable changes to this SDK are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versioning: [SemVer](https://semver.org/).

## [Unreleased]

## [0.1.0] - TBD
### Added
- Initial release: single verify, bulk verify (async job), job status + results, usage, ping.
- Typed models (both EmailZeno + Emailable-compatible fields) and typed error taxonomy (`thiserror`-based `Error` enum).
- GET-only auto-retry with backoff; HTTPS-enforced base URL.
- `autoresponders()` namespace (list connections, list lists, push job, get push).
- Helpers: `VerifyResult::is_deliverable()` / `is_risky()` / `is_valid()`, `Client::wait_for_job()`.
- Async client (`tokio`/`reqwest`) by default; optional `blocking` cargo feature for a synchronous `BlockingClient`.
