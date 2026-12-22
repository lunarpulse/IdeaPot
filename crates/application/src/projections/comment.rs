// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! `ArtifactComments` projection — disposable read model for the Convergence
//! Panel (Story 1.9, AC3).
//!
//! Folded from `CommentAnchored` events on a comment stream. The fold renders
//! each comment body to sanitized HTML at fold time via `ContentRenderPort`
//! with `ContentProvenance::Human` (all comments in 1.9 are human-authored).
//! The rendered HTML is cached on the projection; the markdown source remains
//! the source of truth in the ledger.

use ideapot_domain::value::Span;

use crate::{
    ports::render::{ContentProvenance, ContentRenderPort, RenderError, RenderInput},
    DomainEvent, RecordedDomainEvent,
};

use super::{ProjectionFold, REDUCER_VERSION};

/// One comment, summarized for display in the Convergence Panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentSummary {
    pub comment_id: ideapot_kernel::Uuid,
    pub author_id: String,
    /// Sanitized HTML rendered via `ContentRenderPort` at fold time.
    pub body_html: String,
    pub anchor: Span,
    pub parent_id: Option<ideapot_kernel::Uuid>,
    pub recorded_at: i64,
}

/// Per-artifact projection: all comments for one artifact, folded from its
/// comment stream. The `artifact_id` is taken from the first `CommentAnchored`
/// event (cross-aggregate reference carried on each event).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactComments {
    pub artifact_id: ideapot_kernel::Uuid,
    pub comments: Vec<CommentSummary>,
    pub reducer_version: u32,
}

/// Marker type carrying the `ProjectionFold` impl.
///
/// `fold_with_renderer` is the real entry point — the projection needs a
/// `ContentRenderPort` to render bodies. The bare `ProjectionFold::fold`
/// impl renders with an empty body (degraded) so the trait is satisfiable
/// without a renderer; production callers use `fold_with_renderer`.
pub struct CommentProjection;

impl ProjectionFold for CommentProjection {
    type View = ArtifactComments;

    fn fold(stream_id: ideapot_kernel::Uuid, events: &[RecordedDomainEvent]) -> Self::View {
        fold_inner(stream_id, events, None)
    }

    fn reducer_version() -> u32 {
        REDUCER_VERSION
    }
}

impl CommentProjection {
    /// Fold the comment stream, rendering each body to sanitized HTML via the
    /// supplied `ContentRenderPort` (Pattern: functional core renders via a
    /// driven port — D35). All comment bodies use `ContentProvenance::Human`
    /// in Story 1.9; the machine-asserted badge is deferred to Epic 5.
    pub fn fold_with_renderer(
        stream_id: ideapot_kernel::Uuid,
        events: &[RecordedDomainEvent],
        renderer: &dyn ContentRenderPort,
    ) -> ArtifactComments {
        fold_inner(stream_id, events, Some(renderer))
    }
}

fn fold_inner(
    stream_id: ideapot_kernel::Uuid,
    events: &[RecordedDomainEvent],
    renderer: Option<&dyn ContentRenderPort>,
) -> ArtifactComments {
    let mut view = ArtifactComments {
        artifact_id: ideapot_kernel::Uuid::nil(),
        comments: Vec::new(),
        reducer_version: REDUCER_VERSION,
    };

    for recorded in events {
        if recorded.header.stream_id != stream_id {
            continue;
        }
        // Partial view: this projection tracks only `CommentAnchored`. Kept EXHAUSTIVE (no
        // `_` wildcard) so a newly added `DomainEvent` variant (e.g. Epic 3 presence/
        // delivery events) is a compile error here, forcing a deliberate track-or-ignore
        // decision rather than being silently swallowed (disaster-prevention flag 13).
        match &recorded.event {
            DomainEvent::CommentAnchored(ca) => {
                view.artifact_id = ca.artifact_id;
                let body_html = render_body(&ca.body, renderer);
                view.comments.push(CommentSummary {
                    comment_id: ca.comment_id,
                    author_id: ca.author_id.clone(),
                    body_html,
                    anchor: ca.anchor.clone(),
                    parent_id: ca.parent_id,
                    recorded_at: recorded.header.recorded_at,
                });
            }
            // Intentionally ignored by this projection.
            DomainEvent::AiSession(_)
            | DomainEvent::ExpertExchange(_)
            | DomainEvent::Notification(_)
            | DomainEvent::Execution(_)
            | DomainEvent::Reconsideration(_)
            | DomainEvent::ScopeObjection(_)
            | DomainEvent::ClientRelay(_)
            | DomainEvent::GeneratedArtifact(_)
            | DomainEvent::Concept(_)
            | DomainEvent::Delivery(_)
            | DomainEvent::ConnectorScope(_)
            | DomainEvent::DataProcessingApproved(_)
            | DomainEvent::DataProcessingApprovalSet(_)
            | DomainEvent::DataProcessingApprovalRevoked(_)
            | DomainEvent::SharingAdminDesignated(_)
            | DomainEvent::SharingAdminRevoked(_)
            | DomainEvent::SharingDefaultSet(_)
            | DomainEvent::AnchorReceiptRecorded(_)
            | DomainEvent::ArtifactImported(_)
            | DomainEvent::ArtifactVersionCreated(_)
            | DomainEvent::ArtifactLinkedToTopic(_)
            | DomainEvent::ArtifactImpactRecorded(_)
            | DomainEvent::CommentAdded(_)
            | DomainEvent::ConstitutionAmended(_)
            | DomainEvent::ConstitutionGenesis(_)
            | DomainEvent::RoundOpened(_)
            | DomainEvent::TopicMemberAdmitted(_)
            | DomainEvent::TopicMemberRemoved(_)
            | DomainEvent::TopicMemberRelated(_)
            | DomainEvent::TopicPurposeRevised(_)
            | DomainEvent::TopicProfileRevised(_)
            | DomainEvent::TopicInvariantProposed(_)
            | DomainEvent::TopicInvariantRevised(_)
            | DomainEvent::MaterialRegistered(_)
            | DomainEvent::MaterialRevised(_)
            | DomainEvent::MaterialWithdrawn(_)
            | DomainEvent::MaterialDeletionRequested(_)
            | DomainEvent::MaterialAccessLost(_)
            | DomainEvent::MaterialUpstreamChanged(_)
            | DomainEvent::MaterialAccessRestored(_)
            | DomainEvent::TopicContextAdvanced(_)
            | DomainEvent::AlignmentInvalidated(_)
            | DomainEvent::ClaimRecorded(_)
            | DomainEvent::ClaimReviewed(_)
            | DomainEvent::ClaimRelated(_)
            | DomainEvent::ObjectionRaised(_)
            | DomainEvent::ObjectionPositionMaintained(_)
            | DomainEvent::ObjectionResolved(_)
            | DomainEvent::TopicKeyQuestionPosed(_)
            | DomainEvent::AlignmentRecorded(_)
            | DomainEvent::StanceRecorded(_)
            | DomainEvent::DecisionProposed(_)
            | DomainEvent::DecisionRevised(_)
            | DomainEvent::DecisionStatementRecorded(_)
            | DomainEvent::DecisionOfficialized(_)
            | DomainEvent::ItemShared(_)
            | DomainEvent::ShareStopped(_)
            | DomainEvent::TopicOpened(_) => {}
        }
    }

    view
}

fn render_body(body: &str, renderer: Option<&dyn ContentRenderPort>) -> String {
    match renderer {
        Some(r) => match r.render(RenderInput {
            markdown: body.to_owned(),
            provenance: ContentProvenance::Human,
        }) {
            Ok(out) => out.html,
            Err(RenderError::MissingEpistemicTier) => String::new(),
            Err(RenderError::InternalError(_)) => String::new(),
        },
        None => {
            // Degraded fold (no renderer): emit the raw markdown. Production
            // callers always pass a renderer via `fold_with_renderer`.
            body.to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::render_stub::StubContentRenderPort;
    use ideapot_domain::comment::CommentAnchored;
    use ideapot_domain::value::{TextPositionSelector, TextQuoteSelector};
    use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader, EventId};
    use ideapot_kernel::Uuid;

    fn recorded_comment(
        stream_id: Uuid,
        event_id: EventId,
        recorded_at: i64,
        comment_id: Uuid,
        artifact_id: Uuid,
        parent_id: Option<Uuid>,
    ) -> RecordedDomainEvent {
        let event = DomainEvent::CommentAnchored(CommentAnchored {
            comment_id,
            artifact_id,
            author_id: "dev-stub-user".to_owned(),
            body: "**bold** comment".to_owned(),
            anchor: Span {
                anchor_id: "a1b2c3d4e5f6".to_owned(),
                text_quote: TextQuoteSelector {
                    exact: "selected".to_owned(),
                    prefix: "pre ".to_owned(),
                    suffix: " post".to_owned(),
                },
                text_position: TextPositionSelector { start: 0, end: 8 },
            },
            parent_id,
        });
        let payload = crate::canonicalize(&event);
        RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id,
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "dev-stub-user".to_owned(),
                },
                recorded_at,
                stream_id,
                payload,
            },
            event,
        }
    }

    #[test]
    fn fold_determinism_with_renderer_is_stable() {
        let stream_id = Uuid::from_u128(0xCCCC_0001);
        let artifact_id = Uuid::from_u128(0xAAAA_0001);
        let events = vec![
            recorded_comment(
                stream_id,
                Uuid::from_u128(1),
                1_000,
                Uuid::from_u128(0x2222_0001),
                artifact_id,
                None,
            ),
            recorded_comment(
                stream_id,
                Uuid::from_u128(2),
                2_000,
                Uuid::from_u128(0x2222_0002),
                artifact_id,
                Some(Uuid::from_u128(0x2222_0001)),
            ),
        ];

        let renderer = StubContentRenderPort::new();
        let view1 = CommentProjection::fold_with_renderer(stream_id, &events, &renderer);
        let view2 = CommentProjection::fold_with_renderer(stream_id, &events, &renderer);

        assert_eq!(
            view1, view2,
            "identical inputs must produce identical views"
        );
        assert_eq!(view1.artifact_id, artifact_id);
        assert_eq!(view1.comments.len(), 2);
        assert_eq!(view1.comments[0].comment_id, Uuid::from_u128(0x2222_0001));
        assert_eq!(view1.comments[0].parent_id, None);
        assert_eq!(
            view1.comments[1].parent_id,
            Some(Uuid::from_u128(0x2222_0001))
        );
        assert_eq!(view1.comments[0].anchor.anchor_id, "a1b2c3d4e5f6");
    }

    #[test]
    fn fold_ignores_cross_aggregate_events() {
        let stream_id = Uuid::from_u128(0xCCCC_0002);
        let artifact_id = Uuid::from_u128(0xAAAA_0002);
        // An ArtifactImported event on the same stream-id is cross-aggregate
        // noise; the comment projection must skip it without panicking.
        let artifact_event_payload = crate::canonicalize(&DomainEvent::ArtifactImported(
            ideapot_domain::ArtifactImported {
                artifact_id,
                content_hash: ideapot_kernel::canonical::Hash::from_bytes([0u8; 32]),
                markdown_body: "# x".to_owned(),
                metadata: Default::default(),
                source_ref: ideapot_domain::SourceRef {
                    kind: ideapot_domain::SourceKind::LocalFile,
                    uri: "file:///x.md".to_owned(),
                    content_hash: ideapot_kernel::canonical::Hash::from_bytes([0u8; 32]),
                },
                span_anchors: Vec::new(),
                title: None,
                version_number: 1,
            },
        ));
        let artifact_event = RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(1),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: "u".to_owned(),
                },
                recorded_at: 0,
                stream_id,
                payload: artifact_event_payload,
            },
            event: DomainEvent::ArtifactImported(ideapot_domain::ArtifactImported {
                artifact_id,
                content_hash: ideapot_kernel::canonical::Hash::from_bytes([0u8; 32]),
                markdown_body: "# x".to_owned(),
                metadata: Default::default(),
                source_ref: ideapot_domain::SourceRef {
                    kind: ideapot_domain::SourceKind::LocalFile,
                    uri: "file:///x.md".to_owned(),
                    content_hash: ideapot_kernel::canonical::Hash::from_bytes([0u8; 32]),
                },
                span_anchors: Vec::new(),
                title: None,
                version_number: 1,
            }),
        };

        let view = CommentProjection::fold(stream_id, &[artifact_event]);
        assert_eq!(view.artifact_id, Uuid::nil());
        assert!(view.comments.is_empty());
    }
}
