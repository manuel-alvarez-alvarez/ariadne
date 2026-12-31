//! A stub AI gateway: what it lists on `GET /v1/models`, and how a harness
//! selects its decision model for the `ai` permission mode
//! (the-ai-permission-mode, ai-gateways).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::http::StatusCode;
use axum::routing::{MethodRouter, get};
use serde_json::{Value, json};

use super::{Harness, put_json};

/// The model the stub lists as a decision model.
pub(crate) const MODEL: &str = "d3-stub";
/// The model the stub lists as something else.
pub(crate) const CHAT_MODEL: &str = "chat-stub";
/// The key [`select`] registers the stub with.
pub(crate) const KEY: &str = "stub-key";

/// What `GET /v1/models` answers: one decision model and one chat model.
pub(crate) fn listing<S: Clone + Send + Sync + 'static>() -> MethodRouter<S> {
    get(|| async { axum::Json(models()) })
}

fn models() -> Value {
    json!({"object": "list", "data": [
        {"id": MODEL, "model_type": "decision"},
        {"id": CHAT_MODEL, "model_type": "llm"},
    ]})
}

/// A gateway that lists models and answers nothing else.
pub(crate) struct Listing {
    pub(crate) base_url: String,
    asked: Arc<AtomicUsize>,
    /// A read of the models answers only once it can take this.
    gate: Arc<tokio::sync::Mutex<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl Listing {
    pub(crate) async fn start() -> Self {
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let gate = Arc::new(tokio::sync::Mutex::new(()));
        let held = gate.clone();
        let app = axum::Router::new().route(
            "/v1/models",
            get(move || async move {
                count.fetch_add(1, Ordering::SeqCst);
                drop(held.lock().await);
                axum::Json(models())
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base_url,
            asked,
            gate,
            task,
        }
    }

    /// How many times the models were read.
    pub(crate) fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }

    /// Hold every read of the models until the guard is dropped.
    pub(crate) async fn hold(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.gate.lock().await
    }

    /// Answer nothing from now on.
    pub(crate) async fn stop(&mut self) {
        self.task.abort();
        let _ = (&mut self.task).await;
    }
}

impl Drop for Listing {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Register the gateway at `base_url` as `stub`, with [`KEY`].
pub(crate) async fn register(h: &Harness, base_url: &str) {
    let _: Value = h
        .json(
            put_json(
                "/v1/ai-gateways/stub",
                json!({"base_url": base_url, "api_key": KEY}),
            ),
            StatusCode::OK,
        )
        .await;
}

/// Register the gateway at `base_url`, select its decision model, and turn
/// the AI permission model on.
pub(crate) async fn select(h: &Harness, base_url: &str) {
    register(h, base_url).await;
    let _: Value = h
        .json(
            put_json(
                "/v1/permissions/ai",
                json!({"enabled": true, "gateway": "stub", "model": MODEL}),
            ),
            StatusCode::OK,
        )
        .await;
}

/// Make `model` of the gateway `stub` the default decision model, or clear
/// the default with `None`.
pub(crate) async fn set_default(h: &Harness, model: Option<&str>) {
    let gateway = model.map(|_| "stub");
    let _: Value = h
        .json(
            put_json(
                "/v1/decision-model",
                json!({"gateway": gateway, "model": model}),
            ),
            StatusCode::OK,
        )
        .await;
}
