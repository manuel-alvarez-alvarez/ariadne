//! Bridge tracing events into logs, with separate call-site metadata.
use opentelemetry::logs::{LogRecord, Logger, LoggerProvider, Severity};
use opentelemetry_sdk::logs::{SdkLogger, SdkLoggerProvider};
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer};

pub(super) struct LogBridge(SdkLogger);

impl LogBridge {
    pub(super) fn new(provider: &SdkLoggerProvider) -> Self {
        Self(provider.logger(""))
    }
}

struct Fields<'a, R>(&'a mut R);
impl<R: LogRecord> Visit for Fields<'_, R> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let value = format!("{value:?}");
        if field.name() == "message" {
            self.0.set_body(value.into());
        } else {
            self.0.add_attribute(field.name(), value);
        }
    }
    fn record_error(&mut self, _: &Field, value: &(dyn std::error::Error + 'static)) {
        self.0.add_attribute("exception.message", value.to_string());
    }
    fn record_bytes(&mut self, field: &Field, value: &[u8]) {
        self.0
            .add_attribute(field.name(), opentelemetry::logs::AnyValue::from(value));
    }
    fn record_i128(&mut self, field: &Field, value: i128) {
        if let Ok(value) = i64::try_from(value) {
            self.0.add_attribute(field.name(), value);
        } else {
            self.0.add_attribute(field.name(), value.to_string());
        }
    }
    fn record_u128(&mut self, field: &Field, value: u128) {
        if let Ok(value) = i64::try_from(value) {
            self.0.add_attribute(field.name(), value);
        } else {
            self.0.add_attribute(field.name(), value.to_string());
        }
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.0.set_body(value.to_owned().into());
        } else {
            self.0.add_attribute(field.name(), value.to_owned());
        }
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.0.add_attribute(field.name(), value);
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        if let Ok(value) = i64::try_from(value) {
            self.0.add_attribute(field.name(), value);
        } else {
            self.0.add_attribute(field.name(), value.to_string());
        }
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.add_attribute(field.name(), value);
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.0.add_attribute(field.name(), value);
    }
}
impl<S: tracing::Subscriber> Layer<S> for LogBridge {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        let meta = event.metadata();
        let severity = match *meta.level() {
            tracing::Level::ERROR => Severity::Error,
            tracing::Level::WARN => Severity::Warn,
            tracing::Level::INFO => Severity::Info,
            tracing::Level::DEBUG => Severity::Debug,
            tracing::Level::TRACE => Severity::Trace,
        };
        let mut record = self.0.create_log_record();
        record.set_target(meta.target());
        record.set_event_name(meta.name());
        record.set_severity_number(severity);
        record.set_severity_text(meta.level().as_str());
        if let Some(file) = meta.file() {
            record.add_attribute("ariadne.internal.file", file);
        }
        if let Some(line) = meta.line() {
            record.add_attribute("ariadne.internal.line", i64::from(line));
        }
        event.record(&mut Fields(&mut record));
        self.0.emit(record);
    }
}
