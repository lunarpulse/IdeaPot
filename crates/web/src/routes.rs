//! Application routing.
//!
//! `/` renders the signed-in person's topic list, `/login` the sign-in screen,
//! `/topic/:id` and `/topics/:topic_id/<area>` a topic's surfaces, and any other
//! address the not-found screen (the catch-all `NotFound` route, answered with
//! HTTP 404).
//!
//! Every route renders inside the `AppLayout` shell (`app_shell`): skip link,
//! workspace navigation, the topic's context header, the page title, the live
//! connection and the error boundary around the screen. The previous
//! generation's chrome — the `⌘K` command palette, the theme toggle and the
//! `/session/:id` screen — is no longer exposed (D68); its files remain.
//!
//! Page-local concerns stay on their pages: a surface keeps its own controls,
//! while the root route renders the authenticated S-01 topic list.

use dioxus::prelude::*;

use crate::app_shell::AppLayout;
use crate::components::shell::SheetPanel;
use crate::context_header::{ContentView, HeaderFacts, PurposeChange, TopicContext};
use crate::home::Home;
use crate::i18n::{use_text, Msg};
use crate::login::Login;
use crate::not_found::NotFound;
use crate::refusal::{topic_read_refusal, TopicReadProblem};
use crate::topic_frame::TopicFrameState;
use crate::topic_links::{anchor_area, AnchorScope};
use crate::workspace_nav::Area;

#[cfg(feature = "server")]
use crate::refusal::refused;

#[cfg(feature = "server")]
use crate::app_state::app_state;
#[cfg(feature = "server")]
use ideapot_application::{
    ports::acquisition::AcquisitionRequest,
    projections::comment::CommentProjection,
    projections::ProjectionFold,
    services::artifact_handler::{handle_import_artifact, ArtifactCommandInput},
    services::comment_handler::{handle_anchor_comment, CommentCommandInput},
    ArtifactSummary, ContentProvenance, DomainEvent, RenderInput, SourceKind, Span,
    TextPositionSelector, TextQuoteSelector,
};
use ideapot_kernel::Uuid;
use ideapot_wire::AiSessionWire;
#[cfg(feature = "server")]
use ideapot_wire::{AiAnswerWire, AiFollowUpWire, AiSessionTurnWire};
#[cfg(feature = "server")]
use std::sync::Arc;

/// Server-rendered artifact payload of `load_artifact` (the previous
/// generation's session screen, no longer routed; the function is preserved).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct RenderedArtifact {
    pub html: String,
    pub title: String,
    pub version: u32,
    pub anchor_ids: Vec<String>,
}

/// Result returned by the import server function.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct ImportResult {
    pub artifact_id: String,
}

/// Text-quote portion of a comment anchor (client/server serde payload).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct TextQuotePayload {
    pub exact: String,
    pub prefix: String,
    pub suffix: String,
}

/// Text-position portion of a comment anchor (client/server serde payload).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct TextPositionPayload {
    pub start: u32,
    pub end: u32,
}

/// One rendered comment for the Convergence Panel (client/server serde payload).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct CommentPayload {
    pub comment_id: String,
    pub author_id: String,
    pub body_html: String,
    pub anchor_id: String,
    pub text_quote: TextQuotePayload,
    pub text_position: TextPositionPayload,
    pub parent_id: Option<String>,
    pub recorded_at: i64,
}

#[cfg(feature = "server")]
pub(crate) fn ai_session_failure(
    error: ideapot_application::AiSessionCommandError,
) -> ServerFnError {
    use ideapot_application::AiSessionCommandError as E;
    match error {
        E::Unauthenticated => ServerFnError::new("unauthenticated"),
        E::NotFound => ServerFnError::new("not found"),
        E::BudgetExhausted => ServerFnError::new("question budget exhausted"),
        E::Denied => ServerFnError::new("request denied"),
        E::Conflict => ServerFnError::new("request conflicts with current state"),
        E::Invalid(reason) => ServerFnError::new(reason),
        E::ModelUnavailable | E::InvalidModelResponse => {
            ServerFnError::new("AI response unavailable")
        }
        E::CallInterrupted => ServerFnError::new(crate::machine_text::MODEL_CALL_INTERRUPTED),
        E::CallConflict => ServerFnError::new(crate::machine_text::MODEL_CALL_CONFLICT),
        E::CallDenied => ServerFnError::new(crate::machine_text::MODEL_CALL_DENIED),
        E::CallUnavailable => ServerFnError::new(crate::machine_text::MODEL_CALL_UNAVAILABLE),
        E::Storage => ServerFnError::new("session unavailable"),
    }
}

#[cfg(feature = "server")]
pub(crate) fn persistence_failure(
    error: ideapot_application::PortError,
    operation: &str,
) -> ServerFnError {
    use ideapot_application::PortError;
    match error {
        PortError::Conflict => {
            ServerFnError::new(format!("{operation} conflicts with current state"))
        }
        PortError::NotFound => ServerFnError::new("not found"),
        PortError::Unavailable(_) => ServerFnError::new(format!("{operation} unavailable")),
        PortError::Denied => ServerFnError::new("request denied"),
    }
}

#[cfg(feature = "server")]
pub(crate) async fn owned_ai_session(
    session_id: &str,
) -> Result<
    (
        Arc<crate::app_state::AppState>,
        ideapot_application::AiSessionView,
    ),
    ServerFnError,
> {
    let state = app_state().clone();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let owner =
        Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("unauthenticated"))?;
    let session_id = Uuid::parse_str(session_id).map_err(|_| ServerFnError::new("not found"))?;
    let reader = state
        .ai_session_read
        .as_deref()
        .ok_or_else(|| ServerFnError::new("session unavailable"))?;
    let (session_state, _) = reader
        .session_facts(session_id)
        .await
        .map_err(|error| persistence_failure(error, "session"))?
        .ok_or_else(|| ServerFnError::new("not found"))?;
    let access = ideapot_application::AccessService::new(
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("not found"))?,
    );
    if access
        .session_access(owner, session_state.topic_id, session_state.owner_id)
        .await
        .map_err(|error| persistence_failure(error, "session access"))?
        .is_none_or(|decision| !decision.allowed)
    {
        return Err(ServerFnError::new("not found"));
    }
    let view = reader
        .session_content(session_id)
        .await
        .map_err(|error| persistence_failure(error, "session"))?
        .ok_or_else(|| ServerFnError::new("not found"))?;
    if access
        .session_access(owner, view.state.topic_id, view.state.owner_id)
        .await
        .map_err(|error| persistence_failure(error, "session access"))?
        .is_none_or(|decision| !decision.allowed)
    {
        return Err(ServerFnError::new("not found"));
    }
    Ok((state, view))
}

/// The wire form of a stored answer; `stale` is whatever the caller set.
#[cfg(feature = "server")]
fn ai_answer_wire(answer: ideapot_application::ModelAnswer) -> AiAnswerWire {
    AiAnswerWire {
        evidence: answer.evidence,
        hypotheses: answer.hypotheses,
        unknowns: answer.unknowns,
        inaccessible_evidence_count: answer.inaccessible_evidence_count,
        stale: answer.stale,
        partial_perspective: ideapot_wire::PartialPerspectiveWire {
            input_budget: answer.partial_perspective.input_budget,
            missing: answer
                .partial_perspective
                .missing
                .into_iter()
                .map(|missing| {
                    use ideapot_application::ports::{PerspectiveKind, PerspectiveTarget};
                    ideapot_wire::MissingPerspectiveWire {
                        kind: match missing.kind {
                            PerspectiveKind::UnresolvedDissent => {
                                ideapot_wire::PerspectiveKindWire::UnresolvedDissent
                            }
                            PerspectiveKind::Condition => {
                                ideapot_wire::PerspectiveKindWire::Condition
                            }
                            PerspectiveKind::Uncertainty => {
                                ideapot_wire::PerspectiveKindWire::Uncertainty
                            }
                            PerspectiveKind::Objection => {
                                ideapot_wire::PerspectiveKindWire::Objection
                            }
                            PerspectiveKind::SourceNotSent => {
                                ideapot_wire::PerspectiveKindWire::SourceNotSent
                            }
                        },
                        target: match missing.target {
                            PerspectiveTarget::Claim { id } => {
                                ideapot_wire::PerspectiveTargetWire::Claim { id: id.to_string() }
                            }
                            PerspectiveTarget::Invariant { id } => {
                                ideapot_wire::PerspectiveTargetWire::Invariant {
                                    id: id.to_string(),
                                }
                            }
                            PerspectiveTarget::Objection { id } => {
                                ideapot_wire::PerspectiveTargetWire::Objection {
                                    id: id.to_string(),
                                }
                            }
                            PerspectiveTarget::Disputes { from, to } => {
                                ideapot_wire::PerspectiveTargetWire::Disputes {
                                    from: from.to_string(),
                                    to: to.to_string(),
                                }
                            }
                        },
                    }
                })
                .collect(),
        },
        follow_up: answer.follow_up.map(|follow_up| AiFollowUpWire {
            question: follow_up.question,
            reason: follow_up.reason,
        }),
    }
}

#[cfg(feature = "server")]
pub(crate) async fn session_payload(
    view: ideapot_application::AiSessionView,
) -> Result<AiSessionWire, ServerFnError> {
    let (insights, summaries) = crate::sharing::session_sharing_content(&view).await?;
    let state = app_state();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let viewer =
        Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("unauthenticated"))?;
    let reads = state
        .workbench_read
        .as_ref()
        .ok_or_else(|| ServerFnError::new("session unavailable"))?;
    let snapshot = reads
        .workbench_snapshot(view.state.topic_id)
        .await
        .map_err(|_| ServerFnError::new("session unavailable"))?
        .ok_or_else(|| ServerFnError::new("not found"))?;
    if !ideapot_application::AccessService::<dyn ideapot_application::AccessReadPort>::session_decision(
        viewer,
        &snapshot.access,
        view.state.owner_id,
    )
    .allowed
    {
        return Err(ServerFnError::new("not found"));
    }
    let impact = ideapot_application::services::ai_impact::AiImpact::evaluate_for_reader(
        viewer,
        &snapshot,
        &view,
        reads.as_ref(),
    )
    .await
    .map_err(|_| ServerFnError::new("session unavailable"))?;
    let mut summaries = summaries;
    for summary in &mut summaries {
        if let Some(source) = view
            .summaries
            .iter()
            .find(|source| source.summary_id.to_string() == summary.summary_id)
        {
            if !ideapot_application::AccessService::<dyn ideapot_application::AccessReadPort>::summary_inputs_visible(
                viewer, &snapshot, view.state.owner_id, &source.materials,
            ) {
                summary.available = false;
                summary.answer = None;
                summary.inputs.clear();
                summary.stale.clear();
            } else if summary.available {
                summary.stale = impact.shown_stale(source.output.content_id);
                if let Some(answer) = &mut summary.answer {
                    answer.stale = summary.stale.clone();
                }
            }
        }
    }
    let breadth_depth_checks =
        ideapot_application::present_breadth_depth_checks(viewer, &snapshot, &view, &impact)
            .map_err(|_| ServerFnError::new("session unavailable"))?
            .into_iter()
            .map(|check| {
                use ideapot_application::{AreaImportance, CoverageLevel};
                use ideapot_wire::{AreaImportanceWire, CoverageLevelWire};
                ideapot_wire::BreadthDepthCheckWire {
                    check_id: check.check_id.to_string(),
                    areas: check
                        .areas
                        .into_iter()
                        .map(|area| ideapot_wire::CheckAreaWire {
                            label: area.label,
                            importance: match area.importance {
                                AreaImportance::Normal => AreaImportanceWire::Normal,
                                AreaImportance::High => AreaImportanceWire::High,
                            },
                            requested: area.requested,
                            level: area.level.map(|level| match level {
                                CoverageLevel::Covered => CoverageLevelWire::Covered,
                                CoverageLevel::Shallow => CoverageLevelWire::Shallow,
                                CoverageLevel::Missing => CoverageLevelWire::Missing,
                            }),
                            note: area.note,
                        })
                        .collect(),
                    answer: ai_answer_wire(check.answer),
                    missing_members: check
                        .missing_members
                        .into_iter()
                        .map(|member| ideapot_wire::MissingMemberPerspectiveWire {
                            handle: member.handle,
                        })
                        .collect(),
                    members_changed: check.members_changed,
                    records_used: ideapot_wire::RecordsUsedWire {
                        perspective_records: check.records_used.perspective_records,
                        materials: check.records_used.materials,
                        related_reasons: check.records_used.related_reasons,
                    },
                    proposals: check.proposals.map(|proposals| {
                        use ideapot_application::ProposalSource;
                        ideapot_wire::KeyQuestionProposalsWire {
                            status: match proposals.status {
                                ProposalSource::Current => {
                                    ideapot_wire::ProposalStatusWire::Current
                                }
                                ProposalSource::Stale => ideapot_wire::ProposalStatusWire::Stale,
                                ProposalSource::Revoked => {
                                    ideapot_wire::ProposalStatusWire::Revoked
                                }
                            },
                            questions: proposals
                                .questions
                                .into_iter()
                                .map(|question| ideapot_wire::ProposedKeyQuestionWire {
                                    proposal: question.proposal,
                                    question: question.question,
                                    misunderstandings: question.misunderstandings,
                                })
                                .collect(),
                            adopted_for_topic_version: proposals.adopted_for_topic_version,
                            replaces_current: proposals.replaces_current,
                        }
                    }),
                }
            })
            .collect();
    let wording_clarifications = crate::wording_clarification::clarification_wires(
        ideapot_application::present_wording_clarifications(viewer, &snapshot, &view, &impact)
            .map_err(|_| ServerFnError::new("session unavailable"))?,
    );
    let claim_drafts = ideapot_application::present_claim_drafts(viewer, &snapshot, &view, &impact)
        .map_err(|_| ServerFnError::new("session unavailable"))?;
    let automatic_runs = ideapot_application::services::automatic_questions::present_automatic_runs(
        viewer, &snapshot, &view, &impact,
    );
    let turns = view
        .turns
        .into_iter()
        .map(|turn| {
            let mut answer = serde_json::from_str::<ideapot_application::ModelAnswer>(&turn.answer)
                .map_err(|_| ServerFnError::new("session unavailable"))?;
            impact.present(turn.answer_ref.content_id, &mut answer);
            Ok(AiSessionTurnWire {
                turn_id: turn.answer_ref.content_id.to_string(),
                question: turn.question,
                facilitation_mode: turn
                    .provenance
                    .and_then(|provenance| provenance.facilitation_mode),
                answer: ai_answer_wire(answer),
            })
        })
        .collect::<Result<Vec<_>, ServerFnError>>()?;
    Ok(AiSessionWire {
        session_id: view.state.session_id.to_string(),
        topic_id: view.state.topic_id.to_string(),
        question_limit: view.state.question_limit,
        questions_used: view.state.questions_used,
        remaining: view
            .state
            .question_limit
            .saturating_sub(view.state.questions_used),
        exhausted: view.state.exhausted,
        resumed: view.state.resumed,
        turns,
        insights,
        summaries,
        breadth_depth_checks,
        wording_clarifications,
        claim_drafts,
        automatic_runs,
    })
}

/// Load a topic's private S-03 panel; an unavailable/foreign topic is indistinguishable.
#[cfg(feature = "server")]
pub async fn load_topic_ai(
    topic_id: String,
) -> Result<(String, String, String, Option<AiSessionWire>), ServerFnError> {
    load_topic_ai_snapshot(topic_id)
        .await
        .map(|(value, _)| value)
}

/// A refusal of a topic read. Every refusal branch of the topic read answers
/// with this code, so a missing, an inaccessible and an unresolvable topic
/// cannot be told apart.
#[cfg(feature = "server")]
pub(crate) fn topic_refused(message: &'static str) -> ServerFnError {
    refused(message, ideapot_wire::MessageCodeWire::TopicUnavailable)
}

/// `persistence_failure` for the topic read: `NotFound` and `Denied` are
/// refusals; every other failure stays a transient error.
#[cfg(feature = "server")]
pub(crate) fn topic_read_failure(
    error: ideapot_application::PortError,
    operation: &str,
) -> ServerFnError {
    use ideapot_application::PortError;
    match error {
        PortError::NotFound => topic_refused("not found"),
        PortError::Denied => topic_refused("request denied"),
        other => persistence_failure(other, operation),
    }
}

#[cfg(feature = "server")]
async fn load_topic_ai_snapshot(
    topic_id: String,
) -> Result<
    (
        (String, String, String, Option<AiSessionWire>),
        ideapot_kernel::LedgerPosition,
    ),
    ServerFnError,
> {
    let state = app_state();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| topic_refused("unauthenticated"))?;
    let owner =
        Uuid::parse_str(&principal.actor.id).map_err(|_| topic_refused("unauthenticated"))?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| topic_refused("not found"))?;
    let access = ideapot_application::AccessService::new(
        state
            .topic_access
            .clone()
            .ok_or_else(|| topic_refused("not found"))?,
    );
    if access
        .topic_access(owner, topic_id)
        .await
        .map_err(|error| topic_read_failure(error, "topic access"))?
        .is_none_or(|decision| !decision.allowed)
    {
        return Err(topic_refused("not found"));
    }
    let reader = state
        .ai_session_read
        .as_deref()
        .ok_or_else(|| ServerFnError::new("topic unavailable"))?;
    let topic = reader
        .topic_content(topic_id)
        .await
        .map_err(|error| topic_read_failure(error, "topic"))?
        .ok_or_else(|| topic_refused("not found"))?;
    let mut position = topic.reflected_position;
    let mut session = None;
    for (session_id, session_owner) in reader
        .session_facts_for_topic(topic_id)
        .await
        .map_err(|error| topic_read_failure(error, "topic sessions"))?
    {
        if access
            .session_access(owner, topic_id, session_owner)
            .await
            .map_err(|error| topic_read_failure(error, "session access"))?
            .is_some_and(|decision| decision.allowed)
        {
            if let Some(view) = reader
                .session_content(session_id)
                .await
                .map_err(|error| topic_read_failure(error, "session"))?
            {
                position = position.min(view.authorization_position);
                session = match session_payload(view).await {
                    Ok(payload) => Some(payload),
                    Err(error) => {
                        // The payload failed: a lost topic access is a refusal,
                        // any other cause stays the original (transient) error.
                        let lost = match access.topic_access(owner, topic_id).await {
                            Ok(decision) => decision.is_none_or(|decision| !decision.allowed),
                            Err(
                                ideapot_application::PortError::NotFound
                                | ideapot_application::PortError::Denied,
                            ) => true,
                            Err(_) => false,
                        };
                        return Err(if lost {
                            topic_refused("not found")
                        } else {
                            error
                        });
                    }
                };
            }
            break;
        }
    }
    if access
        .topic_access(owner, topic_id)
        .await
        .map_err(|error| topic_read_failure(error, "topic access"))?
        .is_none_or(|decision| !decision.allowed)
    {
        return Err(topic_refused("not found"));
    }
    Ok((
        (
            topic_id.to_string(),
            topic.title_text,
            topic.purpose_text,
            session,
        ),
        position,
    ))
}

#[server]
pub async fn load_topic_ai_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<
    ideapot_wire::ReflectedReadWire<(String, String, String, Option<AiSessionWire>)>,
    ServerFnError,
> {
    let (value, position) = load_topic_ai_snapshot(topic_id).await?;
    crate::live_updates::reflected(value, position, minimum)
}

#[cfg(feature = "server")]
pub(crate) fn reuse_service() -> Result<ideapot_application::ReuseCandidates<'static>, ServerFnError>
{
    let state = app_state();
    Ok(ideapot_application::ReuseCandidates::new(
        state
            .ai_session_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("earlier answers unavailable"))?,
        state
            .workbench_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("earlier answers unavailable"))?,
        state.ledger_reader.as_ref(),
    ))
}

#[cfg(feature = "server")]
pub(crate) async fn reuse_asker() -> Result<Uuid, ServerFnError> {
    let state = app_state();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("unauthenticated"))
}

#[server]
pub async fn find_reuse_candidates(
    topic_id: String,
    question: String,
    facilitation_mode: Option<String>,
) -> Result<Vec<ideapot_wire::ReuseCandidateWire>, ServerFnError> {
    let asker = reuse_asker().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    reuse_service()?
        .find(
            asker,
            &[asker],
            topic_id,
            &question,
            facilitation_mode.as_deref(),
        )
        .await
        .map_err(|error| persistence_failure(error, "earlier answers"))
}

#[server]
pub async fn read_reuse_candidate(
    topic_id: String,
    session_id: String,
    turn_id: String,
) -> Result<Option<ideapot_wire::ReuseCandidateWire>, ServerFnError> {
    let asker = reuse_asker().await?;
    let (Ok(topic_id), Ok(session_id), Ok(turn_id)) = (
        Uuid::parse_str(&topic_id),
        Uuid::parse_str(&session_id),
        Uuid::parse_str(&turn_id),
    ) else {
        return Ok(None);
    };
    reuse_service()?
        .read(asker, &[asker], topic_id, session_id, turn_id)
        .await
        .map_err(|error| persistence_failure(error, "earlier answer"))
}

#[server]
pub async fn open_topic_ai_session(topic_id: String) -> Result<AiSessionWire, ServerFnError> {
    let state = app_state();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    if state.ai_model.is_none()
        || state
            .ai_model_id
            .as_deref()
            .is_none_or(|model| model.trim().is_empty())
        || state.ai_question_limit.is_none()
        || state
            .ai_context_input_budget
            .is_none_or(|budget| budget == 0)
    {
        return Err(ServerFnError::new("request denied"));
    }
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let result = ideapot_application::open_ai_session(
        state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("session unavailable"))?,
        state
            .ai_session_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("session unavailable"))?,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &principal,
        topic_id,
        state.ai_question_limit,
    )
    .await
    .map_err(ai_session_failure)?;
    let (_, view) = owned_ai_session(&result.session_id.to_string()).await?;
    session_payload(view).await
}

/// Asks the session's model a private question. The response is the
/// question's progress stream (`crate::job_progress`): its stages, then
/// exactly one outcome, a refusal included; the client reads it with
/// `job_progress::read_job_stream`.
#[server]
pub async fn ask_topic_ai(
    request: ideapot_wire::AskTopicAiRequestWire,
) -> Result<dioxus::fullstack::ByteStream, ServerFnError> {
    Ok(crate::job_progress::job_stream(question_job(request)).await)
}

/// The checks `ask_topic_ai` makes before the question runs, in order: the
/// requester's session, the model, the limits, then the ids.
#[cfg(feature = "server")]
async fn question_job(
    request: ideapot_wire::AskTopicAiRequestWire,
) -> Result<crate::job_progress::Job, ServerFnError> {
    let ideapot_wire::AskTopicAiRequestWire {
        session_id,
        command_id,
        question,
        objection_id,
        facilitation_mode,
    } = request;
    let (state, view) = owned_ai_session(&session_id).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| ServerFnError::new("AI response unavailable"))?
        .to_owned();
    if state.ai_question_limit.is_none()
        || state
            .ai_context_input_budget
            .is_none_or(|budget| budget == 0)
    {
        return Err(ServerFnError::new("request denied"));
    }
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    let objection_id = objection_id
        .map(|id| Uuid::parse_str(&id).map_err(|_| ServerFnError::new("not found")))
        .transpose()?;
    let probe = if state.ai_stage_hook.is_some() {
        question.clone()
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
            work: crate::job_progress::JobWork::Question {
                question,
                objection_id,
                facilitation_mode,
            },
        },
    )
}

/// Runs the owner's breadth and depth check as its progress stream
/// (`crate::job_progress`); a non-owner or unknown session gets the same
/// "not found" refusal as a missing one.
#[server]
pub async fn check_topic_breadth_depth(
    request: ideapot_wire::BreadthDepthCheckRequestWire,
) -> Result<dioxus::fullstack::ByteStream, ServerFnError> {
    Ok(crate::job_progress::job_stream(check_job(request)).await)
}

/// The checks `check_topic_breadth_depth` makes before the check runs, in
/// order: the requester's session, the model, the limits, then the ids.
#[cfg(feature = "server")]
async fn check_job(
    request: ideapot_wire::BreadthDepthCheckRequestWire,
) -> Result<crate::job_progress::Job, ServerFnError> {
    use ideapot_wire::AreaImportanceWire;
    let ideapot_wire::BreadthDepthCheckRequestWire {
        session_id,
        command_id,
        areas,
    } = request;
    let (state, view) = owned_ai_session(&session_id).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| ServerFnError::new("AI response unavailable"))?
        .to_owned();
    if state.ai_question_limit.is_none()
        || state
            .ai_context_input_budget
            .is_none_or(|budget| budget == 0)
    {
        return Err(ServerFnError::new("request denied"));
    }
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    let probe = if state.ai_stage_hook.is_some() {
        areas
            .iter()
            .map(|area| area.label.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    };
    let areas = areas
        .into_iter()
        .map(|area| ideapot_application::CheckArea {
            label: area.label,
            importance: match area.importance {
                AreaImportanceWire::Normal => ideapot_application::AreaImportance::Normal,
                AreaImportanceWire::High => ideapot_application::AreaImportance::High,
            },
        })
        .collect();
    crate::job_progress::Job::accepted(
        state,
        &view,
        principal,
        crate::job_progress::JobRequest {
            session_id,
            command_id,
            model_id,
            probe,
            work: crate::job_progress::JobWork::Check { areas },
        },
    )
}

/// Requests the owner's private AI claim draft from the selected exact
/// material versions as its progress stream (`crate::job_progress`); a
/// non-owner or unknown session gets the same "not found" refusal as a
/// missing one, and no claim is recorded until the owner adopts the draft.
#[server]
pub async fn propose_claim_draft_job(
    request: ideapot_wire::ClaimDraftRequestWire,
) -> Result<dioxus::fullstack::ByteStream, ServerFnError> {
    Ok(crate::job_progress::job_stream(claim_draft_job(request)).await)
}

/// The checks `propose_claim_draft_job` makes before the draft runs, in
/// order: the requester's session, the model, then the limits. A claim draft
/// has no text of the requester's own: only when a stage hook is set (a test
/// build) is the authorized topic's title read as its probe.
#[cfg(feature = "server")]
async fn claim_draft_job(
    request: ideapot_wire::ClaimDraftRequestWire,
) -> Result<crate::job_progress::Job, ServerFnError> {
    let ideapot_wire::ClaimDraftRequestWire {
        session_id,
        command_id,
        materials,
    } = request;
    let (state, view) = owned_ai_session(&session_id.to_string()).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| ServerFnError::new("AI response unavailable"))?
        .to_owned();
    if state.ai_question_limit.is_none()
        || state
            .ai_context_input_budget
            .is_none_or(|budget| budget == 0)
    {
        return Err(ServerFnError::new("request denied"));
    }
    let probe = match (
        state.ai_stage_hook.is_some(),
        state.ai_session_read.as_deref(),
    ) {
        (true, Some(reader)) => reader
            .topic_content(view.state.topic_id)
            .await
            .ok()
            .flatten()
            .map(|topic| topic.title_text)
            .unwrap_or_default(),
        _ => String::new(),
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
            work: crate::job_progress::JobWork::ClaimDraft { materials },
        },
    )
}

/// Starts the owner's automatic questions for their session as the progress
/// stream of one job (`crate::job_progress`): one question is proposed, and
/// the run then waits for the owner's answer. Only this explicit request
/// starts a run; reading, refreshing or resuming a session never does. A
/// non-owner or unknown session gets the same "not found" as a missing one.
#[server]
pub async fn propose_automatic_questions_job(
    request: ideapot_wire::StartAutomaticQuestionsWire,
) -> Result<dioxus::fullstack::ByteStream, ServerFnError> {
    let ideapot_wire::StartAutomaticQuestionsWire {
        session_id,
        command_id,
    } = request;
    Ok(crate::job_progress::job_stream(automatic_questions_job(
        session_id,
        command_id,
        crate::job_progress::JobWork::AutomaticStart,
    ))
    .await)
}

/// The owner's answer to one pending automatic question, as the progress
/// stream of one job: the answer is recorded and the run's next question is
/// proposed, or the run ends. Run and question are named by the handles the
/// owner was shown; the topic and owner are implicit, and the answer cannot
/// widen the scope of the run.
#[server]
pub async fn answer_automatic_question_job(
    request: ideapot_wire::AnswerAutomaticQuestionWire,
) -> Result<dioxus::fullstack::ByteStream, ServerFnError> {
    let ideapot_wire::AnswerAutomaticQuestionWire {
        session_id,
        run_id,
        question_id,
        command_id,
        answer,
    } = request;
    Ok(crate::job_progress::job_stream(automatic_questions_job(
        session_id,
        command_id,
        crate::job_progress::JobWork::AutomaticAnswer {
            run_id,
            question_id,
            answer,
        },
    ))
    .await)
}

/// The checks the automatic question jobs make before they run: the
/// requester's session, then for a start the model and the limits. An answer
/// is recorded without a model or a budget when its run asks no next
/// question, so it is not refused here for their absence; the handler refuses
/// a call it cannot make. Only when a stage hook is set (a test build) is a
/// probe built: the owner's own answer, or for a start the authorized topic's
/// title.
#[cfg(feature = "server")]
async fn automatic_questions_job(
    session_id: Uuid,
    command_id: Uuid,
    work: crate::job_progress::JobWork,
) -> Result<crate::job_progress::Job, ServerFnError> {
    let (state, view) = owned_ai_session(&session_id.to_string()).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let configured_model = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .map(str::to_owned);
    let starting = !matches!(&work, crate::job_progress::JobWork::AutomaticAnswer { .. });
    if starting && configured_model.is_none() {
        return Err(ServerFnError::new("AI response unavailable"));
    }
    if starting
        && (state.ai_question_limit.is_none()
            || state
                .ai_context_input_budget
                .is_none_or(|budget| budget == 0))
    {
        return Err(ServerFnError::new("request denied"));
    }
    let model_id = configured_model.unwrap_or_default();
    let probe = match (&work, state.ai_stage_hook.is_some()) {
        (crate::job_progress::JobWork::AutomaticAnswer { answer, .. }, true) => answer.clone(),
        (_, true) => match state.ai_session_read.as_deref() {
            Some(reader) => reader
                .topic_content(view.state.topic_id)
                .await
                .ok()
                .flatten()
                .map(|topic| topic.title_text)
                .unwrap_or_default(),
            None => String::new(),
        },
        (_, false) => String::new(),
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
            work,
        },
    )
}

/// Stops the owner's automatic question run. The stop is no model call: it
/// needs no model, charges nothing and cancels no call already admitted (that
/// call's charge stays). A non-owner, an unknown session and another
/// session's run all get the same "not found".
#[server]
pub async fn stop_automatic_questions(
    request: ideapot_wire::StopAutomaticQuestionsWire,
) -> Result<AiSessionWire, ServerFnError> {
    let ideapot_wire::StopAutomaticQuestionsWire {
        session_id,
        run_id,
        command_id,
    } = request;
    let (state, _) = owned_ai_session(&session_id.to_string()).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    ideapot_application::services::automatic_questions::stop_automatic_questions(
        &ideapot_application::AiSessionCommandPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            reader: state
                .ai_session_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::services::automatic_questions::StopAutomaticQuestionsRequest {
            session_id,
            run_id,
            command_id,
        },
    )
    .await
    .map_err(ai_session_failure)?;
    let (_, view) = owned_ai_session(&session_id.to_string()).await?;
    session_payload(view).await
}

/// Adopts the owner's reviewed selection of one check's proposals as their
/// private key questions. A non-owner, an unknown session and another
/// session's check id all get the same "not found".
#[server]
pub async fn adopt_key_questions(
    request: ideapot_wire::AdoptKeyQuestionsWire,
) -> Result<AiSessionWire, ServerFnError> {
    let ideapot_wire::AdoptKeyQuestionsWire {
        session_id,
        command_id,
        check_id,
        questions,
    } = request;
    let (state, _) = owned_ai_session(&session_id).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let check_id = Uuid::parse_str(&check_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    let selections = questions
        .into_iter()
        .map(|question| ideapot_application::KeyQuestionSelection {
            proposal: question.proposal,
            question: question.question,
        })
        .collect();
    ideapot_application::adopt_key_questions(
        &ideapot_application::services::key_questions::AdoptKeyQuestionsPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            reader: state
                .ai_session_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            workbench: state
                .workbench_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::services::key_questions::AdoptKeyQuestionsRequest {
            session_id,
            command_id,
            check_id,
            selections,
        },
    )
    .await
    .map_err(ai_session_failure)?;
    let (_, view) = owned_ai_session(&session_id.to_string()).await?;
    session_payload(view).await
}

#[server]
pub async fn resume_topic_ai_session(
    session_id: String,
    command_id: String,
) -> Result<AiSessionWire, ServerFnError> {
    let (state, _) = owned_ai_session(&session_id).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    if state.ai_model.is_none()
        || state
            .ai_model_id
            .as_deref()
            .is_none_or(|model| model.trim().is_empty())
        || state.ai_question_limit.is_none()
    {
        return Err(ServerFnError::new("request denied"));
    }
    let session_id = Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    ideapot_application::resume_ai_session(
        state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("session unavailable"))?,
        state
            .ai_session_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("session unavailable"))?,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &principal,
        session_id,
        command_id,
    )
    .await
    .map_err(ai_session_failure)?;
    let (_, view) = owned_ai_session(&session_id.to_string()).await?;
    session_payload(view).await
}

#[cfg(feature = "server")]
pub(crate) fn expert_request_wire(
    summary: ideapot_application::ExpertRequestSummary,
    response: Option<ideapot_application::ExpertResponseSummary>,
    view: &ideapot_application::AiSessionView,
    handles: &std::collections::BTreeMap<Uuid, String>,
) -> ideapot_wire::ExpertRequestWire {
    use ideapot_application::{ExpertRequestBlock, ExpertRequestStatus};
    use ideapot_wire::{ExpertRequestBlockWire, ExpertRequestStatusWire};
    // The browser addresses a turn by its answer content id (`AiSessionTurnWire::turn_id`).
    let source_turn_id = view
        .turns
        .iter()
        .find(|turn| turn.event_id == summary.source_turn_id)
        .map_or_else(
            || summary.source_turn_id.to_string(),
            |turn| turn.answer_ref.content_id.to_string(),
        );
    let recipient_handle = handles.get(&summary.recipient_id).cloned();
    ideapot_wire::ExpertRequestWire {
        request_id: summary.request_id.to_string(),
        session_id: summary.session_id.to_string(),
        topic_id: summary.topic_id.to_string(),
        recipient_id: summary.recipient_id.to_string(),
        question: summary.question,
        reason: summary.reason,
        scope: "recipient".into(),
        context_topic_version: summary.context_topic_version,
        source_turn_id,
        status: match summary.status {
            ExpertRequestStatus::Unresolved => ExpertRequestStatusWire::Unresolved,
            ExpertRequestStatus::Pending => ExpertRequestStatusWire::Pending,
        },
        blocked_by: summary.blocked_by.map(|block| match block {
            ExpertRequestBlock::RecipientUnavailable => {
                ExpertRequestBlockWire::RecipientUnavailable
            }
            ExpertRequestBlock::QuestionLimit => ExpertRequestBlockWire::QuestionLimit,
            ExpertRequestBlock::SessionPaused => ExpertRequestBlockWire::SessionPaused,
        }),
        remaining: summary.remaining,
        recipient_handle,
        recipient_can_see: summary.recipient_can_see,
        sent_at_micros: summary.dispatched_at_micros,
        response: response.and_then(crate::expert_request::expert_response_wire),
    }
}

/// Record a human-confirmed expert clarification request on the owner's
/// session; it is sent (one question debited) only when the budget allows.
#[server]
pub async fn request_expert_clarification(
    request: ideapot_wire::ExpertRequestCreateWire,
) -> Result<ideapot_wire::ExpertRequestWire, ServerFnError> {
    let (state, view) = owned_ai_session(&request.session_id).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    if state.ai_question_limit.is_none() {
        return Err(ServerFnError::new("request denied"));
    }
    let session_id =
        Uuid::parse_str(&request.session_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&request.command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    let recipient_id = Uuid::parse_str(&request.recipient_id)
        .map_err(|_| ServerFnError::new("Choose a related topic member other than yourself"))?;
    let turn_id =
        Uuid::parse_str(&request.source_turn_id).map_err(|_| ServerFnError::new("not found"))?;
    let source_turn_id = view
        .turns
        .iter()
        .find(|turn| turn.answer_ref.content_id == turn_id)
        .map(|turn| turn.event_id)
        .ok_or_else(|| ServerFnError::new("not found"))?;
    let summary = ideapot_application::request_expert_clarification(
        &ideapot_application::ExpertRequestPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            reader: state
                .ai_session_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            workbench: state
                .workbench_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::ExpertClarificationRequest {
            session_id,
            command_id,
            recipient_id,
            source_turn_id,
            question: request.question,
            reason: request.reason,
        },
    )
    .await
    .map_err(ai_session_failure)?;
    let (state, view) = owned_ai_session(&request.session_id).await?;
    let handles = crate::expert_request::member_handles(&state, view.state.topic_id).await?;
    Ok(expert_request_wire(summary, None, &view, &handles))
}

/// Owner's explicit send of an unresolved request, after a limit raise and resume.
#[server]
pub async fn send_expert_request(
    session_id: String,
    request_id: String,
    command_id: String,
) -> Result<ideapot_wire::ExpertRequestWire, ServerFnError> {
    let (state, _) = owned_ai_session(&session_id).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    if state.ai_question_limit.is_none() {
        return Err(ServerFnError::new("request denied"));
    }
    let parsed_session =
        Uuid::parse_str(&session_id).map_err(|_| ServerFnError::new("not found"))?;
    let request_id = Uuid::parse_str(&request_id).map_err(|_| ServerFnError::new("not found"))?;
    let command_id =
        Uuid::parse_str(&command_id).map_err(|_| ServerFnError::new("invalid request"))?;
    let summary = ideapot_application::dispatch_expert_request(
        &ideapot_application::ExpertRequestPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            reader: state
                .ai_session_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            workbench: state
                .workbench_read
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::ExpertRequestDispatchRequest {
            session_id: parsed_session,
            command_id,
            request_id,
        },
    )
    .await
    .map_err(ai_session_failure)?;
    let (state, view) = owned_ai_session(&session_id).await?;
    let handles = crate::expert_request::member_handles(&state, view.state.topic_id).await?;
    Ok(expert_request_wire(summary, None, &view, &handles))
}

#[cfg(feature = "server")]
pub(crate) async fn request_principal(
    identity: &dyn ideapot_application::ports::IdentityPort,
) -> Option<ideapot_application::Principal> {
    identity.current_principal().await.or_else(|| {
        dioxus::fullstack::FullstackContext::current()
            .and_then(|context| context.extension::<ideapot_application::Principal>())
    })
}

/// Read the S-01 list after bringing its global ledger checkpoint to the head.
#[cfg(feature = "server")]
async fn list_topics_snapshot() -> Result<
    (
        Vec<ideapot_wire::TopicListItemWire>,
        ideapot_kernel::LedgerPosition,
    ),
    ServerFnError,
> {
    let state = app_state();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let principal_id =
        Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("unauthenticated"))?;
    let access = ideapot_application::AccessService::new(
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("topic list unavailable"))?,
    );
    let (topics, position) = state
        .topic_list
        .as_ref()
        .ok_or_else(|| ServerFnError::new("topic list unavailable"))?
        .list_topics(principal_id)
        .await
        .map_err(|error| persistence_failure(error, "topic list"))?;
    let current_ids = access
        .visible_topic_ids(principal_id)
        .await
        .map_err(|error| persistence_failure(error, "topic list"))?;
    let current_ids: std::collections::HashSet<_> = current_ids.into_iter().collect();
    use ideapot_application::{ports::AccessReadPort, AccessService};
    Ok((
        topics
            .into_iter()
            .filter(|(topic, facts)| {
                AccessService::<dyn AccessReadPort>::topic_decision(principal_id, facts).allowed
                    && current_ids.contains(&topic.topic_id)
            })
            // The topic version of the snapshot the access decision read: the
            // one the context header shows.
            .map(|(topic, facts)| ideapot_wire::TopicListItemWire {
                topic_id: topic.topic_id,
                title: topic.title,
                version: facts.facts.version,
                cursor: topic.cursor,
            })
            .collect(),
        position,
    ))
}

#[server]
pub async fn list_topics_reflected(
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<Vec<ideapot_wire::TopicListItemWire>>, ServerFnError> {
    let (value, position) = list_topics_snapshot().await?;
    crate::live_updates::reflected(value, position, minimum)
}

/// Open a topic through the application command handler and atomic commit port.
#[server]
pub async fn open_topic(
    request: ideapot_wire::OpenTopicRequestWire,
) -> Result<ideapot_wire::TopicOpenResultWire, ServerFnError> {
    if request.schema_version != ideapot_wire::WIRE_SCHEMA_VERSION {
        return Err(ServerFnError::new("unsupported topic request schema"));
    }
    let state = app_state();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let result = ideapot_application::handle_open_topic(
        state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("topic commit unavailable"))?,
        state.id_port.as_ref(),
        state.clock_port.as_ref(),
        &principal,
        ideapot_application::OpenTopicRequest {
            command_id: request.command_id,
            title: request.title,
            purpose: request.purpose,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(ideapot_wire::TopicOpenResultWire {
        topic_id: result.topic_id,
        title: ideapot_wire::TopicContentRefWire {
            content_id: result.title.content_id,
            version: result.title.version,
        },
        purpose: ideapot_wire::TopicContentRefWire {
            content_id: result.purpose.content_id,
            version: result.purpose.version,
        },
        version: result.version,
        cursor: result.cursor,
    })
}
// The five functions from here to `preview_comment` belong to the previous-generation
// `/session` screen (P7, D32). Their files stay, but each is two items: the server build
// has the plain function and registers no endpoint for it, and the client build has the
// `#[server]` stub the preserved components call. No request can reach them;
// `crates/server/tests/legacy_server_fns.rs` pins that.
/// The client call of the previous-generation artifact load; the server registers no
/// endpoint for it.
#[cfg(not(feature = "server"))]
#[server]
pub async fn load_artifact(artifact_id: String) -> Result<RenderedArtifact, ServerFnError> {
    unreachable!()
}

/// Load and render an artifact from the ledger.
#[cfg(feature = "server")]
pub async fn load_artifact(artifact_id: String) -> Result<RenderedArtifact, ServerFnError> {
    let state = app_state();
    request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let stream_id = Uuid::parse_str(&artifact_id)
        .map_err(|e| ServerFnError::new(format!("invalid artifact id: {e}")))?;

    let events = state
        .ledger_reader
        .load_events(stream_id)
        .await
        .map_err(|error| persistence_failure(error, "artifact"))?;

    let summary = ArtifactSummary::fold(stream_id, &events);

    let (markdown_body, span_anchors) = events
        .iter()
        .rev()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::ArtifactImported(evt) => {
                Some((evt.markdown_body.clone(), evt.span_anchors.clone()))
            }
            DomainEvent::ArtifactVersionCreated(evt) => {
                Some((evt.markdown_body.clone(), evt.span_anchors.clone()))
            }
            _ => None,
        })
        .ok_or_else(|| ServerFnError::new("artifact not found"))?;

    let rendered = state
        .renderer
        .render(RenderInput {
            markdown: markdown_body,
            provenance: ContentProvenance::Human,
        })
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    let anchor_ids: Vec<String> = span_anchors
        .iter()
        .map(|anchor| anchor.anchor_id.clone())
        .collect();
    let html_with_anchors = inject_anchor_ids(&rendered.html, &anchor_ids);

    Ok(RenderedArtifact {
        html: html_with_anchors,
        title: summary.title.unwrap_or_else(|| "Untitled".to_owned()),
        version: summary.current_version.max(1),
        anchor_ids,
    })
}

/// The client call of the previous-generation import; the server registers no endpoint for it.
#[cfg(not(feature = "server"))]
#[server]
pub async fn import_artifact(file_path: String) -> Result<ImportResult, ServerFnError> {
    unreachable!()
}

/// Import a BMAD artifact from a local file path and return the artifact id.
#[cfg(feature = "server")]
pub async fn import_artifact(file_path: String) -> Result<ImportResult, ServerFnError> {
    let state = app_state();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let stream_id = state.id_port.next_uuid();
    let artifact_id = stream_id;
    let command_id = state.id_port.next_uuid();
    let event_id = state.id_port.next_event_id();
    let recorded_at = state.clock_port.now_millis();

    let result = handle_import_artifact(
        state.ledger_writer.as_ref(),
        state.ledger_reader.as_ref(),
        state.acquisition.as_ref(),
        ArtifactCommandInput {
            stream_id,
            command_id,
            artifact_id,
            actor: principal.actor,
            event_id,
            recorded_at,
            source: AcquisitionRequest {
                source_kind: SourceKind::LocalFile,
                uri: file_path,
            },
        },
    )
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    // Ring the durable doorbell for every committed global sequence number so
    // connected subscribers reconcile the new artifact from store truth. The
    // `.map_err` above guarantees we never reach here on a handler error.
    ring_committed_cursors(state.durable_doorbell.as_ref(), &result.sequence_numbers)?;
    Ok(ImportResult {
        artifact_id: artifact_id.to_string(),
    })
}

/// Ring the durable doorbell for every committed global sequence number.
///
/// Called only after a handler succeeds, so the doorbell fires exactly once
/// per committed cursor and never on a handler error. The `i64 → u64`
/// conversion is checked: a negative (impossible-but-defensive) sequence
/// number fails closed rather than wrapping into a bogus cursor.
#[cfg(feature = "server")]
fn ring_committed_cursors(
    doorbell: &(dyn Fn(u64) + Send + Sync),
    sequence_numbers: &[i64],
) -> Result<(), ServerFnError> {
    for &sequence_number in sequence_numbers {
        let cursor = u64::try_from(sequence_number)
            .map_err(|_| ServerFnError::new("command returned an invalid delivery cursor"))?;
        doorbell(cursor);
    }
    Ok(())
}

/// The client call of the preserved comment composer; the server registers no endpoint for it.
#[cfg(not(feature = "server"))]
#[server]
pub async fn post_comment(
    artifact_id: String,
    body: String,
    anchor_id: String,
    text_quote: TextQuotePayload,
    text_position: TextPositionPayload,
    parent_id: Option<String>,
) -> Result<(), ServerFnError> {
    unreachable!()
}

/// Post a new comment anchored to the given span.
#[cfg(feature = "server")]
pub async fn post_comment(
    artifact_id: String,
    body: String,
    anchor_id: String,
    text_quote: TextQuotePayload,
    text_position: TextPositionPayload,
    parent_id: Option<String>,
) -> Result<(), ServerFnError> {
    let state = app_state();
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;

    let artifact_stream_id = Uuid::parse_str(&artifact_id)
        .map_err(|e| ServerFnError::new(format!("invalid artifact id: {e}")))?;
    let comment_stream_id = Uuid::new_v5(&artifact_stream_id, b"comments");
    let command_id = state.id_port.next_uuid();
    let comment_id = state.id_port.next_uuid();
    let recorded_at = state.clock_port.now_millis();
    let event_id = state.id_port.next_event_id();

    let parent_uuid = parent_id
        .as_deref()
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|e| ServerFnError::new(format!("invalid parent id: {e}")))?;

    if text_position.start > text_position.end {
        return Err(ServerFnError::new(
            "invalid text position: start must not exceed end",
        ));
    }

    let span = Span {
        anchor_id,
        text_quote: TextQuoteSelector {
            exact: text_quote.exact,
            prefix: text_quote.prefix,
            suffix: text_quote.suffix,
        },
        text_position: TextPositionSelector {
            start: text_position.start,
            end: text_position.end,
        },
    };

    let result = handle_anchor_comment(
        state.ledger_writer.as_ref(),
        state.ledger_reader.as_ref(),
        CommentCommandInput {
            artifact_stream_id,
            comment_stream_id,
            command_id,
            comment_id,
            recorded_at,
            event_id,
            actor: principal.actor,
        },
        body,
        span,
        parent_uuid,
    )
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let [sequence_number] = result.sequence_numbers.as_slice() else {
        return Err(ServerFnError::new(
            "comment command must commit exactly one durable event",
        ));
    };
    let cursor = u64::try_from(*sequence_number)
        .map_err(|_| ServerFnError::new("comment command returned an invalid delivery cursor"))?;
    (state.durable_doorbell)(cursor);

    Ok(())
}

/// The client call of the preserved comment thread; the server registers no endpoint for it.
#[cfg(not(feature = "server"))]
#[server]
pub async fn load_comments(artifact_id: String) -> Result<Vec<CommentPayload>, ServerFnError> {
    unreachable!()
}

/// Load and render all comments for an artifact.
#[cfg(feature = "server")]
pub async fn load_comments(artifact_id: String) -> Result<Vec<CommentPayload>, ServerFnError> {
    let state = app_state();
    let artifact_uuid = Uuid::parse_str(&artifact_id)
        .map_err(|e| ServerFnError::new(format!("invalid artifact id: {e}")))?;
    let comment_stream_id = Uuid::new_v5(&artifact_uuid, b"comments");

    let events = state
        .ledger_reader
        .load_events(comment_stream_id)
        .await
        .map_err(|error| persistence_failure(error, "comments"))?;

    let view =
        CommentProjection::fold_with_renderer(comment_stream_id, &events, state.renderer.as_ref());

    Ok(view
        .comments
        .into_iter()
        .map(|c| CommentPayload {
            comment_id: c.comment_id.to_string(),
            author_id: c.author_id,
            body_html: c.body_html,
            anchor_id: c.anchor.anchor_id,
            text_quote: TextQuotePayload {
                exact: c.anchor.text_quote.exact.clone(),
                prefix: c.anchor.text_quote.prefix.clone(),
                suffix: c.anchor.text_quote.suffix.clone(),
            },
            text_position: TextPositionPayload {
                start: c.anchor.text_position.start,
                end: c.anchor.text_position.end,
            },
            parent_id: c.parent_id.map(|id| id.to_string()),
            recorded_at: c.recorded_at,
        })
        .collect())
}

/// The client call of the preserved comment preview; the server registers no endpoint for it.
#[cfg(not(feature = "server"))]
#[server]
pub async fn preview_comment(body: String) -> Result<String, ServerFnError> {
    unreachable!()
}

/// Render a comment body preview as sanitized HTML.
#[cfg(feature = "server")]
pub async fn preview_comment(body: String) -> Result<String, ServerFnError> {
    let state = app_state();
    state
        .renderer
        .render(RenderInput {
            markdown: body,
            provenance: ContentProvenance::Human,
        })
        .map(|o| o.html)
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// Best-effort injection of `data-anchor-id` attributes into rendered block tags.
/// Adds the attribute to the first opening tag of each top-level block element in
/// document order until the anchor list is exhausted. Nested block tags receive no
/// attribute.
#[cfg(feature = "server")]
fn inject_anchor_ids(html: &str, anchor_ids: &[String]) -> String {
    let mut out = String::with_capacity(html.len() + anchor_ids.len() * 40);
    let mut anchor_iter = anchor_ids.iter();
    let mut in_tag = false;
    let mut tag_name = String::new();
    let mut chars = html.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '<' if !in_tag => {
                out.push('<');
                if chars.peek() == Some(&'/') {
                    // Closing tag — pass through without tracking.
                    continue;
                }
                in_tag = true;
                tag_name.clear();
            }
            ' ' | '>' | '/' if in_tag && !tag_name.is_empty() => {
                if is_block_tag(&tag_name) && c == ' ' {
                    out.push(' ');
                    if let Some(anchor) = anchor_iter.next() {
                        out.push_str("data-anchor-id=\"");
                        out.push_str(anchor);
                        out.push_str("\" ");
                    }
                    in_tag = false;
                    tag_name.clear();
                } else if c == '>' {
                    if is_block_tag(&tag_name) {
                        if let Some(anchor) = anchor_iter.next() {
                            out.push_str(" data-anchor-id=\"");
                            out.push_str(anchor);
                            out.push('"');
                        }
                    }
                    out.push('>');
                    in_tag = false;
                    tag_name.clear();
                } else {
                    out.push(c);
                }
            }
            c if in_tag && c.is_ascii_alphabetic() => {
                tag_name.push(c);
                out.push(c);
            }
            _ => {
                if in_tag && !tag_name.is_empty() && c == ' ' {
                    if is_block_tag(&tag_name) {
                        out.push(' ');
                        if let Some(anchor) = anchor_iter.next() {
                            out.push_str("data-anchor-id=\"");
                            out.push_str(anchor);
                            out.push_str("\" ");
                        }
                    }
                    tag_name.clear();
                }
                out.push(c);
            }
        }
    }

    out
}

#[cfg(feature = "server")]
fn is_block_tag(name: &str) -> bool {
    matches!(
        name,
        "h1" | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "p"
            | "li"
            | "ul"
            | "ol"
            | "pre"
            | "blockquote"
            | "table"
            | "hr"
    )
}

#[derive(Routable, Clone, PartialEq)]
pub enum Route {
    #[layout(AppLayout)]
    #[route("/")]
    Home {},
    #[route("/login")]
    Login {},
    #[layout(TopicFrame)]
    #[route("/topic/:id", crate::overview::Overview)]
    Topic { id: String },
    #[route("/topics/:topic_id/evidence", crate::workbench::EvidenceArea)]
    Evidence { topic_id: String },
    #[route(
        "/topics/:topic_id/understanding",
        crate::topic_areas::UnderstandingArea
    )]
    Understanding { topic_id: String },
    #[route("/topics/:topic_id/decision", crate::topic_areas::DecisionArea)]
    Decision { topic_id: String },
    #[route("/topics/:topic_id/concepts", crate::relation_list::ConceptsArea)]
    Concepts { topic_id: String },
    #[route("/topics/:topic_id/impact", crate::impact_review::ImpactArea)]
    ImpactReview { topic_id: String },
    #[route("/topics/:topic_id/artifacts", crate::artifact_panel::ArtifactsArea)]
    Artifacts { topic_id: String },
    #[route("/topics/:topic_id/handoff", crate::handoff_area::HandoffArea)]
    Handoff { topic_id: String },
    #[route(
        "/topics/:topic_id/client-relay",
        crate::client_relay_area::ClientRelayArea
    )]
    ClientRelay { topic_id: String },
    #[route(
        "/topics/:topic_id/sharing-settings",
        crate::settings_area::SettingsArea
    )]
    SharingSettings { topic_id: String },
    #[end_layout]
    #[route("/:..segments")]
    NotFound { segments: Vec<String> },
}

/// Chrome-level overlay state of the previous generation's shell: the command
/// palette and one page-local overlay sheet share one modal "slot", so opening
/// either always closes the other. The current shell does not provide it (D68);
/// the preserved `Shell`, `AppHeader` and `CommandPalette` read it from
/// context, and their tests provide it.
#[derive(Clone, Copy)]
pub struct ChromeModal {
    palette_open: Signal<bool>,
    sheet_open: Signal<Option<SheetPanel>>,
}

impl ChromeModal {
    pub fn new(palette_open: Signal<bool>, sheet_open: Signal<Option<SheetPanel>>) -> Self {
        Self {
            palette_open,
            sheet_open,
        }
    }

    pub(crate) fn is_palette_open(&self) -> bool {
        *self.palette_open.read()
    }

    pub(crate) fn open_palette(&mut self) {
        self.sheet_open.set(None);
        self.palette_open.set(true);
    }

    pub(crate) fn close_palette(&mut self) {
        self.palette_open.set(false);
    }

    pub(crate) fn active_sheet(&self) -> Option<SheetPanel> {
        *self.sheet_open.read()
    }

    pub(crate) fn open_sheet(&mut self, panel: SheetPanel) {
        self.palette_open.set(false);
        self.sheet_open.set(Some(panel));
    }

    pub(crate) fn close_sheet(&mut self) {
        self.sheet_open.set(None);
    }
}

/// The layout of the topic's ten addresses, its nine areas (overview,
/// evidence and claims, understanding and stance, decision, concepts,
/// impact, artifacts with its two screens: the drafts and the external
/// handoff, client relay, and settings). It keeps one frame per topic id,
/// so the reads, the private AI panel with its forms, the sharing preview,
/// every draft and the handoff's choice, preview and kept requests outlive a
/// move between those screens. The panel is a column beside the area,
/// opened from the context header; a private item's sharing preview opens in
/// the panel below that item's share button, a material's at the head of the
/// area's column.
#[component]
fn TopicFrame() -> Element {
    let route = use_route::<Route>();
    let Some(id) = crate::workspace_nav::topic_id_of(&route).map(str::to_owned) else {
        return rsx! {};
    };
    rsx! {
        TopicScope { id: id.clone(),
            FrameTopic { id }
        }
    }
}

/// Renders `children` for one topic and again, from nothing, for another: a `key`
/// remounts only inside a list (Dioxus never compares the keys of a single
/// node), so the one topic is the one item of a keyed loop. Everything the
/// frame owns (its reads, latch, drafts, requests and previews) lives below
/// this and so never outlives the topic it was made for.
#[component]
fn TopicScope(id: String, children: Element) -> Element {
    rsx! {
        for id in [id] {
            Fragment { key: "{id}", {children.clone()} }
        }
    }
}

/// A refusal a test provides in place of the browser's refused topic read.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct SeededRefusal(pub(crate) crate::refusal::Refusal);

fn area_route(area: Area, topic_id: String) -> Route {
    match area {
        Area::Evidence => Route::Evidence { topic_id },
        Area::Understanding => Route::Understanding { topic_id },
        Area::Decision => Route::Decision { topic_id },
        Area::Concepts => Route::Concepts { topic_id },
        Area::Impact => Route::ImpactReview { topic_id },
        Area::Artifacts => Route::Artifacts { topic_id },
        Area::ClientRelay => Route::ClientRelay { topic_id },
        Area::SharingSettings => Route::SharingSettings { topic_id },
        _ => Route::Topic { id: topic_id },
    }
}

/// The route of the screen of `area` that shows `anchor`: the area's own,
/// except an export record, which the artifacts area shows on its handoff
/// screen.
fn anchor_route(anchor: &str, area: Area, topic_id: String) -> Route {
    if crate::topic_links::on_handoff_screen(anchor, area) {
        Route::Handoff { topic_id }
    } else {
        area_route(area, topic_id)
    }
}

#[component]
fn FrameTopic(id: String) -> Element {
    let t = use_text();
    let route = use_route::<Route>();
    let area = use_memo(use_reactive!(
        |route| Area::of(&route).unwrap_or(Area::Overview)
    ));
    let context = use_context::<TopicContext>();
    let latch = use_signal(crate::topic_frame::FrameLatch::default);
    let workbench_revision = use_signal(|| 0_u64);
    let assistant = crate::private_facilitator::use_assistant_state();
    let sharing = crate::sharing_preview::use_sharing_state(assistant.session, workbench_revision);
    let expert = crate::expert_records::use_expert_state(assistant.session_revision);
    // The frame (and the private panel beside the outlet) outlives a move
    // between screens: a success sentence of a share, a stop, a sent expert
    // request or a claim draft ends when the route changes, and an answer
    // sent before the move is told no sentence on the screen reached.
    use_effect(use_reactive!(|route| {
        let _ = &route;
        sharing.screen_left();
        assistant.claim_drafts.screen_left();
        expert.screen_left();
    }));
    let suggestions = crate::wording_suggestions::use_suggestion_state(assistant.session);
    let mut session = assistant.session;
    let mut resource = crate::topic_frame::use_topic_read_from(
        id.clone(),
        crate::topic_frame::ReadTriggers {
            revision: assistant.session_revision,
            reload: context.read_again,
            active: None,
        },
        latch,
        load_topic_ai_reflected,
    );
    let mut loaded_cursor = use_signal(|| None::<String>);
    let mut loaded_topic_id = use_signal(|| None::<String>);
    let mut selected_objection = use_signal(|| None::<Uuid>);
    let mut perspective_target = use_signal(|| None::<crate::topic_frame::DetailRequest>);
    let claim_form = crate::claim_form::use_claim_form_state(workbench_revision);
    let workbench_forms = crate::topic_frame::use_workbench_forms(workbench_revision);
    let material_forms = crate::material_forms::use_material_forms(workbench_revision);
    // The frame reads the workbench once for all four screens; a screen that
    // moves keeps the read, the drafts and the content view.
    let read_again = context.read_again;
    let workbench = crate::workbench::use_workbench_read(
        id.clone(),
        perspective_target,
        workbench_revision,
        read_again,
        selected_objection,
        latch,
    );
    // The understanding and the agreement are read here too, once for all four
    // screens (the overview's state line, the member table of both panels, the
    // header's one line of how current it all is).
    let understanding_revision = use_signal(|| 0_u64);
    let agreement_revision = use_signal(|| 0_u64);
    let understanding = crate::understanding::use_understanding_read(
        id.clone(),
        understanding_revision,
        read_again,
        latch,
    );
    let agreement =
        crate::agreement::use_agreement_read(id.clone(), agreement_revision, read_again, latch);
    // The concepts read is the frame's too, but it starts only once the
    // concepts screen first opens (`concepts_active`), then lives with the
    // frame; a confirmed S-06 command reads it again (`concepts_revision`).
    let concepts_revision = use_signal(|| 0_u64);
    let concepts_active = use_signal(|| false);
    let concepts = crate::relation_list::use_concepts_read(
        id.clone(),
        concepts_revision,
        read_again,
        latch,
        concepts_active,
    );
    // So are the impact and executions reads, which start only once the
    // impact screen first opens (`impact_active`) and then live with the
    // frame; a confirmed S-09 command reads both again (`impact_revision`).
    let impact_revision = use_signal(|| 0_u64);
    let impact_active = use_signal(|| false);
    let impact_triggers = crate::topic_frame::ReadTriggers {
        revision: impact_revision,
        reload: read_again,
        active: Some(impact_active),
    };
    let impact = crate::topic_frame::use_impact_read(id.clone(), impact_triggers, latch);
    let executions = crate::topic_frame::use_executions_read(id.clone(), impact_triggers, latch);
    // The attention list's read and read marks are the frame's too: they
    // start once the overview or the impact area first opens
    // (`attention.active`) and then live with the frame, so a mark answered
    // after the screen is left, a live change and a refusal are all seen.
    let attention = crate::attention::use_topic_attention(id.clone(), read_again, latch);
    // The artifacts and handoff reads are the frame's too: they start once a
    // screen of the artifacts area first opens (`artifacts_active`) and then
    // live with the frame; a confirmed draft command reads the artifacts
    // again (`artifacts_revision`), a settled export or delivery the handoff
    // (`handoff_revision`).
    let artifacts_active = use_signal(|| false);
    let artifacts_revision = use_signal(|| 0_u64);
    let handoff_revision = use_signal(|| 0_u64);
    let artifacts = crate::topic_frame::use_artifacts_read(
        id.clone(),
        crate::topic_frame::ReadTriggers {
            revision: artifacts_revision,
            reload: read_again,
            active: Some(artifacts_active),
        },
        latch,
    );
    let handoff_read = crate::topic_frame::use_handoff_read(
        id.clone(),
        crate::topic_frame::ReadTriggers {
            revision: handoff_revision,
            reload: read_again,
            active: Some(artifacts_active),
        },
        latch,
    );
    // The client relay read is the frame's too: it starts once the client
    // relay screen first opens (`client_relay_active`), the summary read
    // once the overview first opens (`relay_summary_active`), and both then
    // live with the frame; a confirmed S-11 command reads both again
    // (`client_relay_revision`).
    let client_relay_active = use_signal(|| false);
    let relay_summary_active = use_signal(|| false);
    let client_relay_revision = use_signal(|| 0_u64);
    let client_relay = crate::topic_frame::use_client_relay_read(
        id.clone(),
        crate::topic_frame::ReadTriggers {
            revision: client_relay_revision,
            reload: read_again,
            active: Some(client_relay_active),
        },
        latch,
    );
    let client_relay_summary = crate::topic_frame::use_relay_summary_read(
        id.clone(),
        crate::topic_frame::ReadTriggers {
            revision: client_relay_revision,
            reload: read_again,
            active: Some(relay_summary_active),
        },
        latch,
    );
    // So are the sharing policy read and the person's notification settings
    // read: they start once the settings screen first opens
    // (`settings_active`); a confirmed save reads both again
    // (`settings_revision`). The notification settings are the person's, so
    // their read stays outside the latch.
    let settings_active = use_signal(|| false);
    let settings_revision = use_signal(|| 0_u64);
    let sharing_policy = crate::topic_frame::use_sharing_policy_read(
        id.clone(),
        crate::topic_frame::ReadTriggers {
            revision: settings_revision,
            reload: read_again,
            active: Some(settings_active),
        },
        latch,
    );
    // The connector scopes read is the settings screen's too (a read-only
    // section): it starts with that screen and follows the topic's live
    // changes; nothing on the screen writes it, so it has no revision of its
    // own.
    let connector_scopes_revision = use_signal(|| 0_u64);
    let connector_scopes = crate::topic_frame::use_connector_scopes_read(
        id.clone(),
        crate::topic_frame::ReadTriggers {
            revision: connector_scopes_revision,
            reload: read_again,
            active: Some(settings_active),
        },
        latch,
    );
    let notifications =
        crate::topic_frame::use_notification_read(settings_revision, read_again, settings_active);
    // The deployment's automation limit starts once the settings screen or
    // the private panel's automatic questions first show it.
    let automation_active = use_signal(|| false);
    let automation_policy =
        crate::topic_frame::use_automation_policy_read(id.clone(), read_again, automation_active);
    // The topic's model data-processing approvals start with the settings
    // screen too; a write of the panel reads them again.
    let data_processing_revision = use_signal(|| 0_u64);
    let data_processing = crate::topic_frame::use_data_processing_read(
        id.clone(),
        data_processing_revision,
        read_again,
        settings_active,
    );
    let understanding_forms =
        crate::understanding_forms::use_understanding_forms(understanding_revision);
    let agreement_forms = crate::agreement_forms::use_agreement_forms(agreement_revision);
    // The concept forms are the frame's too; an explicit read again of the
    // concepts read reaches them whichever screen is shown.
    let concept_forms = crate::concept_forms::use_concept_forms(concepts_revision);
    crate::concept_forms::use_concept_reload(concept_forms, concepts);
    // So are the S-09 forms: a confirmed one reads the impact and executions
    // again (the decision area's no-change confirmation: the agreement), and
    // an explicit read again of the impact or agreement read reaches them
    // whichever screen is shown.
    let impact_forms = crate::impact_forms::use_impact_forms(impact_revision, agreement_revision);
    crate::impact_forms::use_impact_reload(impact_forms, impact, agreement);
    // And the S-10 draft forms: a confirmed one reads the artifacts again,
    // and an explicit read again of the artifacts read reaches them whichever
    // screen is shown.
    let artifact_forms = crate::artifact_forms::use_artifact_forms(artifacts_revision);
    crate::artifact_forms::use_artifact_reload(artifact_forms, artifacts);
    // And the S-11 forms: a confirmed one reads the client relay and its
    // summary again, and the client relay read's explicit reads again and
    // every read (the result preview it may invalidate) reach them whichever
    // screen is shown.
    let client_relay_forms =
        crate::client_relay_forms::use_client_relay_forms(client_relay_revision);
    crate::client_relay_forms::use_client_relay_reload(client_relay_forms, client_relay);
    // And the S-12 forms: a confirmed save reads the sharing policy and the
    // notification settings again, and the policy read's explicit reads
    // again reach them whichever screen is shown.
    let settings_forms = crate::settings_forms::use_settings_forms(settings_revision);
    crate::settings_forms::use_settings_reload(settings_forms, sharing_policy);
    // And the external handoff's choice, preview, export and delivery
    // statements: a settled command reads the handoff again, the handoff
    // read's new candidates, failures and explicit reads again reach the
    // state whichever screen is shown, and the app layout's kept requests of
    // this topic are restored as unknown when the frame is made again.
    let handoff = crate::handoff_forms::use_handoff_state(id.clone(), handoff_revision);
    crate::handoff_forms::use_handoff_reload(handoff, handoff_read);
    // And the decision screen's, with the agreement read they are compared
    // with: a conflicted proposal becomes the revision there.
    let agreement_reload = agreement
        .snapshot()
        .map(|snapshot| (snapshot.reload, snapshot.data.clone()));
    use_effect(use_reactive!(|agreement_reload| {
        if let Some((generation, data)) = agreement_reload {
            agreement_forms.observe_reload(generation, &data);
        }
    }));
    // The same for the understanding screen's forms, by the generation of the
    // understanding read.
    let understanding_reload = understanding.snapshot().map(|snapshot| snapshot.reload);
    use_effect(use_reactive!(|understanding_reload| {
        if let Some(generation) = understanding_reload {
            understanding_forms.observe_reload(generation);
        }
    }));
    // An explicit read again is seen here, not by whichever screen shows a
    // form: a conflicted draft is discarded even while its screen is away.
    let applied_reload = workbench.snapshot().map(|snapshot| snapshot.reload);
    use_effect(use_reactive!(|applied_reload| {
        if let Some(generation) = applied_reload {
            claim_form.observe_reload(generation);
            workbench_forms.observe_reload(generation);
            material_forms.observe_reload(generation);
        }
    }));
    // The import-again and Git registration state is offered to the records
    // and the registration form through the context.
    let online_material = crate::online_material::use_online_material(
        Uuid::parse_str(&id).unwrap_or_default(),
        read_again(),
        workbench_revision,
    );
    let share_material = use_callback(move |material_id: Uuid| {
        let title = workbench
            .snapshot()
            .and_then(|snapshot| {
                snapshot
                    .data
                    .materials
                    .iter()
                    .find(|material| material.material_id == material_id)
                    .map(|material| material.title.clone())
            })
            .unwrap_or_default();
        sharing.open_item(
            crate::sharing_preview::PreviewPlace::Column,
            crate::sharing_preview::ShareOrigin {
                item: ideapot_wire::ShareSelectionWire::Material { material_id },
                focus_return: format!(
                    "share-{}",
                    crate::form::record_anchor("material", &material_id)
                ),
                from: Msg::PreviewFromMaterial { title },
            },
        );
    });
    use_context_provider(|| TopicFrameState {
        detail_request: perspective_target,
        workbench_revision,
        claim_form,
        workbench_forms,
        material_forms,
        selected_objection,
        assistant,
        sharing,
        expert,
        suggestions,
        workbench,
        understanding,
        agreement,
        understanding_forms,
        agreement_forms,
        concepts,
        concepts_active,
        concept_forms,
        impact,
        executions,
        impact_active,
        impact_forms,
        attention,
        artifacts,
        handoff_read,
        artifacts_active,
        artifact_forms,
        handoff,
        client_relay,
        client_relay_active,
        client_relay_forms,
        client_relay_summary,
        relay_summary_active,
        sharing_policy,
        connector_scopes,
        notifications,
        settings_active,
        automation_policy,
        automation_active,
        data_processing,
        settings_forms,
        share_material,
    });
    use_context_provider(|| AnchorScope {
        topic_id: id.clone(),
        area,
    });
    let mut view = context.view;
    // A topic opens in the exploration view; the choice then lasts through
    // moves between the four screens.
    use_effect(move || view.set(ContentView::Exploration));
    // The panel starts closed on every topic: the header's flag is the
    // shell's, so it outlives the frame the way the content view does.
    let mut assistant_open = context.assistant;
    use_effect(move || assistant_open.set(false));
    {
        let topic = id.clone();
        // A link to a record the current screen does not show (an AI answer's
        // claim link, the official view's way back to exploration): the
        // exploration view, and the screen that shows the record. The evidence
        // screen consumes its own request after scrolling to it.
        use_effect(move || {
            let Some(request) = perspective_target() else {
                return;
            };
            let target = request.target;
            view.set(ContentView::Exploration);
            let current = *area.peek();
            let destination = anchor_area(&target, current);
            if destination != current {
                navigator().push(anchor_route(&target, destination, topic.clone()));
                crate::section_scroll::focus_main_when_settled();
                if destination != Area::Evidence {
                    crate::section_scroll::scroll_into_view_when_drawn(&target);
                    perspective_target.set(None);
                }
            }
        });
    }

    let (refresh_failed, topic_refusal) = {
        let result = resource.read_unchecked();
        (
            matches!(&*result, Some(Err(_))),
            match &*result {
                Some(Err(error)) => topic_read_refusal(error),
                _ => None,
            },
        )
    };
    // A coded refusal of any read removes the protected state: the frame has
    // one refusal, and every read's retained data, the S-07, S-08, S-06, S-09
    // and S-10 forms and the handoff's kept requests go with it (see
    // `use_frame_refusal`).
    let purge_workbench = use_callback(move |refusal: crate::refusal::Refusal| {
        let mut retained = workbench.state;
        retained.write().purge(refusal);
    });
    let refusal = crate::topic_frame::use_frame_refusal(
        topic_refusal.or(workbench.latest_refusal()),
        workbench.refusal(),
        crate::topic_frame::PanelFrame {
            understanding,
            agreement,
            concepts,
            impact,
            executions,
            artifacts,
            handoff_read,
            client_relay,
            client_relay_summary,
            sharing_policy,
            connector_scopes,
            understanding_forms,
            agreement_forms,
            concept_forms,
            impact_forms,
            artifact_forms,
            client_relay_forms,
            settings_forms,
            handoff,
            assistant,
            sharing,
            expert,
            suggestions,
            attention,
            open: context.assistant,
        },
        latch,
        purge_workbench,
    );
    // Tests stand in for the browser's refused read.
    #[cfg(test)]
    let refusal = refusal.or(try_use_context::<SeededRefusal>().map(|seeded| seeded.0));
    let access_denied = refusal.is_some();
    crate::topic_frame::use_refusal_told_to_shell(&id, access_denied);
    // A refusal that replaced this topic on screen (a live revocation) is
    // announced; one met on arrival is the screen's first content.
    let announce_refusal = crate::refusal::use_refusal_announced(
        access_denied,
        loaded_topic_id().as_deref() == Some(id.as_str()),
    );
    if access_denied {
        if loaded_topic_id().is_some() {
            loaded_topic_id.set(None);
            loaded_cursor.set(None);
            selected_objection.set(None);
            perspective_target.set(None);
            claim_form.reset();
            workbench_forms.reset();
            material_forms.reset();
            online_material.reset_git();
            online_material.reset_conversation();
        }
    } else if let Some(Ok(((loaded_id, _title, _purpose, loaded_session), cursor))) =
        &*resource.read_unchecked()
    {
        if loaded_id == &id {
            if loaded_topic_id() != Some(id.clone()) {
                loaded_topic_id.set(Some(id.clone()));
                session.set(loaded_session.clone());
            }
            if expert.frame_cursor(loaded_cursor, cursor) {
                session.set(loaded_session.clone());
            }
        }
    }

    // Keep the last authorized subtree mounted through ordinary refresh errors,
    // so workbench drafts, selections and previews survive until an explicit retry.
    let cursor = if loaded_topic_id() == Some(id.clone()) {
        loaded_cursor()
    } else {
        None
    };
    // How current the screens are, as the header says it in one line.
    let freshness = crate::topic_frame::frame_freshness([
        crate::topic_frame::ReadStatus {
            failed: refresh_failed,
            updating: !resource.finished(),
        },
        workbench.status(),
        understanding.status(),
        agreement.status(),
        concepts.status(),
        impact.status(),
        executions.status(),
        attention.read.status(),
        artifacts.status(),
        handoff_read.status(),
        client_relay.status(),
        client_relay_summary.status(),
        sharing_policy.status(),
        connector_scopes.status(),
        notifications.status(),
    ]);
    // The header's purpose and versions: the applied workbench read of this
    // topic, only while the frame shows an accessible topic.
    let facts = cursor
        .is_some()
        .then(|| workbench.snapshot())
        .flatten()
        .map(|snapshot| HeaderFacts {
            topic_id: id.clone(),
            purpose: snapshot.data.purpose.clone(),
            purpose_version: snapshot.data.purpose_version,
            topic_version: snapshot.data.topic_version,
            purpose_change: snapshot
                .data
                .purpose_change
                .as_ref()
                .map(|change| PurposeChange {
                    by: change.changed_by.clone(),
                    at_micros: change.changed_at_micros,
                    reason: change.reason.clone(),
                }),
            freshness,
        });
    use_effect(use_reactive!(|facts| {
        let mut shown = context.facts;
        shown.set(facts);
    }));
    use_drop(move || {
        let mut shown = context.facts;
        shown.set(None);
    });
    let topic_title = match &*resource.read_unchecked() {
        Some(Ok(((_, title, _, _), _))) => title.clone(),
        _ => String::new(),
    };
    match cursor {
        Some(cursor) => {
            rsx! {
                main {
                    class: "screen",
                    "aria-label": "{t.get(area().label())}",
                    "data-reflected-cursor": "{cursor}",
                    div { class: "topic-workspace",
                        div { class: "screen-column",
                            crate::sharing_preview::SharingPreview {
                                topic_id: id.clone(),
                                place: crate::sharing_preview::PreviewPlace::Column,
                            }
                            crate::sharing_preview::SharingOutcome {
                                place: crate::sharing_preview::PreviewPlace::Column,
                            }
                            Outlet::<Route> {}
                        }
                        crate::private_facilitator::PrivateFacilitator {
                            topic_id: id.clone(),
                            topic_title: topic_title.clone(),
                        }
                    }
                }
            }
        }
        None if refresh_failed || refusal.is_some() => rsx! {
            TopicReadProblem {
                refusal,
                announce: announce_refusal,
                onretry: move |_| {
                    resource.restart();
                    let mut read_again = context.read_again;
                    read_again += 1;
                },
            }
        },
        None => rsx! {
            main { class: "screen",
                p { role: "status", class: "type-meta", "{t.get(Msg::TopicLoading)}" }
            }
        },
    }
}

#[cfg(all(test, feature = "server"))]
mod doorbell_tests {
    use std::cell::RefCell;

    use super::ring_committed_cursors;

    thread_local! {
        static RECORDED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    }

    fn recorded_doorbell(cursor: u64) {
        RECORDED.with(|cell| cell.borrow_mut().push(cursor));
    }

    fn take_recorded() -> Vec<u64> {
        RECORDED.with(|cell| cell.borrow_mut().drain(..).collect())
    }

    #[test]
    fn rings_each_committed_cursor_exactly_once() {
        let doorbell = recorded_doorbell as fn(u64);
        ring_committed_cursors(&doorbell, &[3, 7, 11]).expect("valid cursors should ring");
        assert_eq!(take_recorded(), vec![3, 7, 11]);
    }

    #[test]
    fn rings_nothing_for_empty_sequence_list() {
        let doorbell = recorded_doorbell as fn(u64);
        ring_committed_cursors(&doorbell, &[]).expect("empty list is a no-op");
        assert!(take_recorded().is_empty());
    }

    #[test]
    fn rejects_negative_sequence_with_checked_conversion() {
        let doorbell = recorded_doorbell as fn(u64);
        let result = ring_committed_cursors(&doorbell, &[3, -1, 7]);
        assert!(result.is_err(), "negative sequence must fail closed");
        // The valid cursor before the invalid one rings; the negative aborts
        // before reaching later entries. In production every sequence_number
        // is a positive BIGSERIAL, so all ring.
        assert_eq!(take_recorded(), vec![3]);
    }
}

#[cfg(all(test, feature = "server"))]
mod topic_scope_tests {
    use dioxus::prelude::*;
    use ideapot_kernel::Uuid;

    use super::TopicScope;

    /// The topic the harness shows, and the topic a draft was typed on.
    #[derive(Clone, Copy)]
    struct Shown {
        topic: Signal<String>,
        typed_on: Signal<Option<String>>,
    }

    /// What the frame makes for a topic: the S-07 and S-08 form stores (the
    /// `Uuid::nil()` slot is the one every form of a topic uses).
    #[component]
    fn Frame(id: String) -> Element {
        let shown = use_context::<Shown>();
        let understanding_revision = use_signal(|| 0_u64);
        let agreement_revision = use_signal(|| 0_u64);
        let understanding_forms =
            crate::understanding_forms::use_understanding_forms(understanding_revision);
        let agreement_forms = crate::agreement_forms::use_agreement_forms(agreement_revision);
        let assistant = crate::private_facilitator::use_assistant_state();
        let sharing =
            crate::sharing_preview::use_sharing_state(assistant.session, use_signal(|| 0_u64));
        let mine = id.clone();
        use_effect(move || {
            if shown.typed_on.read().as_deref() == Some(mine.as_str()) {
                let mut key_question = understanding_forms.key_question.slot(Uuid::nil()).on_demand;
                key_question.write().open = true;
                let mut statement = agreement_forms.statement.slot(Uuid::nil()).on_demand;
                statement.write().open = true;
                let mut question = assistant.forms.ask.slot(Uuid::nil()).model;
                question.write().draft.question = format!("Typed on {mine}");
                let mut selection = sharing.selection;
                selection.set(vec![ideapot_wire::ShareSelectionWire::Material {
                    material_id: Uuid::from_u128(5),
                }]);
            }
        });
        let key_question_open = understanding_forms
            .key_question
            .slot(Uuid::nil())
            .on_demand
            .read()
            .open;
        let statement_open = agreement_forms
            .statement
            .slot(Uuid::nil())
            .on_demand
            .read()
            .open;
        let question = assistant
            .forms
            .ask
            .slot(Uuid::nil())
            .model
            .read()
            .draft
            .question
            .clone();
        let selected = sharing.selection.read().len();
        rsx! {
            p { "topic={id} key_question_open={key_question_open} statement_open={statement_open} question={question} selection={selected}" }
        }
    }

    #[component]
    fn Harness() -> Element {
        let shown = use_context::<Shown>();
        rsx! {
            TopicScope { id: shown.topic.read().clone(),
                Frame { id: shown.topic.read().clone() }
            }
        }
    }

    fn render(dom: &mut VirtualDom) -> String {
        for _ in 0..4 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dioxus_ssr::render(dom)
    }

    #[test]
    fn a_draft_typed_on_one_topic_is_gone_on_the_next() {
        let mut dom = VirtualDom::new(Harness);
        let shown = dom.in_scope(ScopeId::ROOT, || Shown {
            topic: Signal::new("a".into()),
            typed_on: Signal::new(None),
        });
        dom.provide_root_context(shown);
        dom.rebuild_in_place();
        assert!(render(&mut dom).contains(
            "topic=a key_question_open=false statement_open=false question= selection=0"
        ));
        // A draft is typed on A (and kept through other screens of A).
        dom.in_runtime(|| {
            let mut typed_on = shown.typed_on;
            typed_on.set(Some("a".into()));
        });
        assert!(
            render(&mut dom).contains("topic=a key_question_open=true statement_open=true question=Typed on a selection=1"),
            "positive control: the draft is there on A"
        );
        // The topic switches to B: nothing of A's survives, so it can never
        // be submitted to B.
        dom.in_runtime(|| {
            let mut topic = shown.topic;
            topic.set("b".into());
        });
        let html = render(&mut dom);
        assert!(
            html.contains(
                "topic=b key_question_open=false statement_open=false question= selection=0"
            ),
            "{html}"
        );
        // And back: A starts empty again too.
        dom.in_runtime(|| {
            let mut topic = shown.topic;
            topic.set("a".into());
            let mut typed_on = shown.typed_on;
            typed_on.set(None);
        });
        let html = render(&mut dom);
        assert!(
            html.contains(
                "topic=a key_question_open=false statement_open=false question= selection=0"
            ),
            "{html}"
        );
    }
}
