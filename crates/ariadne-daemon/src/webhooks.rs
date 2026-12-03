//! The public ingress has a separate port and only two authenticated routes (027).
use crate::{config::Config, forge::poll::ForgePoll};
use ariadne_store::Store;
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::{net::SocketAddr, sync::Arc};
use tokio::{net::TcpListener, sync::watch};

/// The tunnel writes the current URL, or None when public ingress is unavailable.
#[derive(Clone)]
pub struct WebhookUrl(watch::Sender<Public>);
/// The public URL, or why there is none: the reason becomes each hook's error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Public {
    pub(crate) url: Option<String>,
    pub(crate) why: Option<String>,
    pub(crate) route: Route,
}
/// Where a hook URL puts the listener's route.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Route {
    /// After the public URL's path: a proxy forwards the path as it is.
    #[default]
    Path,
    /// In the `route` query parameter: a smee.io channel serves its own path
    /// only, and hands the query to the tunnel with each delivery (027).
    Query,
}
impl Public {
    /// The URL a hook of `kind` for `repository_id` registers, where there is one.
    pub(crate) fn hook(&self, kind: &str, repository_id: &str) -> Option<String> {
        let url = self.url.as_deref()?;
        let route = format!("/webhooks/{kind}/{repository_id}");
        Some(match self.route {
            Route::Path => format!("{}{route}", url.trim_end_matches('/')),
            Route::Query => format!("{url}?route={route}"),
        })
    }
}
impl WebhookUrl {
    pub(crate) fn new(url: Option<String>) -> Self {
        Self(
            watch::channel(Public {
                url,
                why: None,
                route: Route::Path,
            })
            .0,
        )
    }
    pub fn set(&self, url: Option<String>) {
        self.0.send_replace(Public {
            url,
            why: None,
            route: Route::Path,
        });
    }
    /// Publish a smee.io channel's URL: each hook names its route in the query.
    pub(crate) fn set_channel(&self, url: String) {
        self.0.send_replace(Public {
            url: Some(url),
            why: None,
            route: Route::Query,
        });
    }
    /// Withdraw the URL and name the reason, once per change.
    pub(crate) fn withdraw(&self, why: Option<String>) {
        let next = Public {
            url: None,
            why,
            route: Route::Path,
        };
        self.0.send_if_modified(|current| {
            let changed = *current != next;
            *current = next.clone();
            changed
        });
    }
    pub(crate) fn subscribe(&self) -> watch::Receiver<Public> {
        self.0.subscribe()
    }
}

/// Keep this handle alive for as long as the ingress should serve requests.
#[derive(Clone)]
pub struct WebhookListen(Arc<Listener>);
struct Listener {
    address: SocketAddr,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl WebhookListen {
    pub async fn bind(cfg: &Config, store: Store, poll: ForgePoll) -> std::io::Result<Self> {
        let listener = TcpListener::bind(
            cfg.webhook_listen
                .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 0))),
        )
        .await?;
        let address = listener.local_addr()?;
        crate::watchdog::typed::background(&store, "webhook_listener", None).await;
        tracing::info!(%address, "webhook listener enabled");
        let router = Router::new()
            .route("/webhooks/github/{repository_id}", post(github))
            .layer(DefaultBodyLimit::max(1024 * 1024))
            .layer(axum::middleware::from_fn_with_state(
                store.clone(),
                record_refusal,
            ))
            .with_state(Ingress {
                store: store.clone(),
                poll,
            });
        let task = tokio::spawn(async move {
            use futures_util::FutureExt;
            use std::future::IntoFuture;
            let result = std::panic::AssertUnwindSafe(axum::serve(listener, router).into_future())
                .catch_unwind()
                .await;
            let error = match result {
                Ok(Err(error)) => error.to_string(),
                Ok(Ok(())) => "Webhook listener stopped.".into(),
                Err(_) => "Webhook listener panicked.".into(),
            };
            tracing::error!(incident="background_loop_failed", %error, "webhook listener stopped");
            crate::watchdog::typed::background(&store, "webhook_listener", Some(error)).await;
        });
        Ok(Self(Arc::new(Listener { address, task })))
    }
    pub fn address(&self) -> SocketAddr {
        self.0.address
    }
}
#[derive(Clone)]
struct Ingress {
    store: Store,
    poll: ForgePoll,
}
// Observe the response outside extraction, which can refuse the body first.
async fn record_refusal(
    State(store): State<Store>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let id = request
        .uri()
        .path()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let response = next.run(request).await;
    if matches!(
        response.status(),
        StatusCode::UNAUTHORIZED | StatusCode::PAYLOAD_TOO_LARGE
    ) {
        tracing::warn!(incident = "webhook_refused", repository = %id, status = %response.status(), "webhook delivery refused");
        if let Err(error) =
            crate::watchdog::webhook_refused(&store, &id, response.status().as_u16()).await
        {
            store.watchdog_incident_code_error(Some(error.to_string()));
        }
    }
    response
}

async fn github(
    State(state): State<Ingress>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    deliver(state, id, headers, body, "github").await
}
async fn deliver(
    state: Ingress,
    id: String,
    headers: HeaderMap,
    body: Bytes,
    kind: &str,
) -> StatusCode {
    let status = accept(state.clone(), id.clone(), headers, body, kind).await;
    crate::metrics::record_webhook(match status {
        StatusCode::ACCEPTED => "accepted",
        StatusCode::UNAUTHORIZED => "refused",
        _ => "failed",
    });
    status
}

/// Check one delivery and wake the repository's fetch on a real event.
async fn accept(
    state: Ingress,
    id: String,
    headers: HeaderMap,
    body: Bytes,
    kind: &str,
) -> StatusCode {
    let row = match state.store.forge_integration(&id).await {
        Ok(Some(row)) if row.enabled && row.kind == kind => row,
        Ok(_) => return StatusCode::UNAUTHORIZED,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
    };
    let Some(secret) = row.webhook_secret.as_deref() else {
        return StatusCode::UNAUTHORIZED;
    };
    let valid = headers
        .get("X-Hub-Signature-256")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("sha256="))
        .and_then(|s| hex::decode(s).ok())
        .is_some_and(|signature| {
            let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
                .expect("HMAC accepts every key size");
            mac.update(&body);
            mac.verify_slice(&signature).is_ok()
        });
    if !valid {
        return StatusCode::UNAUTHORIZED;
    }
    match state.store.webhook_delivered(&id, secret).await {
        Ok(true) => {}
        Ok(false) => return StatusCode::UNAUTHORIZED,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
    }
    if headers
        .get("X-Github-Event")
        .is_none_or(|value| value != "ping")
    {
        state.poll.wake(&id);
    }
    StatusCode::ACCEPTED
}
