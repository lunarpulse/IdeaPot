// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Application-layer services — imperative shell around the pure domain core.

pub mod access;
pub mod agreement;
pub mod ai_impact;
pub mod ai_session;
pub mod anchoring;
pub mod artifact_handler;
pub mod attachments;
pub mod attention;
pub mod authorization_filter;
pub mod breadth_depth;
pub mod command_handler;
pub mod comment_handler;
pub mod context_assembler;
mod context_reason;
pub mod expert_exchange;
pub mod expert_request;
pub mod expert_request_delivery;
pub mod key_questions;
mod observe;
pub mod presence;
pub mod reuse_candidates;
pub mod round_opening;
pub mod sharing;
pub mod sharing_policy;
pub mod topic_membership;
pub mod topic_opening;
pub mod understanding;
pub mod workbench;
