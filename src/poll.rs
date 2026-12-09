use std::future::Future;
use std::time::{Duration, Instant};

use crate::error::{Error, Result};

/// Tunes the polling helpers. `None` picks each helper's default.
#[derive(Debug, Clone, Default)]
pub struct WaitOptions {
    /// Time between polls.
    pub interval: Option<Duration>,
    /// Time limit for the whole wait; then [`Error::WaitTimeout`] is returned.
    pub timeout: Option<Duration>,
}

/// Calls `fetch` until `done` holds, or fails with `WaitTimeout`.
pub(crate) async fn poll<T, F, Fut>(
    opts: &WaitOptions,
    defaults: (Duration, Duration),
    id: String,
    mut last: Option<T>,
    mut fetch: F,
    done: fn(&T) -> bool,
) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let interval = opts.interval.unwrap_or(defaults.0);
    let deadline = Instant::now() + opts.timeout.unwrap_or(defaults.1);
    loop {
        match last {
            Some(v) if done(&v) => return Ok(v),
            Some(_) => {
                if Instant::now() + interval > deadline {
                    return Err(Error::WaitTimeout { id });
                }
                tokio::time::sleep(interval).await;
            }
            None => {}
        }
        last = Some(fetch().await?);
    }
}
