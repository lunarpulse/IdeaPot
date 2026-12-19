// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Binds the ledger to one blob store, so that only that store's absence counts
//! as proof that a file original is gone (8.30).
//!
//! The ledger keeps one opaque id ([`RetentionTrackerPort::blob_store_binding`]);
//! the store keeps the same id in its marker
//! ([`BlobStoreIdentityPort::read_identity`]). [`BoundBlobEraser`] wraps a store
//! and lets an absence read through only after it has read the marker of that
//! same store in the same call and found it equal to the ledger's id: a key
//! reading `Missing`, [`BlobEraserPort::confirm_unretained`] and
//! [`BlobEraserPort::confirm_key_unretained`]. Any other state (an unbound
//! ledger, no marker, another id, an unreadable marker) makes the read a
//! `Storage` error, never `Missing` or `Ok`, so every existing path reports
//! the removal as unconfirmed. An object that is present is present in any
//! store, and `put` and `delete` pass through unchanged: only the proof of
//! absence is gated. The marker is read each time (no cache) and reading never
//! creates or changes it. The operator commands pass the binding they read once
//! ([`BoundBlobEraser::new`]); the long-lived server and daemon read it from the
//! ledger on every verdict ([`BoundBlobEraser::live`], 8.37), so a bind made
//! while they run counts from the next verdict.
//!
//! [`bind_blob_store`] is the one place that writes a binding. It is run by an
//! explicit operator command and never by a status, a statement or a restore.

use std::sync::Arc;

use async_trait::async_trait;
use ideapot_kernel::blob::{BlobKey, BlobRef};

use crate::ports::blob_store::{
    BlobEraserPort, BlobStoreError, BlobStoreIdentityPort, BlobStorePort,
};
use crate::ports::retention::RetentionTrackerPort;
use crate::Uuid;

/// What an absence read from a store is worth against the ledger's binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingState {
    /// The ledger is bound and the store's marker holds the same id.
    Bound,
    /// The ledger has no binding, or the store has no marker.
    Unbound,
    /// The store's marker holds another id than the ledger's.
    Mismatch,
    /// The store's marker could not be read.
    Unreadable,
}

impl BindingState {
    /// The closed token the operator command prints.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bound => "bound",
            Self::Unbound => "unbound",
            Self::Mismatch => "mismatch",
            Self::Unreadable => "unreadable",
        }
    }
}

/// Where a [`BoundBlobEraser`] gets the ledger's binding from.
enum LedgerBinding {
    /// Read once by the caller (the operator commands).
    Fixed(Option<Uuid>),
    /// Read from the ledger on every verdict (the long-lived server and daemon,
    /// which see an operator's later bind without a restart).
    Live(Arc<dyn RetentionTrackerPort>),
}

/// A blob store whose absence answers are gated by the ledger's binding.
pub struct BoundBlobEraser {
    inner: Arc<dyn BlobStoreIdentityPort>,
    ledger: LedgerBinding,
}

impl BoundBlobEraser {
    /// `ledger_id` is the ledger's binding as read by the caller; `None` when
    /// it is unbound or could not be read (nothing is then confirmed).
    pub fn new(inner: Arc<dyn BlobStoreIdentityPort>, ledger_id: Option<Uuid>) -> Self {
        Self {
            inner,
            ledger: LedgerBinding::Fixed(ledger_id),
        }
    }

    /// Reads the ledger's binding on every verdict, so a binding made after
    /// this wrapper was built counts at once. A read error counts as no
    /// binding (nothing is then confirmed).
    pub fn live(
        inner: Arc<dyn BlobStoreIdentityPort>,
        retention: Arc<dyn RetentionTrackerPort>,
    ) -> Self {
        Self {
            inner,
            ledger: LedgerBinding::Live(retention),
        }
    }

    /// Reads the marker of the wrapped store now and compares it with the
    /// ledger's id.
    pub async fn state(&self) -> BindingState {
        let ledger = match &self.ledger {
            LedgerBinding::Fixed(id) => *id,
            LedgerBinding::Live(retention) => retention.blob_store_binding().await.ok().flatten(),
        };
        let Some(ledger) = ledger else {
            return BindingState::Unbound;
        };
        match self.inner.read_identity().await {
            Ok(Some(marker)) if marker == ledger => BindingState::Bound,
            Ok(Some(_)) => BindingState::Mismatch,
            Ok(None) => BindingState::Unbound,
            Err(_) => BindingState::Unreadable,
        }
    }

    /// `Ok` only when the store is the one the ledger is bound to.
    async fn verified(&self) -> Result<(), BlobStoreError> {
        let reason = match self.state().await {
            BindingState::Bound => return Ok(()),
            BindingState::Unbound => "the blob store is not bound to this ledger",
            BindingState::Mismatch => "the blob store is bound to another ledger",
            BindingState::Unreadable => "the blob store identity could not be read",
        };
        Err(BlobStoreError::Storage(reason.into()))
    }
}

#[async_trait]
impl BlobStorePort for BoundBlobEraser {
    async fn put(&self, key: BlobKey, bytes: Vec<u8>) -> Result<BlobRef, BlobStoreError> {
        self.inner.put(key, bytes).await
    }

    /// Bytes that are present are returned from any store; `Missing` counts
    /// only after the marker of this store matched.
    async fn get(&self, reference: &BlobRef) -> Result<Vec<u8>, BlobStoreError> {
        match self.inner.get(reference).await {
            Err(BlobStoreError::Missing(key)) => {
                self.verified().await?;
                Err(BlobStoreError::Missing(key))
            }
            other => other,
        }
    }

    async fn delete(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.inner.delete(key).await
    }
}

#[async_trait]
impl BlobEraserPort for BoundBlobEraser {
    async fn confirm_unretained(&self) -> Result<(), BlobStoreError> {
        self.verified().await?;
        self.inner.confirm_unretained().await
    }

    async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError> {
        self.verified().await?;
        self.inner.confirm_key_unretained(key).await
    }
}

/// Why a bind was refused. Closed: no store message is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    /// The store holds objects but has no marker, and the operator did not
    /// state that it is the original store.
    NeedsConfirmation,
    /// The store is marked with another id and the ledger has no binding to
    /// adopt it with, or the operator did not confirm.
    ForeignMarker,
    /// The ledger is bound already and never takes a different id.
    LedgerBound,
    /// The store holds nothing, so it cannot be the original of a bound ledger.
    EmptyStore,
    /// The ledger or the store could not be read or written.
    Unavailable,
}

impl BindError {
    /// The closed class the operator command prints.
    pub const fn class(self) -> &'static str {
        match self {
            Self::NeedsConfirmation => "needs-confirmation",
            Self::ForeignMarker => "foreign-marker",
            Self::LedgerBound => "ledger-bound",
            Self::EmptyStore => "empty-store",
            Self::Unavailable => "unavailable",
        }
    }

    /// The fixed sentence that goes with the class.
    pub const fn detail(self) -> &'static str {
        match self {
            Self::NeedsConfirmation => {
                "the store holds objects but has no marker; state that it is the original store with --confirm-original-store"
            }
            Self::ForeignMarker => {
                "the store is marked by another installation; nothing was written (the operator may adopt it on a ledger without a binding with --confirm-original-store)"
            }
            Self::LedgerBound => {
                "the ledger is bound to another store and never takes a different id; nothing was written"
            }
            Self::EmptyStore => {
                "the store holds no objects, so it is not the original store of a bound ledger; nothing was written"
            }
            Self::Unavailable => "the ledger or the blob store could not be read or written",
        }
    }
}

/// Binds the ledger and `store` to one id and returns it.
///
/// - Ledger without binding, store without marker: the marker is written first
///   (create-only) with `new_id`, then the ledger takes the same id. A store
///   that already holds objects needs `confirm` (the operator states it is the
///   original store).
/// - Ledger without binding, store marked with another id: refused unless
///   `confirm`, which adopts the store's id for the ledger.
/// - Bound ledger, marker equal: nothing is written (idempotent).
/// - Bound ledger, marker of another id: refused, whatever `confirm` says.
/// - Bound ledger, store without marker: refused when the store is empty;
///   when it holds objects, only `confirm` marks it with the ledger's id.
///
/// A refusal writes nothing. If two binds race and the ledger ends up with the
/// other one's id, this one is `LedgerBound` (its marker, if it came first,
/// stays for the operator to see).
pub async fn bind_blob_store(
    retention: &dyn RetentionTrackerPort,
    store: &dyn BlobStoreIdentityPort,
    confirm: bool,
    new_id: Uuid,
) -> Result<Uuid, BindError> {
    let ledger = retention
        .blob_store_binding()
        .await
        .map_err(|_| BindError::Unavailable)?;
    let marker = store
        .read_identity()
        .await
        .map_err(|_| BindError::Unavailable)?;
    match (ledger, marker) {
        (Some(ledger), Some(marker)) if ledger == marker => Ok(ledger),
        (Some(_), Some(_)) => Err(BindError::LedgerBound),
        (None, Some(marker)) => {
            if !confirm {
                return Err(BindError::ForeignMarker);
            }
            bind_ledger(retention, marker).await
        }
        (Some(ledger), None) => {
            let holds = holds_objects(store).await?;
            if !holds {
                return Err(BindError::EmptyStore);
            }
            if !confirm {
                return Err(BindError::NeedsConfirmation);
            }
            write_marker(store, ledger).await?;
            Ok(ledger)
        }
        (None, None) => {
            if holds_objects(store).await? && !confirm {
                return Err(BindError::NeedsConfirmation);
            }
            write_marker(store, new_id).await?;
            bind_ledger(retention, new_id).await
        }
    }
}

async fn holds_objects(store: &dyn BlobStoreIdentityPort) -> Result<bool, BindError> {
    store
        .holds_objects()
        .await
        .map_err(|_| BindError::Unavailable)
}

async fn write_marker(store: &dyn BlobStoreIdentityPort, id: Uuid) -> Result<(), BindError> {
    store
        .write_identity(id)
        .await
        .map_err(|_| BindError::Unavailable)
}

/// Gives the ledger `id`; the first binding wins, so another id coming back
/// means a concurrent bind got there first.
async fn bind_ledger(retention: &dyn RetentionTrackerPort, id: Uuid) -> Result<Uuid, BindError> {
    let bound = retention
        .bind_blob_store(id)
        .await
        .map_err(|_| BindError::Unavailable)?;
    if bound == id {
        Ok(bound)
    } else {
        Err(BindError::LedgerBound)
    }
}
