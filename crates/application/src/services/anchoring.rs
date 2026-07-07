// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application service helpers for the anchoring seam.

use crate::ports::anchoring::{AnchorRequest, AnchoringError, AnchoringPort};
use crate::{AnchorReceiptRecorded, DomainEvent};

pub async fn record_anchor_receipt<A>(
    anchoring: &A,
    request: AnchorRequest,
) -> Result<DomainEvent, AnchoringError>
where
    A: AnchoringPort + ?Sized,
{
    let receipt = anchoring.anchor(request).await?;
    Ok(DomainEvent::AnchorReceiptRecorded(AnchorReceiptRecorded {
        target_hash: receipt.target_hash,
        anchor_kind: receipt.anchor_kind,
        receipt: receipt.receipt,
    }))
}

pub fn replay_anchor_receipts<A>(
    events: &[DomainEvent],
    _anchoring: &A,
) -> Result<Vec<AnchorReceiptRecorded>, AnchoringError>
where
    A: AnchoringPort + ?Sized,
{
    Ok(events
        .iter()
        .filter_map(|event| match event {
            DomainEvent::AnchorReceiptRecorded(recorded) => Some(recorded.clone()),
            _ => None,
        })
        .collect())
}
