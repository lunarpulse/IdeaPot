// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Authenticated opaque positions shared by commits, notifications, and reads.
use ideapot_kernel::LedgerPosition;

use super::PortError;

pub trait CursorTokenPort: Send + Sync {
    fn encode(&self, position: LedgerPosition) -> Result<String, PortError>;
    fn decode(&self, token: &str) -> Result<LedgerPosition, PortError>;
}
