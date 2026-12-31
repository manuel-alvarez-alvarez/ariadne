//! Writes the price snapshot the daemon ships again, from models.dev:
//! `cargo run -p ariadne-daemon --example price-snapshot` (model-prices).

use anyhow::Result;
use chrono::{SecondsFormat, Utc};

use ariadne_daemon::acp_discovery::{HttpsFetch, IndexFetch};
use ariadne_daemon::prices::{SOURCE_URL, snapshot_of};
use ariadne_daemon::timeouts::Timeouts;

#[tokio::main]
async fn main() -> Result<()> {
    let document = HttpsFetch
        .fetch(SOURCE_URL, Timeouts::default().price_download)
        .await?;
    let taken_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/models-dev/prices.json");
    std::fs::write(path, snapshot_of(&document, &taken_at)?)?;
    println!("wrote {path}");
    Ok(())
}
