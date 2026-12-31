//! The custom [`PushMetricExporter`] that writes every point the
//! `PeriodicReader` collects into the telemetry store, decomposing a
//! histogram into the Prometheus `_bucket`/`_sum`/`_count` series the
//! store expects (`ariadne_store::telemetry`'s own doc comment), and
//! counts the batch on `ariadne.telemetry.records`.

use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, SecondsFormat, Utc};
use opentelemetry::Key;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::metrics::Temporality;
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData, ResourceMetrics};
use opentelemetry_sdk::metrics::exporter::PushMetricExporter;

use ariadne_store::telemetry::{MetricKind, MetricPoint, TelemetryStore};

use super::convert::metric_labels_to_json;

#[derive(Debug)]
pub(super) struct StoreMetricExporter {
    store: TelemetryStore,
    /// The counter series in USD that this process has exported.
    started: Mutex<HashSet<SeriesKey>>,
}

/// A series by its name and its labels, in one order.
type SeriesKey = (String, BTreeMap<String, String>);

fn series_key(point: &MetricPoint) -> SeriesKey {
    let labels = point.labels.as_object().into_iter().flatten();
    let labels = labels
        .map(|(key, value)| (key.clone(), value.to_string()))
        .collect();
    (point.name.clone(), labels)
}

impl StoreMetricExporter {
    pub(super) fn new(store: TelemetryStore) -> Self {
        Self {
            store,
            started: Mutex::default(),
        }
    }

    /// The points of money that this process exports for the first time with
    /// a value. A counter in USD was zero until now, and the store is to hold
    /// that zero, so that `increase()` counts the first charge.
    fn starts(&self, points: &[MetricPoint]) -> Vec<MetricPoint> {
        let started = self.started.lock().expect("started counters lock");
        points
            .iter()
            .filter(|point| point.kind == MetricKind::Counter && point.value != 0.0)
            .filter(|point| point.unit.as_deref() == Some("USD"))
            .filter(|point| !started.contains(&series_key(point)))
            .cloned()
            .collect()
    }
}

fn system_time_to_rfc3339(time: SystemTime) -> String {
    DateTime::<Utc>::from(time).to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// A metric data point's numeric value, whichever of `f64`/`u64`/`i64` the
/// instrument records it as.
trait AsF64: Copy {
    fn as_f64(self) -> f64;
}
impl AsF64 for f64 {
    fn as_f64(self) -> f64 {
        self
    }
}
impl AsF64 for u64 {
    fn as_f64(self) -> f64 {
        self as f64
    }
}
impl AsF64 for i64 {
    fn as_f64(self) -> f64 {
        self as f64
    }
}

/// Put the resource's service name on a point's labels under
/// [`super::RESOURCE_SERVICE_LABEL`], after its attributes, so the resource
/// always wins. An attribute that already uses that key moves to an
/// `exported_` key that is free, so no attribute value is lost.
fn stamp_service(labels: &mut serde_json::Value, service: &str) {
    let Some(object) = labels.as_object_mut() else {
        return;
    };
    if let Some(attribute) = object.remove(super::RESOURCE_SERVICE_LABEL) {
        let moved = super::exported_key(super::RESOURCE_SERVICE_LABEL, |key| {
            object.contains_key(key)
        });
        object.insert(moved, attribute);
    }
    object.insert(
        super::RESOURCE_SERVICE_LABEL.to_string(),
        serde_json::Value::String(service.to_string()),
    );
}

fn non_empty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

/// Expand one instrument's aggregated data into the flat points the store
/// writes: one per gauge/sum data point, three per histogram bucket plus
/// its `_sum` and `_count`. Each point takes `ts`, the one time of the export:
/// the store reads the points of one time as one export (telemetry, "Export of
/// one writer").
fn collect_points<T: AsF64>(
    ts: &str,
    name: &str,
    description: &str,
    unit: &str,
    data: &MetricData<T>,
    out: &mut Vec<MetricPoint>,
) {
    let unit = non_empty(unit);
    let description = non_empty(description);
    match data {
        MetricData::Gauge(gauge) => {
            for point in gauge.data_points() {
                out.push(MetricPoint {
                    name: name.to_string(),
                    kind: MetricKind::Gauge,
                    unit: unit.clone(),
                    description: description.clone(),
                    labels: metric_labels_to_json(point.attributes()),
                    timestamp: ts.to_string(),
                    value: point.value().as_f64(),
                });
            }
        }
        MetricData::Sum(sum) => {
            for point in sum.data_points() {
                out.push(MetricPoint {
                    name: name.to_string(),
                    kind: MetricKind::Counter,
                    unit: unit.clone(),
                    description: description.clone(),
                    labels: metric_labels_to_json(point.attributes()),
                    timestamp: ts.to_string(),
                    value: point.value().as_f64(),
                });
            }
        }
        MetricData::Histogram(histogram) => {
            for point in histogram.data_points() {
                let labels = metric_labels_to_json(point.attributes());
                let bounds: Vec<f64> = point.bounds().collect();
                let mut cumulative = 0u64;
                for (i, bucket_count) in point.bucket_counts().enumerate() {
                    cumulative += bucket_count;
                    let le = bounds
                        .get(i)
                        .map(|bound| bound.to_string())
                        .unwrap_or_else(|| "+Inf".to_string());
                    let mut bucket_labels = labels.clone();
                    if let Some(object) = bucket_labels.as_object_mut() {
                        object.insert("le".to_string(), serde_json::Value::String(le));
                    }
                    out.push(MetricPoint {
                        name: format!("{name}_bucket"),
                        kind: MetricKind::Counter,
                        unit: unit.clone(),
                        description: description.clone(),
                        labels: bucket_labels,
                        timestamp: ts.to_string(),
                        value: cumulative as f64,
                    });
                }
                out.push(MetricPoint {
                    name: format!("{name}_sum"),
                    kind: MetricKind::Counter,
                    unit: unit.clone(),
                    description: description.clone(),
                    labels: labels.clone(),
                    timestamp: ts.to_string(),
                    value: point.sum().as_f64(),
                });
                out.push(MetricPoint {
                    name: format!("{name}_count"),
                    kind: MetricKind::Counter,
                    unit: unit.clone(),
                    description: description.clone(),
                    labels,
                    timestamp: ts.to_string(),
                    value: point.count() as f64,
                });
            }
        }
        // Not instrumented anywhere in this build; nothing to decompose.
        MetricData::ExponentialHistogram(_) => {}
    }
}

impl PushMetricExporter for StoreMetricExporter {
    async fn export(&self, metrics: &ResourceMetrics) -> OTelSdkResult {
        let service = metrics
            .resource()
            .get(&Key::new("service.name"))
            .map(|v| v.as_str().into_owned());

        let ts = system_time_to_rfc3339(SystemTime::now());
        let mut points = Vec::new();
        for scope_metrics in metrics.scope_metrics() {
            for metric in scope_metrics.metrics() {
                match metric.data() {
                    AggregatedMetrics::F64(data) => collect_points(
                        &ts,
                        metric.name(),
                        metric.description(),
                        metric.unit(),
                        data,
                        &mut points,
                    ),
                    AggregatedMetrics::U64(data) => collect_points(
                        &ts,
                        metric.name(),
                        metric.description(),
                        metric.unit(),
                        data,
                        &mut points,
                    ),
                    AggregatedMetrics::I64(data) => collect_points(
                        &ts,
                        metric.name(),
                        metric.description(),
                        metric.unit(),
                        data,
                        &mut points,
                    ),
                }
            }
        }

        let count = points.len() as u64;
        if count == 0 {
            return Ok(());
        }
        let service_name = service.as_deref().unwrap_or("ariadned");
        for point in &mut points {
            stamp_service(&mut point.labels, service_name);
        }
        let store = self.store.clone();
        let starts = self.starts(&points);
        let keys: Vec<SeriesKey> = starts.iter().map(series_key).collect();
        super::export(async move { store.write_metrics_from_zero(&points, &starts).await })?;
        self.started
            .lock()
            .expect("started counters lock")
            .extend(keys);

        super::record_pipeline_count("metric", service.as_deref().unwrap_or("ariadned"), count);
        Ok(())
    }

    fn force_flush(&self) -> OTelSdkResult {
        Ok(())
    }

    fn shutdown_with_timeout(&self, _timeout: Duration) -> OTelSdkResult {
        Ok(())
    }

    fn temporality(&self) -> Temporality {
        Temporality::Cumulative
    }
}

#[cfg(test)]
mod tests {
    use ariadne_store::telemetry::TimeRange;
    use opentelemetry::metrics::MeterProvider;
    use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_resource_service_wins_and_a_colliding_attribute_moves_aside() {
        let mut plain = json!({"seat": "agent"});
        stamp_service(&mut plain, "worker");
        assert_eq!(
            plain,
            json!({"seat": "agent", "__resource_service_name__": "worker"})
        );

        let mut colliding = json!({
            "__resource_service_name__": "spoofed",
            "exported___resource_service_name__": "older",
        });
        stamp_service(&mut colliding, "worker");
        assert_eq!(
            colliding,
            json!({
                "__resource_service_name__": "worker",
                "exported___resource_service_name__": "older",
                "exported_exported___resource_service_name__": "spoofed",
            })
        );
    }

    /// Each instrument has a collection time of its own in the SDK. The store
    /// reads the points of one time as one export, so two times would end
    /// each series at each export.
    #[tokio::test]
    async fn every_instrument_of_one_export_has_the_same_time() {
        let dir = tempfile::tempdir().unwrap();
        let store = TelemetryStore::open(dir.path().join("telemetry.db"))
            .await
            .unwrap();
        let reader = PeriodicReader::builder(StoreMetricExporter::new(store.clone())).build();
        let provider = SdkMeterProvider::builder().with_reader(reader).build();
        let meter = provider.meter("test");
        // Many instruments, so their collections cross a millisecond.
        for n in 0..2000 {
            meter
                .u64_counter(format!("counter_{n}"))
                .build()
                .add(1, &[]);
        }
        // Kept until the read: dropping the provider exports once more.
        let _provider = tokio::task::spawn_blocking(move || {
            provider.force_flush().unwrap();
            provider
        })
        .await
        .unwrap();

        let mut times = std::collections::BTreeSet::new();
        for series in store.list_series(&[]).await.unwrap() {
            let range = TimeRange {
                since: "2000-01-01T00:00:00Z".into(),
                until: "2999-01-01T00:00:00Z".into(),
            };
            for sample in store.read_samples(&series.id, range).await.unwrap() {
                times.insert(sample.ts);
            }
        }
        assert_eq!(times.len(), 1, "{times:?}");
    }

    /// `increase()` reads the change between two samples, so a cost that a
    /// model records once needs the zero it started from. A second exporter
    /// is a restarted process: its counter starts from zero again, also where
    /// it reaches the value the store holds. Other counters get no zero.
    #[tokio::test]
    async fn a_counter_in_usd_reads_zero_just_before_its_first_export() {
        let dir = tempfile::tempdir().unwrap();
        let store = TelemetryStore::open(dir.path().join("telemetry.db"))
            .await
            .unwrap();
        for _process in 0..2 {
            let reader = PeriodicReader::builder(StoreMetricExporter::new(store.clone())).build();
            let provider = SdkMeterProvider::builder().with_reader(reader).build();
            let meter = provider.meter("test");
            meter
                .f64_counter("spend")
                .with_unit("USD")
                .build()
                .add(1.5, &[]);
            meter.u64_counter("calls").build().add(1, &[]);
            tokio::task::spawn_blocking(move || {
                provider.force_flush().unwrap();
                provider.force_flush().unwrap();
            })
            .await
            .unwrap();
        }

        let mut read = std::collections::BTreeMap::new();
        for series in store.list_series(&[]).await.unwrap() {
            let range = TimeRange {
                since: "2000-01-01T00:00:00Z".into(),
                until: "2999-01-01T00:00:00Z".into(),
            };
            let samples = store.read_samples(&series.id, range).await.unwrap();
            read.insert(series.name, samples);
        }
        let values =
            |name: &str| -> Vec<f64> { read[name].iter().map(|sample| sample.value).collect() };
        let spend = values("spend");
        assert_eq!(spend.first(), Some(&0.0), "{spend:?}");
        assert_eq!(spend.iter().filter(|value| **value == 0.0).count(), 2);
        assert!(spend.windows(2).any(|pair| pair == [0.0, 1.5]));
        assert_eq!(spend.last(), Some(&1.5), "{spend:?}");
        assert!(!values("calls").contains(&0.0), "{:?}", values("calls"));
    }
}
