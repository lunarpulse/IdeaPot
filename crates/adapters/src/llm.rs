// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! OpenAI Responses API implementation of the application-owned model port.

use ideapot_application::{ModelAnswer, ModelError, ModelPort, ModelRequest};
use serde::Deserialize;

pub struct OpenAiModel {
    client: reqwest::Client,
    api_key: String,
    endpoint: String,
}

impl OpenAiModel {
    pub fn from_env() -> Result<Self, ModelError> {
        let api_key = std::env::var("OPENAI_API_KEY").map_err(|_| ModelError::Unavailable)?;
        if api_key.trim().is_empty() {
            return Err(ModelError::Unavailable);
        }
        let base_url = std::env::var("OPENAI_BASE_URL")
            .unwrap_or_else(|_| "https://api.openai.com/v1".to_owned());
        let endpoint = if base_url.ends_with("/responses") {
            base_url
        } else {
            format!("{}/responses", base_url.trim_end_matches('/'))
        };
        Self::with_endpoint(api_key, endpoint)
    }

    pub fn with_endpoint(api_key: String, endpoint: String) -> Result<Self, ModelError> {
        if api_key.trim().is_empty() {
            return Err(ModelError::Unavailable);
        }
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|_| ModelError::Unavailable)?;
        Ok(Self {
            client,
            api_key,
            endpoint,
        })
    }
}

#[derive(Deserialize)]
struct ResponseEnvelope {
    output: Vec<ResponseItem>,
}
#[derive(Deserialize)]
struct ResponseItem {
    #[serde(rename = "type")]
    output_type: String,
    #[serde(default)]
    content: Vec<ResponseContent>,
}
#[derive(Deserialize)]
struct ResponseContent {
    #[serde(rename = "type")]
    output_type: String,
    text: Option<String>,
}

#[async_trait::async_trait]
impl ModelPort for OpenAiModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let schema = serde_json::json!({
            "type": "object", "additionalProperties": false,
            "properties": {
                "evidence": {"type":"array", "items":{"type":"string"}},
                "hypotheses": {"type":"array", "items":{"type":"string"}},
                "unknowns": {"type":"array", "items":{"type":"string"}},
                "follow_up": {"anyOf":[{"type":"null"},{"type":"object","additionalProperties":false,"properties":{"question":{"type":"string"},"reason":{"type":"string"}},"required":["question","reason"]}]}
            }, "required": ["evidence","hypotheses","unknowns","follow_up"]
        });
        let body = serde_json::json!({
            "model": request.model_id,
            "store": false,
            "tools": [],
            "input": [{"role":"user","content":[{"type":"input_text","text":request.prompt}]}],
            "text": {"format":{"type":"json_schema","name":"private_facilitation_answer","strict":true,"schema":schema}}
        });
        let response = self
            .client
            .post(&self.endpoint)
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|_| ModelError::Unavailable)?;
        if !response.status().is_success() {
            return Err(ModelError::Unavailable);
        }
        let envelope: ResponseEnvelope = response.json().await.map_err(|error| {
            if error.is_timeout() {
                ModelError::Unavailable
            } else {
                ModelError::InvalidResponse
            }
        })?;
        let text = envelope
            .output
            .into_iter()
            .filter(|item| item.output_type == "message")
            .flat_map(|item| item.content)
            .filter(|content| content.output_type == "output_text")
            .find_map(|content| content.text)
            .ok_or(ModelError::InvalidResponse)?;
        serde_json::from_str(&text).map_err(|_| ModelError::InvalidResponse)
    }
}
