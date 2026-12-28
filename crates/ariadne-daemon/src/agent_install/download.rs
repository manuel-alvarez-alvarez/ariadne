//! The download of an agent archive: HTTPS only, on every redirect too.

use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use futures_util::StreamExt as _;
use futures_util::future::BoxFuture;
use futures_util::stream::{self, BoxStream};
use sha2::{Digest as _, Sha256};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use super::{Failure, Reporter};

/// The redirects that one download follows, the common limit of HTTP
/// clients.
const MAX_REDIRECTS: usize = 10;

/// How the bytes of an archive are fetched. [`HttpsArchives`] is the only
/// implementation a daemon runs on. A test gives its own, so that what it
/// proves is the handling here — the schemes, the redirects, the limits —
/// without a TLS server.
#[doc(hidden)]
pub trait ArchiveFetch: Send + Sync {
    /// One `GET` of `url`, which follows no redirect.
    fn get<'a>(&'a self, url: &'a str) -> BoxFuture<'a, Result<ArchiveResponse>>;
}

/// The answer to one `GET`.
#[doc(hidden)]
pub struct ArchiveResponse {
    pub status: u16,
    /// The `Location` of a redirect.
    pub location: Option<String>,
    /// The length that the server gives, where it gives one.
    pub length: Option<u64>,
    pub body: BoxStream<'static, Result<Vec<u8>>>,
}

/// The production [`ArchiveFetch`].
pub(crate) struct HttpsArchives;

impl ArchiveFetch for HttpsArchives {
    fn get<'a>(&'a self, url: &'a str) -> BoxFuture<'a, Result<ArchiveResponse>> {
        Box::pin(async move {
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .https_only(true)
                .build()?;
            let response = client.get(url).send().await?;
            Ok(ArchiveResponse {
                status: response.status().as_u16(),
                location: response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_string),
                length: response.content_length(),
                body: stream::unfold(response, |mut response| async move {
                    let chunk = response.chunk().await.transpose()?;
                    Some((chunk.map(|c| c.to_vec()).map_err(Into::into), response))
                })
                .boxed(),
            })
        })
    }
}

/// Download `url` into the new file `to`, and answer the SHA-256 of its
/// bytes in lowercase hex. It fails when no byte arrives for `stall`, and
/// past `limit` bytes.
pub(super) async fn download(
    fetch: &dyn ArchiveFetch,
    url: &str,
    to: &Path,
    limit: u64,
    stall: Duration,
    stop: &CancellationToken,
    reporter: &dyn Reporter,
) -> Result<String, Failure> {
    let transfer = async {
        let mut response = follow(fetch, url, stall).await?;
        let too_large = || Failure::failed("archive is larger than 500 MiB");
        if response.length.is_some_and(|length| length > limit) {
            return Err(too_large());
        }
        let mut file = std::fs::File::create_new(to)?;
        let mut sum = Sha256::new();
        let mut received = 0u64;
        reporter.received(received, response.length).await;
        while let Some(chunk) = within(stall, response.body.next()).await? {
            let chunk = chunk.map_err(broken)?;
            received += chunk.len() as u64;
            if received > limit {
                return Err(too_large());
            }
            sum.update(&chunk);
            file.write_all(&chunk)?;
            reporter.received(received, response.length).await;
        }
        Ok(hex::encode(sum.finalize()))
    };
    tokio::select! {
        biased;
        () = stop.cancelled() => Err(Failure::Stopped),
        done = transfer => done,
    }
}

async fn follow(
    fetch: &dyn ArchiveFetch,
    url: &str,
    stall: Duration,
) -> Result<ArchiveResponse, Failure> {
    let mut current = https(url, None)?;
    for _ in 0..=MAX_REDIRECTS {
        let response = within(stall, fetch.get(current.as_str()))
            .await?
            .map_err(broken)?;
        match (response.status, &response.location) {
            (200, _) => return Ok(response),
            (301 | 302 | 303 | 307 | 308, Some(location)) => {
                current = https(location, Some(&current))?;
            }
            (status, _) => {
                return Err(Failure::Failed(format!("download failed: status {status}")));
            }
        }
    }
    Err(Failure::failed("too many redirects"))
}

/// Parse `url`, relative to `base` where it is a redirect. Only HTTPS
/// passes: many targets have no checksum, so the transport is their only
/// protection.
fn https(url: &str, base: Option<&reqwest::Url>) -> Result<reqwest::Url, Failure> {
    let parsed = match base {
        Some(base) => base.join(url),
        None => reqwest::Url::parse(url),
    }
    .map_err(|error| Failure::Failed(format!("download failed: {error}")))?;
    if parsed.scheme() != "https" {
        return Err(Failure::failed("download needs HTTPS"));
    }
    Ok(parsed)
}

async fn within<T>(stall: Duration, next: impl Future<Output = T>) -> Result<T, Failure> {
    timeout(stall, next)
        .await
        .map_err(|_| Failure::failed("download stopped"))
}

fn broken(error: anyhow::Error) -> Failure {
    Failure::Failed(format!("download failed: {error:#}"))
}
