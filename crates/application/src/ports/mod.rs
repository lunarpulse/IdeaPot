// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Port traits — the inward-facing contracts adapters implement.

pub mod acquisition;
pub mod determinism;
pub mod identity;
pub mod ledger;
pub mod notification;
pub mod projection;
pub mod render;

pub use determinism::{ClockPort, IdPort, RngPort};
pub use identity::{IdentityPort, Principal};
pub use ledger::{
    AppendResult, LedgerReadError, LedgerReaderPort, LedgerWriteError, LedgerWriterPort,
};
pub use projection::{
    ProjectionReadError, ProjectionReaderPort, ProjectionWriteError, ProjectionWriterPort,
};
pub use notification::{
    DeliveryStatus, FieldValue, NotificationBody, NotificationError, NotificationKind,
    NotificationPayload, NotificationPort,
};
pub use render::{
    ContentProvenance, ContentRenderPort, DiagramError,
    RenderError, RenderInput, RenderedOutput,
};
pub use acquisition::{
    AcquisitionError, AcquisitionPort, AcquisitionRequest, AcquiredContent,
};
pub use ideapot_kernel::EpistemicTier;
