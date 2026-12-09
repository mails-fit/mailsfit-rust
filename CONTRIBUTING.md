# Contributing

Thanks for helping improve the mails.fit Rust SDK.

1. The API contract is https://mails.fit/v1/openapi.json; changes should follow it.
2. Keep dependencies light and the MSRV at 1.85 unless there is a strong reason.
3. Before opening a pull request run:

   ```bash
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo clippy --all-targets --all-features -- -D warnings
   cargo test --all-features
   RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
   ```

4. Tests use `wiremock`; they must never call the real API.
5. Add a line to `CHANGELOG.md` for user-visible changes.

Please report security issues privately to the mails.fit team rather than in a public issue.
