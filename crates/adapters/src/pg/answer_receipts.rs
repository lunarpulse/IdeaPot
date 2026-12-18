// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The stored receipts of private questions and share summaries that still
//! hold their answer inline: receipts an earlier release wrote. Each is
//! attributed to the output its commit recorded (from the events at the
//! receipt's `sequence_numbers`) and can be rewritten into the reference-only
//! form. Shared by the startup conversion, `erase` and the read-back; every
//! function works on the connection or transaction it is given.

use ideapot_application::{committed_output, holds_answer_body, into_reference, ContentRef};
use sqlx::{PgConnection, Row};

/// One receipt that holds its answer inline, with the output it committed.
pub(super) struct InlineAnswerReceipt {
    principal_id: String,
    command_type: String,
    scope_marker: String,
    idempotency_key: String,
    bytes: Vec<u8>,
    pub(super) output: ContentRef,
}

impl InlineAnswerReceipt {
    fn label(&self) -> String {
        label(
            &self.command_type,
            &self.scope_marker,
            &self.idempotency_key,
        )
    }

    /// Rewrites the receipt into its reference-only form.
    pub(super) async fn rewrite(&self, connection: &mut PgConnection) -> Result<(), String> {
        let rewritten = into_reference(&self.bytes, &self.output)
            .map_err(|error| format!("{}: {error}", self.label()))?;
        sqlx::query(
            "UPDATE command_idempotency SET result_bytes = $1 \
             WHERE principal_id = $2 AND command_type = $3 \
               AND scope_marker = $4 AND idempotency_key = $5",
        )
        .bind(rewritten)
        .bind(&self.principal_id)
        .bind(&self.command_type)
        .bind(&self.scope_marker)
        .bind(&self.idempotency_key)
        .execute(&mut *connection)
        .await
        .map_err(|error| format!("{}: {error}", self.label()))?;
        Ok(())
    }
}

fn label(command_type: &str, scope_marker: &str, idempotency_key: &str) -> String {
    format!("{command_type} receipt {scope_marker}/{idempotency_key}")
}

/// Every stored `AskQuestion` or `ComposeSummary` receipt that holds its
/// answer inline, attributed to its output. An unreadable receipt, or one
/// whose commit did not record exactly one output, is an error naming its
/// command type, scope and key.
pub(super) async fn inline_answer_receipts(
    connection: &mut PgConnection,
) -> Result<Vec<InlineAnswerReceipt>, String> {
    let rows = sqlx::query(
        "SELECT principal_id, command_type, scope_marker, idempotency_key, \
                result_bytes, sequence_numbers \
         FROM command_idempotency \
         WHERE command_type IN ('AskQuestion', 'ComposeSummary') \
           AND position('\"answer\"'::bytea IN result_bytes) > 0 \
         ORDER BY principal_id, command_type, scope_marker, idempotency_key",
    )
    .fetch_all(&mut *connection)
    .await
    .map_err(|error| error.to_string())?;
    let mut found = Vec::new();
    for row in rows {
        let principal_id: String = row.get("principal_id");
        let command_type: String = row.get("command_type");
        let scope_marker: String = row.get("scope_marker");
        let idempotency_key: String = row.get("idempotency_key");
        let bytes: Vec<u8> = row.get("result_bytes");
        let receipt_label = label(&command_type, &scope_marker, &idempotency_key);
        if !holds_answer_body(&bytes).map_err(|error| format!("{receipt_label}: {error}"))? {
            continue;
        }
        let sequences: Vec<i64> = row.get("sequence_numbers");
        let event_rows = sqlx::query(
            "SELECT e.*, \
             (EXTRACT(EPOCH FROM e.recorded_at) * 1000)::bigint AS recorded_at_millis, \
             (EXTRACT(EPOCH FROM e.recorded_at) * 1000000)::bigint AS recorded_at_micros \
             FROM events e WHERE e.sequence_number = ANY($1) ORDER BY e.sequence_number",
        )
        .bind(&sequences)
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| format!("{receipt_label}: {error}"))?;
        let events = event_rows
            .iter()
            .map(super::ledger::decode_recorded_row)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("{receipt_label}: {error:?}"))?;
        let output = committed_output(events.iter().map(|recorded| &recorded.event))
            .ok_or_else(|| format!("{receipt_label} commits no single output"))?;
        found.push(InlineAnswerReceipt {
            principal_id,
            command_type,
            scope_marker,
            idempotency_key,
            bytes,
            output,
        });
    }
    Ok(found)
}
