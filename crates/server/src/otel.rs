//! Observability pipeline (architecture D28, story 10.1).
//!
//! * A global `tracing` subscriber: stdout `fmt` logs filtered by `RUST_LOG`
//!   (default `info`), plus — only when `OTEL_EXPORTER_OTLP_ENDPOINT` is
//!   non-empty — an OTLP/HTTP span layer and an OTLP log bridge.
//! * A global [`SdkMeterProvider`] whose Prometheus reader backs `GET /metrics`;
//!   the same provider additionally pushes OTLP metrics when the endpoint is set.
//! * [`observe_request`]: one span, one log event and request metrics per HTTP
//!   request, so a single request is visible in traces, logs and metrics.
//! * One resource identity shared by traces, logs and metrics: `service.name`
//!   (`OTEL_SERVICE_NAME`, default `ideapot-server`), `service.namespace`
//!   (default `ideapot`) and a per-process `service.instance.id` (fresh UUID
//!   unless `OTEL_RESOURCE_ATTRIBUTES` pins one), logged once at startup so
//!   `cargo xtask observe verify --instance` can scope to this process.
//!
//! The OTLP exporters use `http-proto` over a blocking reqwest client on their
//! own export threads; an unreachable endpoint only produces export errors in
//! those threads — the server keeps serving. A configured endpoint whose
//! exporters cannot be built stops startup instead of silently running
//! without export.

use std::{sync::LazyLock, time::Duration};

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use opentelemetry::{
    global,
    metrics::{Counter, Histogram},
    trace::TracerProvider as _,
    Key, KeyValue,
};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_sdk::{
    error::OTelSdkResult,
    logs::SdkLoggerProvider,
    metrics::SdkMeterProvider,
    resource::{EnvResourceDetector, ResourceDetector as _},
    trace::{
        BatchSpanProcessor, SdkTracerProvider, Span as SdkSpan, SpanData, SpanExporter,
        SpanProcessor,
    },
    Resource,
};
use prometheus::{Encoder, Registry, TextEncoder};
use tracing::Instrument;
use tracing_subscriber::{
    filter::filter_fn, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Layer,
};

/// Env key that switches the OTLP exporters on (empty/unset = off).
pub const OTLP_ENDPOINT_ENV: &str = "OTEL_EXPORTER_OTLP_ENDPOINT";

/// Default `service.name`; also the instrumentation scope name.
pub(crate) const SERVICE_NAME: &str = "ideapot-server";
const SERVICE_NAMESPACE: &str = "ideapot";

/// Attribute keys that never leave the process in an exported span: request
/// credentials and the URL parts that can carry them (13.11).
const REDACTED_SPAN_KEYS: [&str; 4] = ["authorization", "cookie", "url.query", "url.full"];

fn drop_redacted(attributes: &mut Vec<KeyValue>) {
    attributes.retain(|attribute| !REDACTED_SPAN_KEYS.contains(&attribute.key.as_str()));
}

/// Wraps the exporting processor and deletes [`REDACTED_SPAN_KEYS`] from the
/// span's attributes, its events' attributes and its links' attributes before
/// the span reaches the exporter. Register only this wrapper: processors
/// registered side by side receive independent span copies, so a redactor
/// beside the exporter would not protect it. Log records are not touched.
#[derive(Debug)]
struct RedactingSpanProcessor<P> {
    next: P,
}

impl<P: SpanProcessor> SpanProcessor for RedactingSpanProcessor<P> {
    fn on_start(&self, span: &mut SdkSpan, cx: &opentelemetry::Context) {
        self.next.on_start(span, cx);
    }

    fn on_end(&self, mut span: SpanData) {
        drop_redacted(&mut span.attributes);
        for event in &mut span.events.events {
            drop_redacted(&mut event.attributes);
        }
        for link in &mut span.links.links {
            drop_redacted(&mut link.attributes);
        }
        self.next.on_end(span);
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.next.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.next.shutdown_with_timeout(timeout)
    }

    fn shutdown(&self) -> OTelSdkResult {
        self.next.shutdown()
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.next.set_resource(resource);
    }
}

/// The span processor production registers: a batch exporter behind the
/// redaction wrapper.
fn redacting_processor<E: SpanExporter + 'static>(exporter: E) -> impl SpanProcessor {
    RedactingSpanProcessor {
        next: BatchSpanProcessor::builder(exporter).build(),
    }
}

/// Prometheus registry served by `GET /metrics`.
static REGISTRY: LazyLock<Registry> = LazyLock::new(Registry::new);

/// The resource attributes that identify one server process in every signal.
#[derive(Debug, PartialEq, Eq)]
struct ServiceIdentity {
    name: String,
    namespace: String,
    instance_id: String,
}

impl ServiceIdentity {
    /// `OTEL_SERVICE_NAME` wins over `service.name` in
    /// `OTEL_RESOURCE_ATTRIBUTES` (OTel spec order); namespace and instance id
    /// come from `OTEL_RESOURCE_ATTRIBUTES` when present. Without an explicit
    /// instance id, `fresh_instance_id` makes one for this process.
    fn resolve(
        service_name_env: Option<&str>,
        env_attributes: &Resource,
        fresh_instance_id: impl FnOnce() -> String,
    ) -> Self {
        let attribute = |key: &'static str| {
            env_attributes
                .get(&Key::from_static_str(key))
                .map(|value| value.to_string())
                .filter(|value| !value.trim().is_empty())
        };
        Self {
            name: service_name_env
                .filter(|name| !name.trim().is_empty())
                .map(str::to_owned)
                .or_else(|| attribute("service.name"))
                .unwrap_or_else(|| SERVICE_NAME.to_owned()),
            namespace: attribute("service.namespace")
                .unwrap_or_else(|| SERVICE_NAMESPACE.to_owned()),
            instance_id: attribute("service.instance.id").unwrap_or_else(fresh_instance_id),
        }
    }

    fn from_env() -> Self {
        Self::resolve(
            std::env::var("OTEL_SERVICE_NAME").ok().as_deref(),
            &EnvResourceDetector::new().detect(),
            || uuid::Uuid::new_v4().to_string(),
        )
    }

    /// SDK-detected attributes (telemetry.sdk.*, other `OTEL_RESOURCE_ATTRIBUTES`)
    /// with this identity layered on top.
    fn resource(&self) -> Resource {
        Resource::builder()
            .with_attributes([
                KeyValue::new("service.name", self.name.clone()),
                KeyValue::new("service.namespace", self.namespace.clone()),
                KeyValue::new("service.instance.id", self.instance_id.clone()),
            ])
            .build()
    }
}

/// Cloneable handles to the SDK providers so a signal handler can flush them.
#[derive(Clone)]
struct Providers {
    tracer: Option<SdkTracerProvider>,
    logger: Option<SdkLoggerProvider>,
    meter: SdkMeterProvider,
}

impl Providers {
    /// Exports pending span/log batches and a final metric collection, then
    /// stops the providers. Each step is bounded by the SDK's shutdown timeout.
    fn shutdown(&self) {
        if let Some(tracer) = &self.tracer {
            let _ = tracer.shutdown();
        }
        if let Some(logger) = &self.logger {
            let _ = logger.shutdown();
        }
        let _ = self.meter.shutdown();
    }
}

/// Keeps the SDK providers alive; dropping it flushes and shuts them down.
pub struct ObservabilityGuard {
    providers: Providers,
}

impl Drop for ObservabilityGuard {
    fn drop(&mut self) {
        self.providers.shutdown();
    }
}

impl ObservabilityGuard {
    /// `dioxus::serve` never returns and installs no signal handler, so
    /// SIGTERM/SIGINT would end the process without dropping this guard and
    /// lose the pending span/log batches and the last metric interval. On the
    /// first signal this flushes the providers and exits with the conventional
    /// `128 + signal` status; a second signal exits without waiting.
    pub fn flush_on_termination(&self, runtime: &tokio::runtime::Runtime) {
        let providers = self.providers.clone();
        runtime.spawn(async move {
            let Some(status) = termination_signal().await else {
                return;
            };
            tracing::info!(status, "termination signal received; flushing telemetry");
            let flush = tokio::task::spawn_blocking(move || providers.shutdown());
            tokio::select! {
                _ = flush => {}
                _ = termination_signal() => {}
            }
            std::process::exit(status);
        });
    }
}

/// Waits for SIGINT (or SIGTERM on Unix); returns the `128 + signal` exit
/// status, or `None` when no handler could be installed.
async fn termination_signal() -> Option<i32> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut terminate = signal(SignalKind::terminate()).ok()?;
        let mut interrupt = signal(SignalKind::interrupt()).ok()?;
        tokio::select! {
            _ = terminate.recv() => Some(143),
            _ = interrupt.recv() => Some(130),
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await.ok().map(|()| 130)
    }
}

fn otlp_endpoint() -> Option<String> {
    std::env::var(OTLP_ENDPOINT_ENV)
        .ok()
        .filter(|endpoint| !endpoint.trim().is_empty())
}

/// Install the process-wide subscriber and meter provider. Call once from
/// `main`, before any runtime starts.
///
/// # Panics
///
/// Panics when a global subscriber was already installed, or when
/// `OTEL_EXPORTER_OTLP_ENDPOINT` is set but the OTLP exporters cannot be built
/// from it (an explicit export request is never silently dropped).
pub fn init_observability() -> ObservabilityGuard {
    let identity = ServiceIdentity::from_env();
    let resource = identity.resource();

    let prometheus_reader = opentelemetry_prometheus::exporter()
        .with_registry(REGISTRY.clone())
        .build()
        .expect("Prometheus metrics reader must build");
    let meter_builder = SdkMeterProvider::builder()
        .with_resource(resource.clone())
        .with_reader(prometheus_reader);

    let Some(_endpoint) = otlp_endpoint() else {
        let guard = init_without_export(meter_builder.build());
        log_identity(&identity, false);
        return guard;
    };

    let (span_exporter, log_exporter, metric_exporter) =
        build_otlp_exporters().unwrap_or_else(|error| {
            panic!("OTLP exporters could not be built from {OTLP_ENDPOINT_ENV}: {error}")
        });

    let tracer = SdkTracerProvider::builder()
        .with_resource(resource.clone())
        .with_span_processor(redacting_processor(span_exporter))
        .build();
    let logger = SdkLoggerProvider::builder()
        .with_resource(resource)
        .with_batch_exporter(log_exporter)
        .build();
    let meter = meter_builder
        .with_periodic_exporter(metric_exporter)
        .build();
    global::set_meter_provider(meter.clone());
    global::set_tracer_provider(tracer.clone());

    let span_layer = tracing_opentelemetry::layer().with_tracer(tracer.tracer(SERVICE_NAME));
    // The exporter's own HTTP stack must not feed the log bridge (export loop).
    let log_layer = OpenTelemetryTracingBridge::new(&logger).with_filter(filter_fn(|metadata| {
        let target = metadata.target();
        !(target.starts_with("opentelemetry")
            || target.starts_with("reqwest")
            || target.starts_with("hyper")
            || target.starts_with("h2"))
    }));

    tracing_subscriber::registry()
        .with(env_filter())
        .with(tracing_subscriber::fmt::layer())
        .with(span_layer)
        .with(log_layer)
        .init();

    log_identity(&identity, true);
    ObservabilityGuard {
        providers: Providers {
            tracer: Some(tracer),
            logger: Some(logger),
            meter,
        },
    }
}

/// The one startup line operators copy `--instance` from.
fn log_identity(identity: &ServiceIdentity, otlp_export: bool) {
    tracing::info!(
        service.name = %identity.name,
        service.namespace = %identity.namespace,
        service.instance.id = %identity.instance_id,
        otlp_export,
        "observability initialized"
    );
}

fn env_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
}

/// Exporter-off path: stdout logs plus the Prometheus-reader meter provider.
fn init_without_export(meter: SdkMeterProvider) -> ObservabilityGuard {
    global::set_meter_provider(meter.clone());
    tracing_subscriber::registry()
        .with(env_filter())
        .with(tracing_subscriber::fmt::layer())
        .init();
    ObservabilityGuard {
        providers: Providers {
            tracer: None,
            logger: None,
            meter,
        },
    }
}

/// The exporters read OTEL_EXPORTER_OTLP_ENDPOINT themselves and append the
/// per-signal path (`/v1/traces`, `/v1/logs`, `/v1/metrics`).
fn build_otlp_exporters() -> Result<
    (
        opentelemetry_otlp::SpanExporter,
        opentelemetry_otlp::LogExporter,
        opentelemetry_otlp::MetricExporter,
    ),
    opentelemetry_otlp::ExporterBuildError,
> {
    Ok((
        opentelemetry_otlp::SpanExporter::builder()
            .with_http()
            .build()?,
        opentelemetry_otlp::LogExporter::builder()
            .with_http()
            .build()?,
        opentelemetry_otlp::MetricExporter::builder()
            .with_http()
            .build()?,
    ))
}

struct RequestInstruments {
    requests: Counter<u64>,
    duration: Histogram<f64>,
}

/// Resolved on first request, after `init_observability` set the global
/// meter provider (before that, the global provider is a no-op).
static INSTRUMENTS: LazyLock<RequestInstruments> = LazyLock::new(|| {
    let meter = global::meter(SERVICE_NAME);
    RequestInstruments {
        requests: meter
            .u64_counter("http.server.requests")
            .with_description("HTTP requests served")
            .build(),
        duration: meter
            .f64_histogram("http.server.request.duration")
            .with_unit("s")
            .with_description("HTTP request duration")
            .build(),
    }
});

/// Axum middleware: wraps each request in a span, logs its completion and
/// records request count/duration (method + status only — bounded labels).
/// `/health` probes and `/metrics` scrapes pass through unobserved.
// Request latency is shell telemetry, never a domain or ledger input (D30),
// so the monotonic wall clock is the right source here.
#[allow(clippy::disallowed_types, clippy::disallowed_methods)]
pub async fn observe_request(request: Request<Body>, next: Next) -> Response {
    let path = request.uri().path();
    if path == crate::HEALTH_PATH || path == crate::METRICS_PATH {
        return next.run(request).await;
    }
    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    let span = tracing::info_span!(
        "http.request",
        http.request.method = %method,
        url.path = %path,
        http.response.status_code = tracing::field::Empty,
    );
    let started = std::time::Instant::now();
    let response = next.run(request).instrument(span.clone()).await;
    let status = response.status().as_u16();
    let elapsed = started.elapsed().as_secs_f64();
    span.record("http.response.status_code", status);
    span.in_scope(|| {
        tracing::info!(
            http.request.method = %method,
            url.path = %path,
            http.response.status_code = status,
            duration_s = elapsed,
            "request served"
        );
    });
    let attributes = [
        KeyValue::new("http.request.method", method),
        KeyValue::new("http.response.status_code", i64::from(status)),
    ];
    let instruments = &*INSTRUMENTS;
    instruments.requests.add(1, &attributes);
    instruments.duration.record(elapsed, &attributes);
    response
}

/// `GET /metrics` — Prometheus text exposition of the global meter provider.
pub async fn metrics() -> Response {
    let encoder = TextEncoder::new();
    let mut body = Vec::new();
    if encoder.encode(&REGISTRY.gather(), &mut body).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    (
        [(header::CONTENT_TYPE, encoder.format_type().to_owned())],
        body,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_attributes(pairs: &[(&'static str, &'static str)]) -> Resource {
        Resource::builder_empty()
            .with_attributes(pairs.iter().map(|(k, v)| KeyValue::new(*k, *v)))
            .build()
    }

    #[test]
    fn identity_defaults_to_a_fresh_instance_of_ideapot_server() {
        let identity = ServiceIdentity::resolve(Some(""), &env_attributes(&[]), || "fresh".into());
        assert_eq!(
            identity,
            ServiceIdentity {
                name: "ideapot-server".into(),
                namespace: "ideapot".into(),
                instance_id: "fresh".into(),
            }
        );
    }

    #[test]
    fn identity_honors_explicit_env_settings() {
        let attributes = env_attributes(&[
            ("service.name", "from-attributes"),
            ("service.namespace", "team"),
            ("service.instance.id", "pinned"),
        ]);
        let identity = ServiceIdentity::resolve(Some("from-env"), &attributes, || {
            panic!("a pinned instance id must not be replaced")
        });
        assert_eq!(
            identity,
            ServiceIdentity {
                name: "from-env".into(),
                namespace: "team".into(),
                instance_id: "pinned".into(),
            }
        );
        let identity = ServiceIdentity::resolve(None, &attributes, String::new);
        assert_eq!(identity.name, "from-attributes");
    }

    use opentelemetry::trace::{
        Link, Span as _, SpanContext, SpanId, TraceFlags, TraceId, TraceState, Tracer as _,
    };
    use opentelemetry_sdk::trace::InMemorySpanExporterBuilder;

    fn secrets() -> Vec<KeyValue> {
        vec![
            KeyValue::new("authorization", "Bearer secret"),
            KeyValue::new("cookie", "session=secret"),
            KeyValue::new("url.query", "token=secret"),
            KeyValue::new("url.full", "https://x/?token=secret"),
            KeyValue::new("http.request.method", "GET"),
        ]
    }

    fn keys(attributes: &[KeyValue]) -> Vec<&str> {
        attributes.iter().map(|kv| kv.key.as_str()).collect()
    }

    #[test]
    fn exported_spans_keep_only_allowed_attributes() {
        let exporter = InMemorySpanExporterBuilder::new().build();
        let provider = SdkTracerProvider::builder()
            .with_span_processor(redacting_processor(exporter.clone()))
            .build();
        let tracer = provider.tracer("redaction-test");

        let mut span = tracer.start("request");
        for attribute in secrets() {
            span.set_attribute(attribute);
        }
        span.add_event("with-secrets", secrets());
        span.end();

        let linked = SpanContext::new(
            TraceId::from(1u128),
            SpanId::from(1u64),
            TraceFlags::SAMPLED,
            false,
            TraceState::default(),
        );
        let mut span = tracer
            .span_builder("linked")
            .with_links(vec![Link::new(linked, secrets(), 0)])
            .start(&tracer);
        span.end();

        provider
            .force_flush()
            .unwrap_or_else(|error| panic!("{error}"));
        let spans = exporter
            .get_finished_spans()
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(spans.len(), 2);
        let request = spans.iter().find(|span| span.name == "request").unwrap();
        assert_eq!(keys(&request.attributes), ["http.request.method"]);
        assert_eq!(request.events.events.len(), 1);
        assert_eq!(
            keys(&request.events.events[0].attributes),
            ["http.request.method"]
        );
        let linked = spans.iter().find(|span| span.name == "linked").unwrap();
        assert_eq!(linked.links.links.len(), 1);
        assert_eq!(
            keys(&linked.links.links[0].attributes),
            ["http.request.method"]
        );
    }
}
