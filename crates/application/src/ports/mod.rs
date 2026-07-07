// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Port traits — the inward-facing contracts adapters implement.

pub mod acquisition;
pub mod anchoring;
pub mod constitution_store;
pub mod determinism;
pub mod identity;
pub mod ledger;
pub mod notification;
pub mod projection;
pub mod render;
pub mod signing_key;

pub use acquisition::{AcquiredContent, AcquisitionError, AcquisitionPort, AcquisitionRequest};
pub use anchoring::{AnchorReceipt, AnchorRequest, AnchoringError, AnchoringPort};
pub use constitution_store::{ConstitutionStoreError, ConstitutionStorePort};
pub use determinism::{ClockPort, IdPort, RngPort};
pub use ideapot_kernel::EpistemicTier;
pub use identity::{IdentityPort, Principal};
pub use ledger::{
    AppendResult, LedgerReadError, LedgerReaderPort, LedgerWriteError, LedgerWriterPort,
};
pub use notification::{
    DeliveryStatus, FieldValue, NotificationBody, NotificationError, NotificationKind,
    NotificationPayload, NotificationPort,
};
pub use projection::{
    ProjectionReadError, ProjectionReaderPort, ProjectionWriteError, ProjectionWriterPort,
};
pub use render::{
    ContentProvenance, ContentRenderPort, DiagramError, RenderError, RenderInput, RenderedOutput,
};
pub use signing_key::{SignatureBytes, SigningError, SigningKeyPort, VerifyingKeyBytes};
