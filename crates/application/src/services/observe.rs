// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Command-path telemetry (story 10.2): one `command` span per service
//! command plus `commands` / `commands.duration` metrics. Uses only the
//! `opentelemetry` API — without an installed global meter provider every
//! instrument is a no-op.
use super::workbench::WorkbenchError;
use crate::Uuid;
use core::future::Future;
use opentelemetry::{
    global,
    metrics::{Counter, Histogram},
    KeyValue,
};
use std::sync::LazyLock;
use tracing::Instrument;

struct CommandInstruments {
    commands: Counter<u64>,
    duration: Histogram<f64>,
}

/// Resolved on first command, after the server installed the global meter
/// provider (before that, the global provider is a no-op).
static INSTRUMENTS: LazyLock<CommandInstruments> = LazyLock::new(|| {
    let meter = global::meter("ideapot");
    CommandInstruments {
        commands: meter
            .u64_counter("commands")
            .with_description("Service commands handled, by outcome")
            .build(),
        duration: meter
            .f64_histogram("commands.duration")
            .with_unit("s")
            .with_description("Service command handling duration")
            .build(),
    }
});

/// Bounded outcome label for a handled command. `replayed` marks an
/// idempotent receipt returned without a new commit.
pub(crate) fn outcome<T>(result: &Result<(T, bool), WorkbenchError>) -> &'static str {
    match result {
        Ok((_, true)) => "replay",
        Ok((_, false)) => "ok",
        Err(WorkbenchError::Conflict) => "conflict",
        Err(WorkbenchError::NotFound) => "not_found",
        Err(WorkbenchError::Unavailable) => "unavailable",
        Err(WorkbenchError::Invalid(_)) => "invalid",
    }
}

/// Runs one command handler inside a `command` span and records its outcome.
/// Labels are bounded (service, command type, outcome); `topic_id` is a span
/// field only.
// Command latency is shell telemetry, never a domain or ledger input (D30).
#[allow(clippy::disallowed_types, clippy::disallowed_methods)]
pub(crate) async fn command<T>(
    service: &'static str,
    command_type: &'static str,
    topic_id: Uuid,
    handler: impl Future<Output = Result<(T, bool), WorkbenchError>>,
) -> Result<T, WorkbenchError> {
    let span = tracing::info_span!(
        "command",
        service,
        command_type,
        topic_id = %topic_id,
        outcome = tracing::field::Empty,
        replay = tracing::field::Empty,
    );
    let started = std::time::Instant::now();
    let result = handler.instrument(span.clone()).await;
    let elapsed = started.elapsed().as_secs_f64();
    let outcome = outcome(&result);
    span.record("outcome", outcome);
    span.record("replay", matches!(result, Ok((_, true))));
    let attributes = [
        KeyValue::new("service", service),
        KeyValue::new("command", command_type),
        KeyValue::new("outcome", outcome),
    ];
    let instruments = &*INSTRUMENTS;
    instruments.commands.add(1, &attributes);
    instruments.duration.record(elapsed, &attributes);
    result.map(|(value, _)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_labels_are_bounded() {
        assert_eq!(outcome(&Ok(((), true))), "replay");
        assert_eq!(outcome(&Ok(((), false))), "ok");
        assert_eq!(outcome::<()>(&Err(WorkbenchError::Conflict)), "conflict");
        assert_eq!(outcome::<()>(&Err(WorkbenchError::NotFound)), "not_found");
        assert_eq!(
            outcome::<()>(&Err(WorkbenchError::Unavailable)),
            "unavailable"
        );
        assert_eq!(
            outcome::<()>(&Err(WorkbenchError::Invalid(
                ideapot_wire::MessageCodeWire::InvalidRequest
            ))),
            "invalid"
        );
    }
}
