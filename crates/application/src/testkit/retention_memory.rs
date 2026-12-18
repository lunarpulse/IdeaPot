// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! In-memory [`RetentionTrackerPort`] with the same answers as the PostgreSQL
//! and Turso tables (8.8): the first registration of a (request, kind, label)
//! wins (and removes the request's attestation of that kind), the first gone
//! confirmation wins, an attestation keeps its latest time, and one request's
//! rows are never read for another.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;

use crate::ports::retention::{
    validate_label, Attestation, CopyKind, Gone, GoneEvidence, RetainedCopy, RetentionRecords,
    RetentionTrackerPort,
};
use crate::{PortError, Uuid};

#[derive(Default)]
struct Rows {
    copies: BTreeMap<(Uuid, CopyKind, String), RetainedCopy>,
    attestations: BTreeMap<(Uuid, CopyKind), i64>,
    blob_store: Option<Uuid>,
}

#[derive(Default)]
pub struct MemoryRetention {
    rows: Mutex<Rows>,
}

impl MemoryRetention {
    pub fn new() -> Self {
        Self::default()
    }

    fn rows(&self) -> Result<std::sync::MutexGuard<'_, Rows>, PortError> {
        self.rows
            .lock()
            .map_err(|_| PortError::Unavailable("retention tracker lock poisoned".into()))
    }
}

#[async_trait]
impl RetentionTrackerPort for MemoryRetention {
    async fn register(&self, copy: &RetainedCopy) -> Result<RetainedCopy, PortError> {
        if !validate_label(&copy.label) {
            return Err(PortError::Unavailable("copy label is not valid".into()));
        }
        let mut rows = self.rows()?;
        let key = (copy.request_event_id, copy.kind, copy.label.clone());
        let stored = match rows.copies.entry(key) {
            Entry::Occupied(occupied) => occupied.into_mut().clone(),
            Entry::Vacant(vacant) => {
                let stored = vacant
                    .insert(RetainedCopy {
                        gone: None,
                        ..copy.clone()
                    })
                    .clone();
                // A new label ends the validity of the statement of its kind.
                rows.attestations
                    .remove(&(copy.request_event_id, copy.kind));
                stored
            }
        };
        Ok(stored)
    }

    async fn mark_gone(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        label: &str,
        at_micros: i64,
        evidence: GoneEvidence,
    ) -> Result<Option<RetainedCopy>, PortError> {
        if !validate_label(label) {
            return Err(PortError::Unavailable("copy label is not valid".into()));
        }
        let mut rows = self.rows()?;
        let Some(copy) = rows
            .copies
            .get_mut(&(request_event_id, kind, label.to_owned()))
        else {
            return Ok(None);
        };
        if copy.gone.is_none() {
            copy.gone = Some(Gone {
                at_micros,
                evidence,
            });
        }
        Ok(Some(copy.clone()))
    }

    async fn attest(
        &self,
        request_event_id: Uuid,
        kind: CopyKind,
        at_micros: i64,
    ) -> Result<(), PortError> {
        let mut rows = self.rows()?;
        let stored = rows
            .attestations
            .entry((request_event_id, kind))
            .or_insert(at_micros);
        *stored = (*stored).max(at_micros);
        Ok(())
    }

    async fn load(&self, request_event_id: Uuid) -> Result<RetentionRecords, PortError> {
        let rows = self.rows()?;
        let copies = rows
            .copies
            .iter()
            .filter(|((request, _, _), _)| *request == request_event_id)
            .map(|(_, copy)| copy.clone())
            .collect();
        let attestations = rows
            .attestations
            .iter()
            .filter(|((request, _), _)| *request == request_event_id)
            .map(|((request, kind), at)| Attestation {
                request_event_id: *request,
                kind: *kind,
                attested_at_micros: *at,
            })
            .collect();
        Ok(RetentionRecords {
            copies,
            attestations,
        })
    }

    async fn blob_store_binding(&self) -> Result<Option<Uuid>, PortError> {
        let rows = self.rows()?;
        Ok(rows.blob_store)
    }

    async fn bind_blob_store(&self, store_id: Uuid) -> Result<Uuid, PortError> {
        let mut rows = self.rows()?;
        Ok(*rows.blob_store.get_or_insert(store_id))
    }
}
