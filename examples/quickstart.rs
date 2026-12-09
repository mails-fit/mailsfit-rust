//! Verifies an address, verifies a one-row list and prints the results CSV.
//!
//! ```sh
//! MAILSFIT_API_KEY=mf_live_... cargo run --example quickstart -- jane@example.com
//! ```

use mailsfit::{Client, CreateListParams, Error};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let email = std::env::args().nth(1).ok_or("usage: quickstart <email>")?;
    let client = Client::from_env()?;

    match client.verify(&email, &Default::default()).await {
        Ok(v) => println!("{email}: {:?} ({:?}, score {:?})", v.status, v.reason, v.score),
        Err(Error::InsufficientCredits(_)) => return Err("out of credits: add some at https://mails.fit".into()),
        Err(e) => return Err(e.into()),
    }

    let list = client
        .lists()
        .create(&CreateListParams {
            emails: vec![email],
            name: Some("quickstart".into()),
            ..Default::default()
        })
        .await?;
    let list = client.lists().wait_until_done(&list.id, &Default::default()).await?;
    let mut csv = client.lists().download_stream(&list.id, None).await?;
    while let Some(chunk) = csv.next_chunk().await? {
        print!("{}", String::from_utf8_lossy(&chunk));
    }
    Ok(())
}
