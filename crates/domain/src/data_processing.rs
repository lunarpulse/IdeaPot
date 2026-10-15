// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Explicit, ledger-backed approval for model data processing.

use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproveDataProcessing {
    pub provider: String,
    pub model_id: String,
    pub purpose: String,
    pub store_responses: bool,
    pub hosted_tools: Vec<String>,
    pub approver_id: Uuid,
    pub approved_topic_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataProcessingApproved {
    pub provider: String,
    pub model_id: String,
    pub purpose: String,
    pub store_responses: bool,
    pub hosted_tools: Vec<String>,
    pub approver_id: Uuid,
    pub approved_topic_ids: Vec<Uuid>,
}

impl CanonicalEncode for DataProcessingApproved {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("approved_topic_ids", &self.approved_topic_ids);
        enc.field("approver_id", &self.approver_id);
        enc.field("hosted_tools", &self.hosted_tools);
        enc.field("model_id", &self.model_id);
        enc.field("provider", &self.provider);
        enc.field("purpose", &self.purpose);
        enc.field("store_responses", &self.store_responses);
        enc.finish_map();
    }
}

pub fn decide(command: ApproveDataProcessing) -> DataProcessingApproved {
    DataProcessingApproved {
        provider: command.provider,
        model_id: command.model_id,
        purpose: command.purpose,
        store_responses: command.store_responses,
        hosted_tools: command.hosted_tools,
        approver_id: command.approver_id,
        approved_topic_ids: command.approved_topic_ids,
    }
}

impl DataProcessingApproved {
    pub fn permits(&self, provider: &str, model_id: &str, purpose: &str, topic_id: Uuid) -> bool {
        self.provider == provider
            && self.model_id == model_id
            && self.purpose == purpose
            && !self.store_responses
            && self.hosted_tools.is_empty()
            && self.approved_topic_ids.contains(&topic_id)
    }
}
