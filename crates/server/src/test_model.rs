// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Synthetic model scenarios available only in the server's `test-kit` build.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::Arc,
};

use ideapot_application::{
    ports::{ModelAnswer, ModelError, ModelPort, ModelRequest},
    FollowUpQuestion,
};

#[derive(Clone, Copy)]
enum Scenario {
    FixedAnswer,
    Failure,
}

pub fn from_env() -> Option<Arc<dyn ModelPort>> {
    let scenario = match std::env::var("AI_TEST_SCENARIO").ok()?.as_str() {
        "fixed-answer" => Scenario::FixedAnswer,
        "failure" => Scenario::Failure,
        _ => return None,
    };
    Some(Arc::new(TestModel(scenario)))
}

struct TestModel(Scenario);

#[async_trait::async_trait]
impl ModelPort for TestModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        match self.0 {
            Scenario::FixedAnswer => Ok(ModelAnswer {
                evidence: {
                    let mut hasher = DefaultHasher::new();
                    request.prompt.hash(&mut hasher);
                    let mut evidence = vec![
                        "이 사안에서 확인된 내용을 바탕으로 살펴보세요.".to_owned(),
                        format!("Synthetic answer marker {:016x}", hasher.finish()),
                    ];
                    for marker in [
                        "cited evidence revised; review needed",
                        "cited evidence withdrawn or unavailable; review needed",
                    ] {
                        if request.prompt.contains(marker) {
                            evidence.push(marker.to_owned());
                        }
                    }
                    evidence
                },
                hypotheses: vec!["가능한 설명을 검토할 수 있습니다.".to_owned()],
                unknowns: vec!["추가 확인이 필요한 정보가 있습니다.".to_owned()],
                inaccessible_evidence_count: 0,
                partial_perspective: Default::default(),
                stale: Vec::new(),
                follow_up: Some(FollowUpQuestion {
                    question: "어떤 근거를 더 확인하면 좋을까요?".to_owned(),
                    reason: "남은 불확실성을 구체화하기 위해서입니다.".to_owned(),
                }),
            }),
            Scenario::Failure => Err(ModelError::Unavailable),
        }
    }
}
