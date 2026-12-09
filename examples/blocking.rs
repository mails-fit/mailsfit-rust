//! Blocking client and webhook signature check.
//!
//! ```sh
//! MAILSFIT_API_KEY=mf_live_... cargo run --features blocking --example blocking -- jane@example.com
//! ```

use mailsfit::blocking::Client;
use mailsfit::{verify_webhook_signature, WEBHOOK_TOLERANCE};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let email = std::env::args().nth(1).ok_or("usage: blocking <email>")?;
    let client = Client::from_env()?;
    let v = client.verify(&email, &Default::default())?;
    println!("{email}: {:?} ({:?})", v.status, v.reason);
    println!("balance: {}", client.credits()?.balance);

    // In a webhook handler: check the raw body before parsing it.
    let (body, signature, timestamp) = (b"{}".as_slice(), "sha256=00", "0");
    let secret = std::env::var("MAILSFIT_WEBHOOK_SECRET").unwrap_or_default();
    if verify_webhook_signature(body, signature, &secret, timestamp, WEBHOOK_TOLERANCE).is_err() {
        println!("rejected an unsigned delivery, as expected");
    }
    Ok(())
}
