# Contributing

Thanks for helping improve the EmailZeno SDKs.

## Ground rules

- All SDKs implement the shared [SDK Contract](https://github.com/emailzeno/emailzeno-sdks/blob/main/CONTRACT.md).
  Behavior changes that affect the contract must be proposed there first, then rolled to every language.
- Keep the public surface consistent across languages (same methods, same error taxonomy, same retry policy).
- **Never** auto-retry credit-mutating POSTs (`verify`, `verify_bulk`, `autoresponders().push_job`).
- **Never** commit secrets. Test fixtures use obvious fakes (`ec_test_EXAMPLE`), never a real `ec_live_` key.

## Workflow

1. Open an issue describing the change.
2. Fork, branch, implement with tests (mock the HTTP layer with `wiremock` — no live API calls in CI).
3. Run `cargo test --all-features`, `cargo clippy --all-features --all-targets -- -D warnings`, and `cargo fmt --check` locally.
4. Open a PR referencing the issue. CI (tests + secret scan) must pass.

## Releasing

Maintainers only. Tag `rust-vX.Y.Z`; the release workflow publishes to crates.io (OIDC/trusted-publisher where available).
