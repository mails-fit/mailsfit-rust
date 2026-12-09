# Changelog

## 0.1.0

- First release: verify (single, batch, polling), credits, lists (JSON and file upload, download and download stream, wait helper, list monitoring), REST hooks and webhook signature verification, blacklist monitors, domain enrichment, inbox placement tests, public tools, email finder, domain search and finder tasks.
- Retries on 429/503 honouring `Retry-After` and on network errors for GETs; automatic idempotency keys; typed errors; optional `blocking` feature.
