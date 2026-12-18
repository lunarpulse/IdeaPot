// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-04 selected-content review and server-authoritative sharing delivery.
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::*;

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::services::sharing::SharingService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::services::sharing::SharingService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .ai_session_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
    ))
}
#[cfg(feature = "server")]
async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::routes::request_principal(crate::app_state::app_state().identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("not found"))
}
#[cfg(feature = "server")]
fn actor_id(principal: &ideapot_application::Principal) -> Result<Uuid, ServerFnError> {
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}
#[cfg(feature = "server")]
pub async fn preview_sharing(
    request: SharingPreviewRequestWire,
) -> Result<SharingPreviewWire, ServerFnError> {
    let principal = principal().await?;
    service()?
        .preview(actor_id(&principal)?, request)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[cfg(feature = "server")]
pub async fn read_received_shares(topic_id: Uuid) -> Result<Vec<SharedItemWire>, ServerFnError> {
    let principal = principal().await?;
    service()?
        .received(actor_id(&principal)?, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[cfg(feature = "server")]
pub async fn read_own_shares(topic_id: Uuid) -> Result<Vec<OwnShareWire>, ServerFnError> {
    let principal = principal().await?;
    service()?
        .own_shares(actor_id(&principal)?, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))
}
#[server]
pub async fn preview_sharing_reflected(
    request: SharingPreviewRequestWire,
    minimum: Option<String>,
) -> Result<ReflectedReadWire<SharingPreviewWire>, ServerFnError> {
    let principal = principal().await?;
    let (value, position) = service()?
        .preview_reflected(actor_id(&principal)?, request)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn read_received_shares_reflected(
    topic_id: Uuid,
    minimum: Option<String>,
) -> Result<ReflectedReadWire<Vec<SharedItemWire>>, ServerFnError> {
    let principal = principal().await?;
    let (value, position) = service()?
        .received_reflected(actor_id(&principal)?, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn read_own_shares_reflected(
    topic_id: Uuid,
    minimum: Option<String>,
) -> Result<ReflectedReadWire<Vec<OwnShareWire>>, ServerFnError> {
    let principal = principal().await?;
    let (value, position) = service()?
        .own_shares_reflected(actor_id(&principal)?, topic_id)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn share_selected_items(request: ShareItemsWire) -> Result<Vec<Uuid>, ServerFnError> {
    let principal = principal().await?;
    let state = crate::app_state::app_state();
    ideapot_application::services::sharing::handle_share_items(
        ideapot_application::ShareItemsPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            reads: state
                .workbench_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            sessions: state
                .ai_session_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            content: state
                .topic_content
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        request,
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))
}
#[server]
pub async fn stop_selected_share(request: StopSharingWire) -> Result<Vec<Uuid>, ServerFnError> {
    let principal = principal().await?;
    let state = crate::app_state::app_state();
    ideapot_application::services::sharing::handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            reads: state
                .workbench_read
                .clone()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        request,
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))
}

#[server]
pub async fn save_private_insight(
    session_id: String,
    command_id: String,
    body: String,
) -> Result<AiSessionWire, ServerFnError> {
    let (state, _) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = principal().await?;
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    ideapot_application::record_insight(
        &ideapot_application::AiSessionCommandPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            reader: state
                .ai_session_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::RecordInsightRequest {
            session_id,
            command_id,
            body,
        },
    )
    .await
    .map_err(crate::routes::ai_session_failure)?;
    let (_, view) = crate::routes::owned_ai_session(&session_id.to_string()).await?;
    crate::routes::session_payload(view).await
}

/// Generates a summary of the chosen Q&A as its progress stream
/// (`crate::job_progress`): its stages, then exactly one outcome, a refusal
/// included.
#[server]
pub async fn generate_sharing_summary(
    session_id: String,
    command_id: String,
    turn_ids: Vec<String>,
    material_ids: Vec<Uuid>,
) -> Result<dioxus::fullstack::ByteStream, ServerFnError> {
    Ok(
        crate::job_progress::job_stream(summary_job(
            session_id,
            command_id,
            turn_ids,
            material_ids,
        ))
        .await,
    )
}

/// The checks `generate_sharing_summary` makes before the summary runs, in
/// order: the requester's session, the ids, then the model. The stage hook's
/// probe is the chosen Q&A's questions, from the session already read.
#[cfg(feature = "server")]
async fn summary_job(
    session_id: String,
    command_id: String,
    turn_ids: Vec<String>,
    material_ids: Vec<Uuid>,
) -> Result<crate::job_progress::Job, ServerFnError> {
    let (state, view) = crate::routes::owned_ai_session(&session_id).await?;
    let principal = principal().await?;
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    let turn_ids = turn_ids
        .iter()
        .map(|id| Uuid::parse_str(id).map_err(|_| ServerFnError::new("invalid request")))
        .collect::<Result<Vec<_>, _>>()?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| ServerFnError::new("AI response unavailable"))?
        .to_owned();
    let probe = if state.ai_stage_hook.is_some() {
        view.turns
            .iter()
            .filter(|turn| turn_ids.contains(&turn.answer_ref.content_id))
            .map(|turn| turn.question.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    };
    crate::job_progress::Job::accepted(
        state,
        &view,
        principal,
        crate::job_progress::JobRequest {
            session_id,
            command_id,
            model_id,
            probe,
            work: crate::job_progress::JobWork::Summary {
                turn_ids,
                material_ids,
            },
        },
    )
}

#[cfg(feature = "server")]
pub(crate) async fn session_sharing_content(
    view: &ideapot_application::AiSessionView,
) -> Result<(Vec<AiInsightWire>, Vec<AiSummaryWire>), ServerFnError> {
    if view.insights.is_empty() && view.summaries.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    use ideapot_application::{AccessReadPort, AccessService, DomainEvent};
    let state = crate::app_state::app_state();
    let principal = actor_id(&principal().await?)?;
    let reads = state
        .workbench_read
        .as_ref()
        .ok_or_else(|| ServerFnError::new("unavailable"))?;
    let content = state
        .topic_content
        .as_ref()
        .ok_or_else(|| ServerFnError::new("unavailable"))?;
    let snapshot = reads
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(|_| ServerFnError::new("unavailable"))?
        .ok_or_else(|| ServerFnError::new("not found"))?;
    if !AccessService::<dyn AccessReadPort>::session_decision(
        principal,
        &snapshot.access,
        view.state.owner_id,
    )
    .allowed
    {
        return Err(ServerFnError::new("not found"));
    }
    let mut insights = Vec::new();
    for insight in &view.insights {
        let body = content
            .get(&insight.body)
            .await
            .map_err(|_| ServerFnError::new("unavailable"))?
            .ok_or_else(|| ServerFnError::new("unavailable"))?;
        insights.push(AiInsightWire {
            insight_id: insight.insight_id.to_string(),
            body,
        });
    }
    let mut summaries = Vec::new();
    // A summary made from an original whose deletion was requested is read
    // as withheld below, for every reader: its stored text, and the titles
    // of the inputs it names, may already be erased and are never read.
    let early =
        ideapot_application::services::ai_impact::AiImpact::evaluate(principal, &snapshot, view);
    for summary in &view.summaries {
        let available = AccessService::<dyn AccessReadPort>::summary_inputs_visible(
            principal,
            &snapshot,
            view.state.owner_id,
            &summary.materials,
        );
        let withheld = early.withholds(summary.output.content_id);
        let mut wire = AiSummaryWire {
            summary_id: summary.summary_id.to_string(),
            answer: None,
            inputs: Vec::new(),
            available,
            stale: Vec::new(),
        };
        if available && !withheld {
            let body = content
                .get(&summary.output)
                .await
                .map_err(|_| ServerFnError::new("unavailable"))?
                .ok_or_else(|| ServerFnError::new("unavailable"))?;
            wire.answer =
                Some(serde_json::from_str(&body).map_err(|_| ServerFnError::new("unavailable"))?);
            for reference in &summary.turns {
                if let Some(index) = view
                    .turns
                    .iter()
                    .position(|turn| &turn.answer_ref == reference)
                {
                    wire.inputs.push(format!("Q&A {}", index + 1));
                }
            }
            for citation in &summary.materials {
                if let Some(material) = snapshot.events.iter().find_map(|recorded| match &recorded
                    .event
                {
                    DomainEvent::MaterialRegistered(item)
                        if item.material_id == citation.material_id =>
                    {
                        Some(item)
                    }
                    _ => None,
                }) {
                    let title = content
                        .get(&material.title)
                        .await
                        .map_err(|_| ServerFnError::new("unavailable"))?
                        .ok_or_else(|| ServerFnError::new("unavailable"))?;
                    wire.inputs.push(title);
                }
            }
        }
        summaries.push(wire);
    }
    // Re-evaluate each derivative, not just the topic version: input-share streams
    // may have been stopped while content was being read.
    let current = reads
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(|_| ServerFnError::new("unavailable"))?
        .ok_or_else(|| ServerFnError::new("not found"))?;
    if !AccessService::<dyn AccessReadPort>::session_decision(
        principal,
        &current.access,
        view.state.owner_id,
    )
    .allowed
    {
        return Err(ServerFnError::new("not found"));
    }
    let impact = ideapot_application::services::ai_impact::AiImpact::evaluate_for_reader(
        principal,
        &current,
        view,
        reads.as_ref(),
    )
    .await
    .map_err(|_| ServerFnError::new("unavailable"))?;
    for (summary, wire) in view.summaries.iter().zip(&mut summaries) {
        let inputs_visible = AccessService::<dyn AccessReadPort>::summary_inputs_visible(
            principal,
            &current,
            view.state.owner_id,
            &summary.materials,
        );
        present_summary(
            wire,
            SummaryReading {
                inputs_visible,
                withheld: impact.withholds(summary.output.content_id),
                stale: impact.shown_stale(summary.output.content_id),
            },
        );
    }
    Ok((insights, summaries))
}

/// How one reader finally sees one summary: named fields, so the two adjacent
/// flags cannot be transposed at a call site.
#[cfg(feature = "server")]
pub(crate) struct SummaryReading {
    /// The reader may see every input of the summary.
    pub(crate) inputs_visible: bool,
    /// The final impact withholds the summary (its original's deletion was requested).
    pub(crate) withheld: bool,
    /// The stale reasons this reader is shown.
    pub(crate) stale: Vec<ideapot_wire::AiStaleReasonWire>,
}

/// What a reader's summary looks like in the final response, the one final
/// presentation both passes use: unavailable and empty when its inputs are not
/// visible; otherwise carrying the stale reasons that reader is shown, and, when
/// the final impact withholds it (made from an original whose deletion was
/// requested), the withheld answer with no inputs, for any reader.
#[cfg(feature = "server")]
pub(crate) fn present_summary(wire: &mut AiSummaryWire, reading: SummaryReading) {
    let SummaryReading {
        inputs_visible,
        withheld,
        stale,
    } = reading;
    if !inputs_visible {
        wire.available = false;
        wire.answer = None;
        wire.inputs.clear();
        wire.stale.clear();
    } else if wire.available {
        wire.stale = stale;
        if withheld {
            wire.answer = Some(ideapot_wire::AiAnswerWire::withheld(wire.stale.clone()));
            wire.inputs.clear();
        } else if let Some(answer) = &mut wire.answer {
            answer.stale = wire.stale.clone();
        }
    }
}

/// The channel of shared material whose body carries S-05 markers (an
/// offline record's blocks, an image's region); `None` for plain text.
pub(crate) fn structured_channel(content: &SharingContentWire) -> Option<String> {
    content
        .material_metadata
        .as_ref()
        .map(|metadata| metadata.channel.clone())
        .filter(|channel| {
            !content.body.is_empty()
                && (channel == crate::machine_text::CHANNEL_OFFLINE
                    || channel == crate::machine_text::CHANNEL_IMAGE)
        })
}

/// How a share or its stopping failed, from what the server said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureKind {
    /// What was to be shared is history: nothing was shared.
    Stale,
    /// The sharing changed since the preview: review it again.
    Changed,
    /// A recipient cannot reach every input: nothing was shared.
    Denied,
    /// The outcome is not known; the same request confirms it.
    Unknown,
}

pub(crate) fn failure_kind(error: &ServerFnError) -> FailureKind {
    let text = error.to_string();
    if text.contains(crate::machine_text::SHARING_STALE)
        || text.contains(crate::machine_text::SHARING_REGENERATE)
    {
        FailureKind::Stale
    } else if text.contains(crate::machine_text::SHARING_CONFLICT_UPPER)
        || text.contains(crate::machine_text::SHARING_CONFLICT)
        || text.contains(crate::machine_text::SHARING_CHANGED)
    {
        FailureKind::Changed
    } else if text.contains(crate::machine_text::SHARING_DENIED_UPPER)
        || text.contains(crate::machine_text::SHARING_DENIED)
        || text.contains(crate::machine_text::SHARING_RECIPIENT_CANNOT)
    {
        FailureKind::Denied
    } else {
        FailureKind::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "server")]
    const SUMMARY_MARKER: &str = "marker-summary-text-7f3a";
    #[cfg(feature = "server")]
    const INPUT_TITLE: &str = "title-summary-input-9c1e";

    #[cfg(feature = "server")]
    fn summary_with_text() -> AiSummaryWire {
        AiSummaryWire {
            summary_id: "summary-1".into(),
            answer: Some(AiAnswerWire {
                evidence: vec![SUMMARY_MARKER.into()],
                hypotheses: Vec::new(),
                unknowns: Vec::new(),
                inaccessible_evidence_count: 0,
                follow_up: None,
                partial_perspective: PartialPerspectiveWire::default(),
                stale: Vec::new(),
            }),
            inputs: vec![INPUT_TITLE.into()],
            available: true,
            stale: Vec::new(),
        }
    }

    #[cfg(feature = "server")]
    #[test]
    fn final_projection_a_summary_withheld_at_the_final_pass_serializes_no_text_or_input_title() {
        for (reader, stale) in [
            (
                "registrant",
                vec![AiStaleReasonWire::SourceDeletionRequested],
            ),
            ("session owner", vec![AiStaleReasonWire::SourceWithdrawn]),
        ] {
            let mut wire = summary_with_text();
            present_summary(
                &mut wire,
                SummaryReading {
                    inputs_visible: true,
                    withheld: true,
                    stale: stale.clone(),
                },
            );
            let json = serde_json::to_string(&wire).unwrap();
            assert!(!json.contains(SUMMARY_MARKER), "{reader}: {json}");
            assert!(!json.contains(INPUT_TITLE), "{reader}: {json}");
            assert!(wire.inputs.is_empty(), "{reader}");
            assert_eq!(
                wire.answer,
                Some(AiAnswerWire::withheld(stale.clone())),
                "{reader}"
            );
            assert_eq!(wire.stale, stale, "{reader}");
        }
    }

    #[cfg(feature = "server")]
    #[test]
    fn final_projection_a_summary_not_withheld_keeps_its_text_inputs_and_reasons() {
        let stale = vec![AiStaleReasonWire::EvidenceRevised];
        let mut wire = summary_with_text();
        present_summary(
            &mut wire,
            SummaryReading {
                inputs_visible: true,
                withheld: false,
                stale: stale.clone(),
            },
        );
        let json = serde_json::to_string(&wire).unwrap();
        assert!(json.contains(SUMMARY_MARKER), "{json}");
        assert!(json.contains(INPUT_TITLE), "{json}");
        assert_eq!(wire.inputs, vec![INPUT_TITLE.to_string()]);
        assert_eq!(wire.stale, stale);
        assert_eq!(
            wire.answer.as_ref().map(|answer| &answer.stale),
            Some(&stale)
        );
    }

    #[cfg(feature = "server")]
    #[test]
    fn final_projection_a_summary_whose_inputs_are_hidden_is_unavailable_and_empty() {
        let mut wire = summary_with_text();
        wire.stale = vec![AiStaleReasonWire::EvidenceRevised];
        present_summary(
            &mut wire,
            SummaryReading {
                inputs_visible: false,
                withheld: false,
                stale: vec![AiStaleReasonWire::EvidenceRevised],
            },
        );
        assert!(!wire.available);
        assert!(wire.answer.is_none());
        assert!(wire.inputs.is_empty());
        assert!(wire.stale.is_empty());
        let json = serde_json::to_string(&wire).unwrap();
        assert!(!json.contains(SUMMARY_MARKER), "{json}");
        assert!(!json.contains(INPUT_TITLE), "{json}");
    }

    #[test]
    fn a_failure_is_classified_by_what_the_server_said() {
        for (said, kind) in [
            ("evidence is stale", FailureKind::Stale),
            ("regenerate before use", FailureKind::Stale),
            ("Conflict: the share moved", FailureKind::Changed),
            ("conflict", FailureKind::Changed),
            ("Sharing changed", FailureKind::Changed),
            ("Denied", FailureKind::Denied),
            ("request denied", FailureKind::Denied),
            ("recipient cannot read", FailureKind::Denied),
            ("unavailable", FailureKind::Unknown),
            ("", FailureKind::Unknown),
        ] {
            assert_eq!(failure_kind(&ServerFnError::new(said)), kind, "{said}");
        }
    }

    #[test]
    fn only_offline_records_and_images_carry_markers() {
        let content = |channel: &str, body: &str| SharingContentWire {
            kind: "Material".into(),
            title: "T".into(),
            author: "a".into(),
            body: body.into(),
            question: None,
            answer: None,
            inputs: Vec::new(),
            stale: Vec::new(),
            material_metadata: Some(SharingMaterialMetadataWire {
                original_location: String::new(),
                source_revision: String::new(),
                authored_at_micros: None,
                channel: channel.into(),
                extraction: None,
                extraction_reason: None,
                unconfirmed: false,
                offline: None,
                online_boundary: None,
                conversation_scope: None,
            }),
        };
        assert_eq!(
            structured_channel(&content("Offline record", "x")),
            Some("Offline record".into())
        );
        assert_eq!(
            structured_channel(&content("Image", "x")),
            Some("Image".into())
        );
        assert_eq!(structured_channel(&content("Markdown", "x")), None);
        assert_eq!(structured_channel(&content("Image", "")), None);
    }
}
