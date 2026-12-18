// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The stored receipts of private questions and share summaries that still
//! hold their answer inline: receipts an earlier release wrote. Each is
//! attributed to the output its commit recorded (from the events at the
//! receipt's `sequence_numbers`) and can be rewritten into the reference-only
//! form. Shared by the startup conversion, `erase` and the read-back; every
//! function works on the connection or transaction it is given.

use super::commit::{begin_immediate, execute, query, storage_error, B, I, T};
use ideapot_application::{
    committed_output, holds_answer_body, into_reference, ports::PortError, ContentRef,
};

/// The columns [`super::ledger::decode`] reads, in its order.
const EVENT_COLUMNS: &str = "sequence_number,stream_id,stream_version,schema_version,event_type,actor_kind,actor_id,payload,metadata,recorded_at";

/// One receipt that holds its answer inline, with the output it committed.
pub(super) struct InlineAnswerReceipt {
    principal_id: String,
    command_type: String,
    scope_marker: String,
    idempotency_key: String,
    bytes: Vec<u8>,
    pub(super) output: ContentRef,
}

fn label(command_type: &str, scope_marker: &str, idempotency_key: &str) -> String {
    format!("{command_type} receipt {scope_marker}/{idempotency_key}")
}

impl InlineAnswerReceipt {
    /// Rewrites the receipt into its reference-only form.
    pub(super) async fn rewrite(&self, connection: &::turso::Connection) -> Result<(), PortError> {
        let rewritten = into_reference(&self.bytes, &self.output).map_err(|error| {
            storage_error(format!(
                "{}: {error}",
                label(
                    &self.command_type,
                    &self.scope_marker,
                    &self.idempotency_key
                )
            ))
        })?;
        execute(
            connection,
            "UPDATE command_idempotency SET result_bytes=? \
             WHERE principal_id=? AND command_type=? AND scope_marker=? AND idempotency_key=?",
            vec![
                B(rewritten),
                T(self.principal_id.clone()),
                T(self.command_type.clone()),
                T(self.scope_marker.clone()),
                T(self.idempotency_key.clone()),
            ],
        )
        .await
    }
}

/// Every stored `AskQuestion` or `ComposeSummary` receipt that holds its
/// answer inline, attributed to its output. An unreadable receipt, or one
/// whose commit did not record exactly one output, is an error naming its
/// command type, scope and key.
pub(super) async fn inline_answer_receipts(
    connection: &::turso::Connection,
) -> Result<Vec<InlineAnswerReceipt>, PortError> {
    let rows = query(
        connection,
        "SELECT principal_id,command_type,scope_marker,idempotency_key,result_bytes,\
                sequence_numbers \
         FROM command_idempotency \
         WHERE command_type IN ('AskQuestion','ComposeSummary') \
           AND instr(CAST(result_bytes AS TEXT), '\"answer\"') > 0 \
         ORDER BY principal_id,command_type,scope_marker,idempotency_key",
        vec![],
    )
    .await?;
    let mut found = Vec::new();
    for row in &rows {
        let principal_id = row.text(0)?;
        let command_type = row.text(1)?;
        let scope_marker = row.text(2)?;
        let idempotency_key = row.text(3)?;
        let bytes = row.blob(4)?;
        let receipt_label = label(&command_type, &scope_marker, &idempotency_key);
        if !holds_answer_body(&bytes)
            .map_err(|error| storage_error(format!("{receipt_label}: {error}")))?
        {
            continue;
        }
        let sequences: Vec<i64> = serde_json::from_str(&row.text(5)?)
            .map_err(|error| storage_error(format!("{receipt_label}: {error}")))?;
        let events = if sequences.is_empty() {
            Vec::new()
        } else {
            let marks = vec!["?"; sequences.len()].join(",");
            query(
                connection,
                &format!(
                    "SELECT {EVENT_COLUMNS} FROM events \
                     WHERE sequence_number IN ({marks}) ORDER BY sequence_number"
                ),
                sequences.iter().map(|sequence| I(*sequence)).collect(),
            )
            .await?
            .iter()
            .map(super::ledger::decode)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| storage_error(format!("{receipt_label}: {error:?}")))?
        };
        let output = committed_output(events.iter().map(|recorded| &recorded.event))
            .ok_or_else(|| storage_error(format!("{receipt_label} commits no single output")))?;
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

/// The startup conversion: every receipt that holds its answer inline becomes
/// the reference-only form a new command writes, in one immediate
/// transaction. A receipt whose output cannot be attributed fails the
/// conversion and leaves every receipt as it was. A database without any
/// inline receipt has no row written.
pub(super) async fn convert(database: &::turso::Database) -> Result<(), PortError> {
    let mut connection = super::connect(database)?;
    let transaction = begin_immediate(&mut connection).await?;
    let outcome = async {
        for receipt in inline_answer_receipts(&transaction).await? {
            receipt.rewrite(&transaction).await?;
        }
        Ok(())
    }
    .await;
    match outcome {
        Ok(()) => transaction.commit().await.map_err(storage_error),
        Err(error) => {
            transaction.rollback().await.map_err(storage_error)?;
            Err(error)
        }
    }
}
