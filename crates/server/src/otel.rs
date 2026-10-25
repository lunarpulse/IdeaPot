//! Observability pipeline (architecture D28, story 10.1).
//!
//! * A global `tracing` subscriber: stdout `fmt` logs filtered by `RUST_LOG`
//!   (default `info`), plus — only when `OTEL_EXPORTER_OTLP_ENDPOINT` is
//!   non-empty — an OTLP/HTTP span layer and an OTLP log bridge.
//! * A global [`SdkMeterProvider`] whose Prometheus reader backs `GET /metrics`;
//!   the same provider additionally pushes OTLP metrics when the endpoint is set.
//! * [`observe_request`]: one span, one log event and request metrics per HTTP
//!   request, so a single request is visible in traces, logs and metrics.
//!
//! The OTLP exporters use `http-proto` over a blocking reqwest client on their
//! own export threads; an unreachable endpoint only produces export errors in
//! those threads — the server keeps serving.

use std::sync::LazyLock;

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
    KeyValue,
};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_sdk::{
    logs::SdkLoggerProvider, metrics::SdkMeterProvider, trace::SdkTracerProvider, Resource,
};
use prometheus::{Encoder, Registry, TextEncoder};
use tracing::Instrument;
use tracing_subscriber::{
    filter::filter_fn, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Layer,
};

/// Env key that switches the OTLP exporters on (empty/unset = off).
pub const OTLP_ENDPOINT_ENV: &str = "OTEL_EXPORTER_OTLP_ENDPOINT";

pub(crate) const SERVICE_NAME: &str = "ideapot-server";

/// Prometheus registry served by `GET /metrics`.
static REGISTRY: LazyLock<Registry> = LazyLock::new(Registry::new);

/// Keeps the SDK providers alive; dropping it flushes and shuts them down.
pub struct ObservabilityGuard {
    tracer: Option<SdkTracerProvider>,
    logger: Option<SdkLoggerProvider>,
    meter: SdkMeterProvider,
}

impl Drop for ObservabilityGuard {
    fn drop(&mut self) {
        if let Some(tracer) = self.tracer.take() {
            let _ = tracer.shutdown();
        }
        if let Some(logger) = self.logger.take() {
            let _ = logger.shutdown();
        }
        let _ = self.meter.shutdown();
    }
}

fn otlp_endpoint() -> Option<String> {
    std::env::var(OTLP_ENDPOINT_ENV)
        .ok()
        .filter(|endpoint| !endpoint.trim().is_empty())
}

/// Install the process-wide subscriber and meter provider. Call once from
/// `main`, before any runtime starts. If the OTLP exporters cannot be built
/// from the configured endpoint, one error is logged and the server continues
/// with stdout logs and `/metrics` only.
///
/// # Panics
///
/// Panics when a global subscriber was already installed.
pub fn init_observability() -> ObservabilityGuard {
    let resource = Resource::builder().with_service_name(SERVICE_NAME).build();

    let prometheus_reader = opentelemetry_prometheus::exporter()
        .with_registry(REGISTRY.clone())
        .build()
        .expect("Prometheus metrics reader must build");
    let meter_builder = SdkMeterProvider::builder()
        .with_resource(resource.clone())
        .with_reader(prometheus_reader);

    let Some(_endpoint) = otlp_endpoint() else {
        return init_without_export(meter_builder.build());
    };

    let (span_exporter, log_exporter, metric_exporter) = match build_otlp_exporters() {
        Ok(exporters) => exporters,
        Err(error) => {
            let guard = init_without_export(meter_builder.build());
            tracing::error!(
                %error,
                "OTLP exporters could not be built from {OTLP_ENDPOINT_ENV}; export disabled"
            );
            return guard;
        }
    };

    let tracer = SdkTracerProvider::builder()
        .with_resource(resource.clone())
        .with_batch_exporter(span_exporter)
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

    ObservabilityGuard {
        tracer: Some(tracer),
        logger: Some(logger),
        meter,
    }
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
        tracer: None,
        logger: None,
        meter,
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
