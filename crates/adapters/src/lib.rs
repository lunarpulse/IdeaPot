// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! IdeaPot adapters — ONE feature-gated crate.
//!
//! Dependencies: `application`(ports) + `kernel` + `wire` (NOT `domain`).
//! Each adapter family is a feature-gated module.

#[cfg(feature = "llm")]
pub mod llm;

#[cfg(feature = "sandbox")]
pub mod sandbox;

#[cfg(feature = "local_fs")]
pub mod local_file;

#[cfg(feature = "pg")]
pub mod pg;

#[cfg(feature = "render")]
pub mod render;
