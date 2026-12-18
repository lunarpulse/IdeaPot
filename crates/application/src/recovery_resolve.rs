// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Settling unproven deletion requests against the live ledger (8.14).
//!
//! A deletion request is UNPROVEN when the recovery record holds its effect
//! and no outcome for it (see [`crate::recovery_commit`]): the commit's result
//! was unknown, the server function was cancelled, or the outcome append
//! failed. A restore refuses such a request ([`crate::recovery_replay::replay`]
//! fails before it writes or erases anything), because guessing either way is
//! wrong: "unaccepted" leaves an accepted deletion unapplied, "accepted"
//! erases text that cannot be brought back.
//!
//! [`resolve_unproven`] is the operator's way out. It runs against the LIVE
//! database, the only store that knows whether the commit happened:
//!
//! - the request event named by the effect is in the material's stream: the
//!   commit succeeded, and a `RequestAccepted` is appended;
//! - it is absent and the operator states `writers_stopped` (no commit is in
//!   flight, so none can still land): a `RequestRejected` is appended;
//! - otherwise the request stays unresolved, and nothing is written for it.
//!
//! Only the event of the cause itself counts. An event a replay wrote has
//! another id and is never proof. A request that already carries a
//! `RequestAccepted` is not touched. A request that carries only a
//! `RequestRejected` (a refusal the hook wrote, or an earlier
//! `--writers-stopped` assertion that proved wrong) is read again: when its
//! event is in the live ledger the acceptance is appended (an acceptance
//! always wins over a refusal in a restore), otherwise nothing changes. All
//! outcomes of one run are appended together, and nothing is appended when
//! there are none. Nothing here is text: ids and counts only.

use std::collections::BTreeSet;

use crate::ports::{LedgerReaderPort, PortError, RecoveryRecordPort};
use crate::recovery::{EffectKind, RecoveryEffect};
use crate::recovery_replay::{record_error, GateError};
use crate::{DomainEvent, Uuid};

/// What one [`resolve_unproven`] run decided, in distinct requests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resolution {
    /// Requests whose event is in the live ledger: `RequestAccepted` written.
    pub accepted: usize,
    /// Requests absent from the live ledger with the writers stopped:
    /// `RequestRejected` written.
    pub rejected: usize,
    /// Requests that could not be settled yet (absent from the ledger and the
    /// writers not stated stopped): nothing written.
    pub unresolved: usize,
}

/// Why a resolution did not complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    /// The record store could not be written (its own gate class).
    Record(GateError),
    /// The live ledger could not be read.
    Ledger(PortError),
}

impl ResolveError {
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::Record(error) => error.exit_code(),
            Self::Ledger(_) => 15,
        }
    }

    pub const fn class(&self) -> &'static str {
        match self {
            Self::Record(error) => error.class(),
            Self::Ledger(_) => "unavailable",
        }
    }

    /// The class's own detail; a ledger failure names no store detail.
    pub fn detail(&self) -> String {
        match self {
            Self::Record(error) => error.detail().to_owned(),
            Self::Ledger(_) => "the database could not be read".to_owned(),
        }
    }
}

impl core::fmt::Display for ResolveError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.class(), self.detail())
    }
}

impl std::error::Error for ResolveError {}

impl From<PortError> for ResolveError {
    fn from(error: PortError) -> Self {
        Self::Ledger(error)
    }
}

/// Settles every deletion request of `effects` (the verified record's effects)
/// that has no outcome, against the live `ledger` (see the module docs).
/// Repeatable: a settled request is never touched again.
pub async fn resolve_unproven(
    record: &dyn RecoveryRecordPort,
    ledger: &dyn LedgerReaderPort,
    effects: &[RecoveryEffect],
    writers_stopped: bool,
) -> Result<Resolution, ResolveError> {
    let accepted_already: BTreeSet<Uuid> = effects
        .iter()
        .filter(|effect| effect.kind == EffectKind::RequestAccepted)
        .map(|effect| effect.cause_event_id)
        .collect();
    let rejected_already: BTreeSet<Uuid> = effects
        .iter()
        .filter(|effect| effect.kind == EffectKind::RequestRejected)
        .map(|effect| effect.cause_event_id)
        .collect();
    let mut seen = BTreeSet::new();
    let mut outcomes = Vec::new();
    let mut resolution = Resolution::default();
    for effect in effects
        .iter()
        .filter(|effect| effect.kind == EffectKind::MaterialDeletionRequested)
    {
        let cause = effect.cause_event_id;
        if accepted_already.contains(&cause) || !seen.insert(cause) {
            continue;
        }
        let refused = rejected_already.contains(&cause);
        let Some(material_id) = effect.material_id else {
            resolution.unresolved += 1;
            continue;
        };
        let events = ledger.load_events(material_id).await?;
        let committed = events.iter().any(|recorded| {
            recorded.header.event_id == cause
                && matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_))
        });
        if committed {
            outcomes.push(RecoveryEffect::accepted_for(effect));
            resolution.accepted += 1;
        } else if refused {
            // Refused in the record and absent from the ledger: settled.
        } else if writers_stopped {
            outcomes.push(RecoveryEffect::rejected_for(effect));
            resolution.rejected += 1;
        } else {
            resolution.unresolved += 1;
        }
    }
    if !outcomes.is_empty() {
        record
            .append(&outcomes)
            .await
            .map_err(|error| ResolveError::Record(record_error(error)))?;
    }
    Ok(resolution)
}
