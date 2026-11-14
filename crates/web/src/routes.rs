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
use crate::artifacts::{Artifacts, Handoff};
use crate::client_relay::ClientRelay;
use crate::components::shell::SheetPanel;
use crate::concept::Concepts;
use crate::context_header::{ContentView, HeaderFacts, PurposeChange, TopicContext};
use crate::home::Home;
use crate::i18n::{use_text, Msg};
use crate::impact::ImpactReview;
use crate::login::Login;
use crate::not_found::NotFound;
use crate::refusal::{topic_read_refusal, TopicReadProblem};
use crate::sharing_policy::SharingSettings;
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

#[component]
pub(crate) fn PartialPerspectiveNotice(
    perspective: ideapot_wire::PartialPerspectiveWire,
    onfollow: EventHandler<String>,
) -> Element {
    use ideapot_wire::{PerspectiveKindWire, PerspectiveTargetWire};
    if perspective.missing.is_empty() {
        return rsx! {};
    }
    let scope = try_use_context::<crate::topic_links::AnchorScope>();
    let mut counts = [0usize; 4];
    let mut links = Vec::with_capacity(perspective.missing.len());
    for missing in &perspective.missing {
        let (index, singular) = match missing.kind {
            PerspectiveKindWire::UnresolvedDissent => (0, "unresolved dissent"),
            PerspectiveKindWire::Condition => (1, "condition"),
            PerspectiveKindWire::Uncertainty => (2, "uncertainty"),
            PerspectiveKindWire::Objection => (3, "objection"),
        };
        counts[index] += 1;
        let anchor = match &missing.target {
            PerspectiveTargetWire::Claim { id } => format!("claim-{id}"),
            PerspectiveTargetWire::Invariant { id } => format!("invariant-{id}"),
            PerspectiveTargetWire::Objection { id } => format!("objection-{id}"),
            PerspectiveTargetWire::Disputes { from, to } => {
                crate::workbench::relation_anchor("Disputes", from, to)
            }
        };
        let href = match &scope {
            Some(scope) => scope.href(&anchor),
            None => format!("#{anchor}"),
        };
        links.push((href, format!("View {singular} {}", counts[index]), anchor));
    }
    let summary = counts
        .into_iter()
        .zip([
            ("unresolved dissent", "unresolved dissents"),
            ("condition", "conditions"),
            ("uncertainty", "uncertainties"),
            ("objection", "objections"),
        ])
        .filter(|(count, _)| *count > 0)
        .map(|(count, (singular, plural))| {
            format!("{count} {}", if count == 1 { singular } else { plural })
        })
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        div { "data-component": "partial-perspective", class: "mt-2 rounded border border-rule p-3",
            p { span { "aria-hidden": "true", "◐" } " Some perspectives are missing." }
            p { "Records not reflected in this answer: {summary}." }
            for (index, (href, label, anchor)) in links.iter().enumerate() {
                a {
                    key: "{index}", class: "mr-3 inline-block underline", href: "{href}",
                    onclick: {
                        let target = anchor.clone();
                        let moves_screen = !href.starts_with('#');
                        move |event: MouseEvent| {
                            // A modified click keeps the browser's own behavior.
                            if !event.modifiers().is_empty() {
                                return;
                            }
                            // A link to another screen moves through the frame, not the document.
                            if moves_screen {
                                event.prevent_default();
                            }
                            onfollow.call(target.clone())
                        }
                    },
                    "{label}"
                }
            }
        }
    }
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
    let snapshot = state
        .workbench_read
        .as_ref()
        .ok_or_else(|| ServerFnError::new("session unavailable"))?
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
    let impact =
        ideapot_application::services::ai_impact::AiImpact::evaluate(viewer, &snapshot, &view);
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
                summary.stale = impact.stale(source.output.content_id);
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
        ideapot_application::present_wording_clarifications(&view, &impact)
            .map_err(|_| ServerFnError::new("session unavailable"))?,
    );
    let turns = view
        .turns
        .into_iter()
        .map(|turn| {
            let mut answer = serde_json::from_str::<ideapot_application::ModelAnswer>(&turn.answer)
                .map_err(|_| ServerFnError::new("session unavailable"))?;
            answer.stale = impact.stale(turn.answer_ref.content_id);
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

#[server]
pub async fn ask_topic_ai(
    request: ideapot_wire::AskTopicAiRequestWire,
) -> Result<AiSessionWire, ServerFnError> {
    let ideapot_wire::AskTopicAiRequestWire {
        session_id,
        command_id,
        question,
        objection_id,
        facilitation_mode,
    } = request;
    let (state, _) = owned_ai_session(&session_id).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| ServerFnError::new("AI response unavailable"))?;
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
    ideapot_application::ask_question(
        &ideapot_application::AiSessionModelPorts {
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
            content: state
                .topic_content
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            model: state
                .ai_model
                .as_deref()
                .ok_or_else(|| ServerFnError::new("AI response unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::AskQuestionRequest {
            session_id,
            command_id,
            question,
            objection_id,
            facilitation_mode,
            model_id,
            input_budget: state.ai_context_input_budget,
        },
    )
    .await
    .map_err(ai_session_failure)?;
    let (_, view) = owned_ai_session(&session_id.to_string()).await?;
    session_payload(view).await
}

/// Runs the owner's breadth and depth check; a non-owner or unknown session
/// gets the same "not found" as a missing one.
#[server]
pub async fn check_topic_breadth_depth(
    request: ideapot_wire::BreadthDepthCheckRequestWire,
) -> Result<AiSessionWire, ServerFnError> {
    use ideapot_wire::AreaImportanceWire;
    let ideapot_wire::BreadthDepthCheckRequestWire {
        session_id,
        command_id,
        areas,
    } = request;
    let (state, _) = owned_ai_session(&session_id).await?;
    let principal = request_principal(state.identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let model_id = state
        .ai_model_id
        .as_deref()
        .filter(|model| !model.trim().is_empty())
        .ok_or_else(|| ServerFnError::new("AI response unavailable"))?;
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
    ideapot_application::check_breadth_depth(
        &ideapot_application::AiSessionModelPorts {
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
            content: state
                .topic_content
                .as_deref()
                .ok_or_else(|| ServerFnError::new("session unavailable"))?,
            model: state
                .ai_model
                .as_deref()
                .ok_or_else(|| ServerFnError::new("AI response unavailable"))?,
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        &principal,
        ideapot_application::CheckBreadthDepthRequest {
            session_id,
            command_id,
            areas,
            model_id,
            input_budget: state.ai_context_input_budget,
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
            .map(|(topic, _)| ideapot_wire::TopicListItemWire {
                topic_id: topic.topic_id,
                title: topic.title,
                version: topic.version,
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
/// Load and render an artifact from the ledger.
#[server]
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

/// Import a BMAD artifact from a local file path and return the artifact id.
#[server]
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

/// Post a new comment anchored to the given span.
#[server]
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

/// Load and render all comments for an artifact.
#[server]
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

/// Render a comment body preview as sanitized HTML.
#[server]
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
    #[end_layout]
    #[route("/topics/:topic_id/sharing-settings")]
    SharingSettings { topic_id: String },
    #[route("/topics/:topic_id/impact")]
    ImpactReview { topic_id: String },
    #[route("/topics/:topic_id/client-relay")]
    ClientRelay { topic_id: String },
    #[route("/topics/:topic_id/artifacts")]
    Artifacts { topic_id: String },
    #[route("/topics/:topic_id/handoff")]
    Handoff { topic_id: String },
    #[route("/topics/:topic_id/concepts")]
    Concepts { topic_id: String },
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

pub(crate) fn private_question_input_disabled(
    current: Option<&AiSessionWire>,
    pending: bool,
) -> bool {
    pending
        || current.is_some_and(|current| {
            current.remaining == 0 || (current.exhausted && !current.resumed)
        })
}

/// The layout of the topic's four screens (overview, evidence and claims,
/// understanding and stance, decision). It keeps one frame per topic id, so the
/// reads, the private AI conversation, the sharing selection and every draft
/// outlive a move between those screens.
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
        _ => Route::Topic { id: topic_id },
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
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum_cursor = crate::live_updates::use_minimum(
        Some(id.clone()),
        &[
            ideapot_wire::ChangeKind::Topic,
            ideapot_wire::ChangeKind::AiSession,
            ideapot_wire::ChangeKind::Share,
        ],
    );
    let mut latch = use_signal(crate::topic_frame::FrameLatch::default);
    let mut resource = use_resource(use_reactive!(|id| {
        let _ = (context.read_again)();
        let minimum = minimum_cursor();
        let run = latch.write().start_topic();
        async move {
            let result = crate::live_updates::read_reflected(|| {
                load_topic_ai_reflected(id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            latch.write().topic_done(run, result.is_ok());
            result
        }
    }));
    let mut loaded_cursor = use_signal(|| None::<String>);
    let mut session = use_signal(|| None::<AiSessionWire>);
    let mut loaded_topic_id = use_signal(|| None::<String>);
    let mut question = use_signal(String::new);
    let mut facilitation_mode = use_signal(String::new);
    let mut pending = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut ask_retry = use_signal(|| None::<(String, Option<Uuid>, Option<String>, String)>);
    let mut selected_objection = use_signal(|| None::<Uuid>);
    let mut resume_retry = use_signal(|| None::<String>);
    let mut perspective_target = use_signal(|| None::<crate::topic_frame::DetailRequest>);
    let mut sharing_selection = use_signal(Vec::<ideapot_wire::ShareSelectionWire>::new);
    let mut sharing_open = use_signal(|| false);
    let mut sharing_focus_return = use_signal(|| "review-sharing".to_owned());
    let workbench_revision = use_signal(|| 0_u64);
    let claim_form = crate::claim_form::use_claim_form_state(workbench_revision);
    let workbench_forms = crate::topic_frame::use_workbench_forms(workbench_revision);
    let material_forms = crate::material_forms::use_material_forms(workbench_revision);
    let mut expert_draft = use_signal(|| None::<crate::expert_request::ExpertDraft>);
    let mut expert_notice = use_signal(|| None::<String>);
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
    let understanding_forms =
        crate::understanding_forms::use_understanding_forms(understanding_revision);
    let agreement_forms = crate::agreement_forms::use_agreement_forms(agreement_revision);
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
    // The import-again state is offered to the records through the context.
    crate::online_material::use_online_material(
        Uuid::parse_str(&id).unwrap_or_default(),
        read_again(),
        workbench_revision,
    );
    let share_material = use_callback(move |material_id: Uuid| {
        sharing_selection.set(vec![ideapot_wire::ShareSelectionWire::Material {
            material_id,
        }]);
        sharing_focus_return.set(format!("share-material-{material_id}"));
        sharing_open.set(true);
    });
    use_context_provider(|| TopicFrameState {
        detail_request: perspective_target,
        workbench_revision,
        claim_form,
        workbench_forms,
        material_forms,
        selected_objection,
        session,
        workbench,
        understanding,
        agreement,
        understanding_forms,
        agreement_forms,
        agreement_revision,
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
                navigator().push(area_route(destination, topic.clone()));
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
    // one refusal, and every read's retained data and the S-07 and S-08 forms
    // go with it (see `use_frame_refusal`).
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
            understanding_forms,
            agreement_forms,
        },
        latch,
        purge_workbench,
    );
    // Tests stand in for the browser's refused read.
    #[cfg(test)]
    let refusal = refusal.or(try_use_context::<SeededRefusal>().map(|seeded| seeded.0));
    let access_denied = refusal.is_some();
    if access_denied {
        if loaded_topic_id().is_some() {
            loaded_topic_id.set(None);
            loaded_cursor.set(None);
            session.set(None);
            question.set(String::new());
            facilitation_mode.set(String::new());
            selected_objection.set(None);
            ask_retry.set(None);
            resume_retry.set(None);
            perspective_target.set(None);
            sharing_selection.set(Vec::new());
            sharing_open.set(false);
            sharing_focus_return.set("review-sharing".into());
            expert_draft.set(None);
            expert_notice.set(None);
            claim_form.reset();
            workbench_forms.reset();
            material_forms.reset();
            message.set(None);
            pending.set(false);
        }
    } else if let Some(Ok(((loaded_id, _title, _purpose, loaded_session), cursor))) =
        &*resource.read_unchecked()
    {
        if loaded_id == &id {
            if loaded_topic_id() != Some(id.clone()) {
                loaded_topic_id.set(Some(id.clone()));
                session.set(loaded_session.clone());
                question.set(String::new());
                facilitation_mode.set(String::new());
                selected_objection.set(None);
                ask_retry.set(None);
                resume_retry.set(None);
                perspective_target.set(None);
                sharing_selection.set(Vec::new());
                sharing_open.set(false);
                sharing_focus_return.set("review-sharing".into());
                expert_draft.set(None);
                expert_notice.set(None);
                message.set(None);
                pending.set(false);
            }
            if loaded_cursor() != Some(cursor.clone()) {
                loaded_cursor.set(Some(cursor.clone()));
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
    // Replacing this keyed scope cancels every outstanding reuse read, including
    // A → B → A edits; a late response can never repopulate a different draft.
    let reuse_key = format!(
        "{:?}",
        (
            &id,
            session
                .read()
                .as_ref()
                .map(|current| current.session_id.as_str()),
            question(),
            facilitation_mode(),
        )
    );
    // How current the screens are, as the header says it in one line.
    let freshness = crate::topic_frame::frame_freshness([
        crate::topic_frame::ReadStatus {
            failed: refresh_failed,
            updating: !resource.finished(),
        },
        workbench.status(),
        understanding.status(),
        agreement.status(),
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
    match cursor {
        Some(cursor) => {
            rsx! {
                main {
                    class: "screen",
                    "aria-label": "{t.get(area().label())}",
                    "data-reflected-cursor": "{cursor}",
                    div { class: "screen-column",
                        Outlet::<Route> {}
                        section {
                            class: "mt-8 rounded border border-rule bg-surface-card p-5",
                            "aria-labelledby": "private-ai-heading",
                            h2 { id: "private-ai-heading", class: "text-doc-h3 text-ink", "Private AI facilitation" }
                            p { class: "mt-2 text-ui text-ink-soft", "This conversation is private to you. AI responses do not represent agreement or shared decisions." }
                            if let Some(problem) = message() {
                                p { role: "alert", class: "mt-3 text-doc-body text-danger", "{problem}" }
                            }
                            if let Some(current) = session() {
                                if current.turns.is_empty() {
                                    p { class: "mt-4 text-ui text-ink-soft", "Ask a question about this topic." }
                                }
                                for (index, turn) in current.turns.iter().enumerate() {
                                    article { key: "{index}", class: "mt-4 rounded border border-rule p-4",
                                        h3 { class: "text-ui-meta font-semibold text-ink-soft", "Your question" }
                                        p { class: "mt-1 whitespace-pre-wrap text-doc-body text-ink", "{turn.question}" }
                                        if let (Ok(session_id), Ok(turn_id)) = (Uuid::parse_str(&current.session_id), Uuid::parse_str(&turn.turn_id)) {
                                            crate::sharing::Selection {
                                                label: format!("Select Q&A {} for sharing", index + 1),
                                                value: ideapot_wire::ShareSelectionWire::Turn { session_id, turn_id },
                                                selection: sharing_selection,
                                                disabled: !turn.answer.stale.is_empty(),
                                            }
                                        }
                                        h3 { class: "mt-3 text-ui-meta font-semibold text-ink-soft", "Private AI response" }
                                        if let Some(label) = turn.facilitation_mode.as_deref().and_then(crate::sharing::facilitation_mode_label) {
                                            p { class: "mt-1 text-ui text-ink-soft", "Facilitation mode: {label}" }
                                        }
                                        crate::sharing::SharingAnswer {
                                            answer: turn.answer.clone(),
                                            onfollow: move |target| perspective_target.set(Some(crate::topic_frame::DetailRequest::new(target))),
                                        }
                                        button {
                                            r#type: "button",
                                            id: "expert-request-opener-{index}",
                                            disabled: pending(),
                                            class: "mt-3 rounded border border-border-default px-4 py-3 text-ink",
                                            onclick: {
                                                let turn_id = turn.turn_id.clone();
                                                let follow_up = turn.answer.follow_up.clone();
                                                move |_| {
                                                    expert_notice.set(None);
                                                    expert_draft.set(Some(crate::expert_request::ExpertDraft {
                                                        index,
                                                        turn_id: turn_id.clone(),
                                                        question: follow_up.as_ref().map(|f| f.question.clone()).unwrap_or_default(),
                                                        reason: follow_up.as_ref().map(|f| f.reason.clone()).unwrap_or_default(),
                                                        prefilled: follow_up.is_some(),
                                                    }));
                                                }
                                            },
                                            "Ask an expert about Q&A {index + 1}"
                                        }
                                    }
                                }
                                if let Some(draft) = expert_draft() {
                                    crate::expert_request::ExpertRequestComposer {
                                        key: "{draft.turn_id}",
                                        session: current.clone(),
                                        topic_title: match &*resource.read_unchecked() {
                                            Some(Ok(((_, title, _, _), _))) => title.clone(),
                                            _ => String::new(),
                                        },
                                        draft: draft.clone(),
                                        onclose: {
                                            let index = draft.index;
                                            move |_| {
                                                expert_draft.set(None);
                                                crate::workbench::restore_focus(&format!("expert-request-opener-{index}"));
                                            }
                                        },
                                        onsent: {
                                            let index = draft.index;
                                            move |sent: ideapot_wire::ExpertRequestWire| {
                                                expert_notice.set(Some(crate::expert_request::send_notice(&sent)));
                                                expert_draft.set(None);
                                                resource.restart();
                                                crate::workbench::restore_focus(&format!("expert-request-opener-{index}"));
                                            }
                                        },
                                    }
                                }
                                crate::expert_request::SentExpertRequests {
                                    session: current.clone(),
                                    refresh: loaded_cursor().unwrap_or_default(),
                                    notice: expert_notice,
                                    onchanged: move |_| resource.restart(),
                                }
                                if current.exhausted && !current.resumed {
                                    p { role: "status", class: "mt-4 text-doc-body text-ink-soft",
                                        if current.remaining == 0 { "Question budget exhausted. Unresolved questions remain." }
                                        else { "The session is paused. Resume to continue asking questions." }
                                    }
                                    if !current.resumed {
                                        button {
                                            r#type: "button",
                                            disabled: pending(),
                                            class: "mt-3 rounded border border-border-default px-4 py-3 text-ink",
                                            onclick: move |_| {
                                                let Some(session_id) = session().map(|current| current.session_id) else { return; };
                                                let topic_id = loaded_topic_id().unwrap_or_default();
                                                let command_id = resume_retry().unwrap_or_else(|| {
                                                    let command_id = Uuid::now_v7().to_string();
                                                    resume_retry.set(Some(command_id.clone()));
                                                    command_id
                                                });
                                                pending.set(true);
                                                message.set(None);
                                                spawn(async move {
                                                    let result = resume_topic_ai_session(session_id, command_id).await;
                                                    if loaded_topic_id() != Some(topic_id) { return; }
                                                    match result {
                                                        Ok(_) => {
                                                            resume_retry.set(None);
                                                            resource.restart();
                                                        }
                                                        Err(_) => message.set(Some("The session could not be resumed.".to_owned())),
                                                    }
                                                    pending.set(false);
                                                });
                                            },
                                            "Resume session"
                                        }
                                    }
                                }
                            } else {
                                p { class: "mt-4 text-ui text-ink-soft", "A private AI session has not been opened for this topic." }
                                button {
                                    r#type: "button",
                                    disabled: pending(),
                                    class: "mt-3 rounded bg-accent-primary px-4 py-3 text-on-accent",
                                    onclick: {
                                        let id = id.clone();
                                        move |_| {
                                        pending.set(true);
                                        message.set(None);
                                        let topic_id = id.clone();
                                        spawn(async move {
                                            let result = open_topic_ai_session(topic_id.clone()).await;
                                            if loaded_topic_id() != Some(topic_id) { return; }
                                            match result {
                                                Ok(_) => resource.restart(),
                                                Err(_) => message.set(Some("A private session is unavailable. Please check the session settings.".to_owned())),
                                            }
                                            pending.set(false);
                                        });
                                        }
                                    },
                                    "Open private session"
                                }
                            }
                                form {
                                    class: "mt-5 flex flex-col gap-3",
                                    onsubmit: move |event| {
                                        event.prevent_default();
                                        let Some(current) = session() else { return; };
                                        if private_question_input_disabled(Some(&current), pending()) { return; }
                                        let session_id = current.session_id;
                                        let topic_id = loaded_topic_id().unwrap_or_default();
                                        let value = question();
                                        let objection_id = selected_objection();
                                        let mode = facilitation_mode();
                                        let mode = (!mode.is_empty()).then_some(mode);
                                        if value.trim().is_empty() || pending() { return; }
                                        let command_id = ask_retry()
                                            .filter(|(previous_question, previous_objection, previous_mode, _)| previous_question == &value && previous_objection == &objection_id && previous_mode == &mode)
                                            .map(|(_, _, _, command_id)| command_id)
                                            .unwrap_or_else(|| {
                                                let command_id = Uuid::now_v7().to_string();
                                                ask_retry.set(Some((value.clone(), objection_id, mode.clone(), command_id.clone())));
                                                command_id
                                            });
                                        pending.set(true);
                                        message.set(None);
                                        spawn(async move {
                                            let result = ask_topic_ai(ideapot_wire::AskTopicAiRequestWire {
                                                session_id, command_id, question: value,
                                                objection_id: objection_id.map(|id| id.to_string()),
                                                facilitation_mode: mode,
                                            }).await;
                                            if loaded_topic_id() != Some(topic_id) { return; }
                                            match result {
                                                Ok(_) => {
                                                    ask_retry.set(None);
                                                    resource.restart();
                                                    question.set(String::new());
                                                    facilitation_mode.set(String::new());
                                                }
                                                Err(_) => message.set(Some("The response could not be generated. Your question is still available to retry.".to_owned())),
                                            }
                                            pending.set(false);
                                        });
                                    },
                                    if let Some(id) = selected_objection() {
                                        p { role: "status", "Selected objection: {id}" }
                                        button {
                                            r#type: "button",
                                            class: "w-fit underline",
                                            onclick: move |_| selected_objection.set(None),
                                            "Clear selected objection"
                                        }
                                    }
                                    label { r#for: "private-ai-mode", class: "text-doc-body text-ink", "Facilitation mode" }
                                    select {
                                        id: "private-ai-mode",
                                        value: "{facilitation_mode}",
                                        disabled: private_question_input_disabled(session.read().as_ref(), pending()),
                                        onchange: move |event| facilitation_mode.set(event.value()),
                                        class: "rounded border border-border-default bg-surface-base p-3 text-ink",
                                        option { value: "", "Choose explicitly" }
                                        option { value: "clarification", "Clarification" }
                                        option { value: "conflict_detection", "Conflict detection" }
                                        option { value: "minority_views", "Minority views" }
                                        option { value: "insight_generation", "Insight generation" }
                                        option { value: "socratic", "Socratic questioning" }
                                    }
                                    label { r#for: "private-ai-question", class: "text-doc-body text-ink", "Question" }
                                    textarea {
                                        id: "private-ai-question",
                                        value: "{question}",
                                        disabled: private_question_input_disabled(session.read().as_ref(), pending()),
                                        oninput: move |event| question.set(event.value()),
                                        class: "min-h-24 rounded border border-border-default bg-surface-base p-3 text-ink",
                                    }
                                    if !question().trim().is_empty() {
                                        crate::sharing::ReuseAnswers {
                                            key: "{reuse_key}",
                                            topic_id: id.clone(),
                                            question: question(),
                                            facilitation_mode: {
                                                let mode = facilitation_mode();
                                                (!mode.is_empty()).then_some(mode)
                                            },
                                            onfollow: move |target| perspective_target.set(Some(crate::topic_frame::DetailRequest::new(target))),
                                        }
                                    }
                                    if !question().trim().is_empty() {
                                        crate::expert_request::ExpertAnswerReuse {
                                            key: "expert-{reuse_key}",
                                            id_prefix: "private",
                                            topic_id: id.clone(),
                                            question: question(),
                                            recipient_id: None,
                                        }
                                    }
                                    button {
                                        r#type: "submit",
                                        disabled: session.read().is_none() || private_question_input_disabled(session.read().as_ref(), pending()),
                                        class: "w-fit rounded bg-accent-primary px-4 py-3 text-on-accent",
                                        if pending() { "Working…" } else { "Ask privately" }
                                    }
                                    if let Some(current) = session() {
                                        p { class: "text-ui-meta text-ink-faint", "Remaining questions: {current.remaining}" }
                                    }
                                }
                                crate::breadth_depth::BreadthDepthChecks {
                                    key: "breadth-depth-{id}",
                                    session,
                                    pending,
                                    onchanged: move |_| resource.restart(),
                                    onfollow: move |target| perspective_target.set(Some(crate::topic_frame::DetailRequest::new(target))),
                                }
                        }
                        crate::sharing::SharingWorkspace {
                            key: "sharing-{id}", topic_id: id.clone(), session,
                            workbench_revision,
                            on_session_changed: move |_| resource.restart(),
                            selection: sharing_selection, preview_open: sharing_open,
                            focus_return: sharing_focus_return,
                            onfollow: move |target| perspective_target.set(Some(crate::topic_frame::DetailRequest::new(target))),
                        }
                    }
                }
            }
        }
        None if refresh_failed || refusal.is_some() => rsx! {
            TopicReadProblem {
                refusal,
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

#[cfg(test)]
mod partial_perspective_tests {
    use dioxus::prelude::*;
    use ideapot_wire::{
        MissingPerspectiveWire, PartialPerspectiveWire, PerspectiveKindWire, PerspectiveTargetWire,
    };
    use uuid::Uuid;

    use super::PartialPerspectiveNotice;

    fn render_notice(missing: Vec<MissingPerspectiveWire>) -> String {
        fn notice(missing: Vec<MissingPerspectiveWire>) -> Element {
            rsx! {
                PartialPerspectiveNotice {
                    perspective: PartialPerspectiveWire {
                        input_budget: Some(1_000),
                        missing,
                    },
                    onfollow: |_| {},
                }
            }
        }
        let mut vdom = VirtualDom::new_with_props(notice, missing);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn omitted_objection_links_to_record_without_calling_it_unresolved() {
        let id = Uuid::from_u128(12);
        let html = render_notice(vec![MissingPerspectiveWire {
            kind: PerspectiveKindWire::Objection,
            target: PerspectiveTargetWire::Objection { id: id.to_string() },
        }]);
        assert!(html.contains("Records not reflected in this answer: 1 objection."));
        assert!(html.contains(&format!("href=\"#objection-{id}\">View objection 1</a>")));
        assert!(!html.contains("unresolved"));
    }

    #[test]
    fn partial_perspective_notice_pluralizes_omits_zero_kinds_and_numbers_links_per_kind() {
        let c1 = Uuid::from_u128(1);
        let u1 = Uuid::from_u128(2);
        let i1 = Uuid::from_u128(3);
        let html = render_notice(vec![
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::Condition,
                target: PerspectiveTargetWire::Claim { id: c1.to_string() },
            },
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::Uncertainty,
                target: PerspectiveTargetWire::Claim { id: u1.to_string() },
            },
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::Condition,
                target: PerspectiveTargetWire::Invariant { id: i1.to_string() },
            },
        ]);

        assert!(html.contains("Some perspectives are missing."));
        assert!(html.contains("<span aria-hidden=\"true\">◐</span>"));
        assert!(html.contains("Records not reflected in this answer: 2 conditions, 1 uncertainty."));
        assert!(!html.contains("dissent"));

        let condition_1 = html
            .find(&format!("href=\"#claim-{c1}\">View condition 1</a>"))
            .expect("first condition must link to its claim");
        let uncertainty_1 = html
            .find(&format!("href=\"#claim-{u1}\">View uncertainty 1</a>"))
            .expect("uncertainty numbering must start at one");
        let condition_2 = html
            .find(&format!("href=\"#invariant-{i1}\">View condition 2</a>"))
            .expect("second condition must link to its invariant");
        assert!(condition_1 < uncertainty_1 && uncertainty_1 < condition_2);
    }

    #[test]
    fn partial_perspective_notice_omits_empty_ledger() {
        let html = render_notice(Vec::new());

        assert!(!html.contains("partial-perspective"));
        assert!(!html.contains("Some perspectives are missing."));
    }

    #[test]
    fn partial_perspective_notice_pluralizes_dissents_and_links_disputes() {
        let from = Uuid::from_u128(4);
        let to = Uuid::from_u128(5);
        let html = render_notice(vec![
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::UnresolvedDissent,
                target: PerspectiveTargetWire::Disputes {
                    from: from.to_string(),
                    to: to.to_string(),
                },
            },
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::UnresolvedDissent,
                target: PerspectiveTargetWire::Disputes {
                    from: to.to_string(),
                    to: from.to_string(),
                },
            },
        ]);

        assert!(html.contains("Records not reflected in this answer: 2 unresolved dissents."));
        let dissent_1 = html
            .find(&format!(
                "href=\"#relation-disputes-{from}-{to}\">View unresolved dissent 1</a>"
            ))
            .expect("first dissent must link to its dispute relation");
        let dissent_2 = html
            .find(&format!(
                "href=\"#relation-disputes-{to}-{from}\">View unresolved dissent 2</a>"
            ))
            .expect("second dissent must retain same-kind numbering");
        assert!(dissent_1 < dissent_2);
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

#[cfg(test)]
mod private_question_state_tests {
    use super::{private_question_input_disabled, AiSessionWire};

    #[test]
    fn drafts_allow_pre_session_selection_but_lock_on_exhaustion_and_pause_until_eligible() {
        assert!(!private_question_input_disabled(None, false));
        assert!(private_question_input_disabled(None, true));
        let mut session = AiSessionWire {
            session_id: "session".into(),
            topic_id: "topic".into(),
            question_limit: 10,
            questions_used: 9,
            remaining: 1,
            exhausted: false,
            resumed: false,
            turns: vec![],
            insights: vec![],
            summaries: vec![],
            breadth_depth_checks: vec![],
            wording_clarifications: vec![],
        };
        assert!(!private_question_input_disabled(Some(&session), false));
        assert!(private_question_input_disabled(Some(&session), true));
        session.questions_used = 10;
        session.remaining = 0;
        session.exhausted = true;
        assert!(private_question_input_disabled(Some(&session), false));
        session.resumed = true;
        assert!(private_question_input_disabled(Some(&session), false));
        session.question_limit = 11;
        session.remaining = 1;
        session.resumed = false;
        assert!(private_question_input_disabled(Some(&session), false));
        session.resumed = true;
        assert!(!private_question_input_disabled(Some(&session), false));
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
        let mine = id.clone();
        use_effect(move || {
            if shown.typed_on.read().as_deref() == Some(mine.as_str()) {
                let mut key_question = understanding_forms.key_question.slot(Uuid::nil()).on_demand;
                key_question.write().open = true;
                let mut statement = agreement_forms.statement.slot(Uuid::nil()).on_demand;
                statement.write().open = true;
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
        rsx! {
            p { "topic={id} key_question_open={key_question_open} statement_open={statement_open}" }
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
        assert!(render(&mut dom).contains("topic=a key_question_open=false statement_open=false"));
        // A draft is typed on A (and kept through other screens of A).
        dom.in_runtime(|| {
            let mut typed_on = shown.typed_on;
            typed_on.set(Some("a".into()));
        });
        assert!(
            render(&mut dom).contains("topic=a key_question_open=true statement_open=true"),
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
            html.contains("topic=b key_question_open=false statement_open=false"),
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
            html.contains("topic=a key_question_open=false statement_open=false"),
            "{html}"
        );
    }
}
