//! The daemon's OpenTelemetry pipeline (033): the daemon's own `tracing`
//! events and recorded metrics flow through the OpenTelemetry SDK to the
//! telemetry store, rather than through a store call of their own. Bridges
//! `tracing` into an [`SdkLoggerProvider`] and sets an [`SdkMeterProvider`]
//! as the global one, so a later task records through
//! [`opentelemetry::global::meter`].
//!
//! The batch log processor and the metrics `PeriodicReader` each run on
//! their own plain thread. The two exporters finish their SQLite futures on
//! one small runtime of their own ([`export`]), so flushing from the
//! daemon's Tokio thread cannot wait on work that needs that same thread.

mod bridge;
mod convert;
mod logs_exporter;
mod metrics_exporter;
pub mod retention;
mod stream;

use std::sync::OnceLock;

use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider};

use ariadne_store::telemetry::TelemetryStore;

use logs_exporter::StoreLogExporter;
use metrics_exporter::StoreMetricExporter;

pub use stream::LogStream;
pub(crate) use stream::StreamedLog;

/// `service.name` every log and metric this daemon produces carries.
const SERVICE_NAME: &str = "ariadned";

/// Owns the two SDK providers so the daemon can shut them down on exit,
/// flushing whatever the last batch had not sent yet. A clone is a handle on
/// the same two providers.
#[derive(Clone)]
pub struct Telemetry {
    logger_provider: SdkLoggerProvider,
    meter_provider: SdkMeterProvider,
    incidents: std::sync::Arc<
        std::sync::Mutex<Option<tokio::sync::mpsc::Sender<ariadne_store::telemetry::NewLogRecord>>>,
    >,
}

/// Build the pipeline. Returns the [`Telemetry`] handle — [`Telemetry::log_layer`]
/// is the `tracing_subscriber` layer to register alongside the daemon's
/// `fmt` layer, and [`Telemetry::shutdown`] flushes both providers on exit —
/// and the [`LogStream`] `/v1/logs/stream` follows.
///
pub fn init(store: TelemetryStore, service_version: &str) -> (Telemetry, LogStream) {
    let resource = Resource::builder()
        .with_service_name(SERVICE_NAME)
        .with_attribute(KeyValue::new(
            "service.version",
            service_version.to_string(),
        ))
        .build();

    let log_stream = LogStream::new();
    let log_exporter = StoreLogExporter::new(store.clone(), log_stream.clone());
    let incidents = log_exporter.incidents.clone();
    let logger_provider = SdkLoggerProvider::builder()
        .with_resource(resource.clone())
        .with_batch_exporter(log_exporter)
        .build();

    let metric_exporter = StoreMetricExporter::new(store);
    let reader = PeriodicReader::builder(metric_exporter).build();
    let meter_provider = SdkMeterProvider::builder()
        .with_resource(resource)
        .with_reader(reader)
        .with_view(crate::metrics::view)
        .build();
    opentelemetry::global::set_meter_provider(meter_provider.clone());

    (
        Telemetry {
            logger_provider,
            meter_provider,
            incidents,
        },
        log_stream,
    )
}

impl Telemetry {
    /// Drain generic records on the daemon runtime, independently of telemetry export.
    pub fn capture_watchdog_logs(&self, store: ariadne_store::Store) {
        let (sender, mut receiver) =
            tokio::sync::mpsc::channel::<ariadne_store::telemetry::NewLogRecord>(1024);
        *self.incidents.lock().unwrap_or_else(|e| e.into_inner()) = Some(sender);
        let failures = store.clone();
        let writer = async move {
            while let Some(mut record) = receiver.recv().await {
                if !store.watchdog_enabled() {
                    continue;
                }
                let file = record
                    .attributes
                    .get("code.file.path")
                    .or_else(|| record.attributes.get("code.filepath"))
                    .or_else(|| record.attributes.get("ariadne.internal.file"));
                let line = record
                    .attributes
                    .get("code.line.number")
                    .or_else(|| record.attributes.get("code.lineno"))
                    .or_else(|| record.attributes.get("ariadne.internal.line"));
                let location = match (file.and_then(|v| v.as_str()), line) {
                    (Some(file), Some(line)) => format!("{file}:{line}"),
                    _ => record.target.clone().unwrap_or_default(),
                };
                if let Some(attrs) = record.attributes.as_object_mut() {
                    attrs.remove("ariadne.internal.file");
                    attrs.remove("ariadne.internal.line");
                }
                let evidence = serde_json::json!({"level":record.severity_text,"target":record.target,
                    "message":ariadne_api::logs::render_message(record.body.as_deref(), &record.attributes)});
                if let Err(error) = store
                    .observe_watchdog_incident(
                        "log",
                        &serde_json::json!({"type":"location","id":location,"label":location}),
                        &format!("log:{location}"),
                        &evidence,
                    )
                    .await
                {
                    store.watchdog_incident_code_error(Some(error.to_string()));
                }
            }
        };
        tokio::spawn(async move {
            use futures_util::FutureExt;
            if std::panic::AssertUnwindSafe(writer)
                .catch_unwind()
                .await
                .is_err()
            {
                failures
                    .watchdog_incident_code_error(Some("Generic incident writer stopped.".into()));
            }
        });
    }

    /// A fresh bridge layer over the same logger provider. A
    /// `tracing_subscriber::registry()` takes a layer by value, so this is
    /// callable more than once: the daemon makes one at startup, and a test
    /// harness that installs a thread-local subscriber per test
    /// (`tracing::subscriber::set_default`) makes a fresh one each time.
    pub fn log_layer<S: tracing::Subscriber>(&self) -> impl tracing_subscriber::Layer<S> {
        bridge::LogBridge::new(&self.logger_provider)
    }

    /// Export whatever is queued right now, without waiting for the batch
    /// timer or a full queue. For a test that wants its tracing event (and
    /// the pipeline counter it moves) visible immediately rather than
    /// polling `eventually` through the schedule delay.
    pub fn flush(&self) {
        if let Err(error) = self.logger_provider.force_flush() {
            tracing::warn!(%error, "could not flush the telemetry log pipeline");
        }
        if let Err(error) = self.meter_provider.force_flush() {
            tracing::warn!(%error, "could not flush the telemetry metric pipeline");
        }
    }

    /// Flush and shut both providers down, so the last batch of logs and
    /// metrics still reaches the store before the daemon exits. Blocking —
    /// each provider joins its own background thread — so call this from a
    /// context that can afford to block, such as just before `main` returns.
    pub fn shutdown(&self) {
        if let Err(error) = self.logger_provider.shutdown() {
            tracing::warn!(%error, "could not shut down the telemetry log pipeline cleanly");
        }
        if let Err(error) = self.meter_provider.shutdown() {
            tracing::warn!(%error, "could not shut down the telemetry metric pipeline cleanly");
        }
    }
}

/// The label key each stored metric point carries its resource's
/// `service.name` under. The `__` prefix is Prometheus's reserved one, so no
/// conventional attribute takes it; the metric exporter moves aside an
/// attribute that does, and the query routes (034) read the service from
/// this key alone.
pub(crate) const RESOURCE_SERVICE_LABEL: &str = "__resource_service_name__";

/// `key` with `exported_` added until `taken` holds no such key: where a
/// label that must not be overwritten moves to, the Prometheus way.
pub(crate) fn exported_key(key: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut moved = format!("exported_{key}");
    while taken(&moved) {
        moved = format!("exported_{moved}");
    }
    moved
}

/// Run an exporter's store write to its end, on the exporters' own runtime.
///
/// The batch log processor and the metric reader call their exporter on
/// threads of their own, and a flush can block the daemon thread a daemon
/// task would answer on, so the write cannot run on the daemon's runtime. It
/// runs on one runtime the two exporters share for the life of the process,
/// not on one built and dropped per export: a pool returns each connection
/// on a task spawned on the runtime that dropped it, and a runtime dropped
/// with that task still waiting kept the telemetry store's one write
/// connection from ever coming back, so the next export waited out its
/// timeout.
fn export<T>(
    write: impl std::future::Future<Output = ariadne_store::Result<T>> + Send,
) -> Result<T, opentelemetry_sdk::error::OTelSdkError>
where
    T: Send,
{
    static EXPORTS: OnceLock<std::io::Result<tokio::runtime::Runtime>> = OnceLock::new();
    let internal = |e: String| opentelemetry_sdk::error::OTelSdkError::InternalFailure(e);
    let runtime = EXPORTS
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("telemetry-export")
                .enable_all()
                .build()
        })
        .as_ref()
        .map_err(|e| internal(e.to_string()))?;
    runtime.block_on(write).map_err(|e| internal(e.to_string()))
}

static TELEMETRY_RECORDS: OnceLock<Counter<u64>> = OnceLock::new();

/// Count `count` records of `signal` (`"log"` or `"metric"`) as exported,
/// on `ariadne.telemetry.records` — the one metric this task proves the
/// pipeline with. Recorded through the global meter, so it is itself
/// collected and written the same way as any later task's own metrics.
fn record_pipeline_count(signal: &'static str, service: &str, count: u64) {
    let counter = TELEMETRY_RECORDS.get_or_init(|| {
        opentelemetry::global::meter(SERVICE_NAME)
            .u64_counter("ariadne.telemetry.records")
            .with_description("Log and metric records written through the telemetry pipeline.")
            .build()
    });
    counter.add(
        count,
        &[
            KeyValue::new("signal", signal),
            KeyValue::new("service", service.to_string()),
        ],
    );
}
