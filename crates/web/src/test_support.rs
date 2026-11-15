// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Helpers the unit tests of this crate share.

use std::rc::Rc;

use dioxus::history::{provide_history_context, MemoryHistory};
use dioxus::prelude::*;

/// Whether `text` holds anything shaped like a UUID: 36 bytes of hex digits
/// and hyphens at the 8-4-4-4-12 positions, whatever precedes or follows.
pub(crate) fn has_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

/// The whole router at `path`, as the server renders a request: the locale and
/// the signed-in identity are the contexts `App` provides. `topics` is the
/// signed-in person's topic list as the browser's read would have produced it
/// (the server never reads it); `None` leaves the shell without topic information.
#[component]
pub(crate) fn RoutedApp(
    path: String,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
    #[props(default)] topics: Option<Vec<ideapot_wire::TopicListItemWire>>,
    #[props(default)] refusal: Option<crate::refusal::Refusal>,
) -> Element {
    use_hook(|| provide_history_context(Rc::new(MemoryHistory::with_initial_path(&path))));
    use_context_provider(|| locale);
    use_context_provider(|| identity);
    if let Some(topics) = topics {
        use_context_provider(|| crate::workspace_nav::SeededTopicList(topics));
    }
    if let Some(refusal) = refusal {
        use_context_provider(|| crate::routes::SeededRefusal(refusal));
    }
    rsx! { Router::<crate::routes::Route> {} }
}

/// The same, with the topic read refused by code.
pub(crate) fn render_refused(
    path: &str,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
    topics: Option<Vec<ideapot_wire::TopicListItemWire>>,
) -> String {
    let mut vdom = VirtualDom::new_with_props(
        RoutedApp,
        RoutedAppProps {
            path: path.to_owned(),
            locale,
            identity,
            topics,
            refusal: Some(crate::refusal::Refusal::TopicUnavailable),
        },
    );
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

pub(crate) fn render_routed(
    path: &str,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
) -> String {
    render_routed_with_topics(path, locale, identity, None)
}

pub(crate) fn render_routed_with_topics(
    path: &str,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
    topics: Option<Vec<ideapot_wire::TopicListItemWire>>,
) -> String {
    let mut vdom = VirtualDom::new_with_props(
        RoutedApp,
        RoutedAppProps {
            path: path.to_owned(),
            locale,
            identity,
            topics,
            refusal: None,
        },
    );
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

/// The contexts a topic frame's components are drawn in, provided at the root
/// of a virtual DOM: the live updates and the header's state (the panel open).
#[cfg(feature = "server")]
pub(crate) fn provide_frame_roots(vdom: &mut VirtualDom) {
    let live = vdom.in_scope(ScopeId::ROOT, || crate::live_updates::LiveState {
        notification: Signal::new(None),
        #[cfg(feature = "web")]
        epoch: Signal::new(0),
        applied: Signal::new(None),
    });
    vdom.provide_root_context(live);
    let context = vdom.in_scope(ScopeId::ROOT, || crate::context_header::TopicContext {
        facts: Signal::new(None),
        view: Signal::new(crate::context_header::ContentView::Exploration),
        read_again: Signal::new(0),
        assistant: Signal::new(true),
    });
    vdom.provide_root_context(context);
}

/// The state the topic frame provides to what it mounts (the authoring forms
/// keep their drafts there); the workbench read is already applied (the server
/// never applies one). The understanding and agreement reads are not, and the
/// concepts read has not started (its screen never opened).
#[cfg(feature = "server")]
pub(crate) fn provide_frame(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
) -> crate::topic_frame::TopicFrameState {
    provide_frame_reads(data, None, None)
}

/// [`provide_frame`] with the understanding and the agreement read already
/// applied, as the browser's frame has them once its reads answered.
#[cfg(feature = "server")]
pub(crate) fn provide_frame_reads(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
    understanding: Option<ideapot_wire::understanding::TopicUnderstandingWire>,
    agreement: Option<ideapot_wire::agreement::TopicAgreementWire>,
) -> crate::topic_frame::TopicFrameState {
    provide_frame_with(data, understanding, agreement, None)
}

/// [`provide_frame_reads`] with the concepts read already applied too (its
/// screen has opened and the read answered).
#[cfg(feature = "server")]
pub(crate) fn provide_frame_with(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
    understanding: Option<ideapot_wire::understanding::TopicUnderstandingWire>,
    agreement: Option<ideapot_wire::agreement::TopicAgreementWire>,
    concepts: Option<ideapot_wire::concept::ConceptsWire>,
) -> crate::topic_frame::TopicFrameState {
    provide_frame_applied(data, understanding, agreement, concepts, None, None)
}

/// [`provide_frame_with`] with the impact and executions reads already
/// applied too (the impact screen has opened and both reads answered); with
/// neither, those reads have not started.
#[cfg(feature = "server")]
pub(crate) fn provide_frame_applied(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
    understanding: Option<ideapot_wire::understanding::TopicUnderstandingWire>,
    agreement: Option<ideapot_wire::agreement::TopicAgreementWire>,
    concepts: Option<ideapot_wire::concept::ConceptsWire>,
    impact: Option<ideapot_wire::impact::ImpactReviewWire>,
    executions: Option<ideapot_wire::execution::ExecutionsWire>,
) -> crate::topic_frame::TopicFrameState {
    provide_frame_attention(
        data,
        understanding,
        agreement,
        concepts,
        impact,
        executions,
        None,
    )
}

/// [`provide_frame_applied`] with the attention list's read already applied
/// too (the overview or the impact area has opened and the read answered);
/// without, that read has not started.
#[cfg(feature = "server")]
pub(crate) fn provide_frame_attention(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
    understanding: Option<ideapot_wire::understanding::TopicUnderstandingWire>,
    agreement: Option<ideapot_wire::agreement::TopicAgreementWire>,
    concepts: Option<ideapot_wire::concept::ConceptsWire>,
    impact: Option<ideapot_wire::impact::ImpactReviewWire>,
    executions: Option<ideapot_wire::execution::ExecutionsWire>,
    attention: Option<ideapot_wire::AttentionListWire>,
) -> crate::topic_frame::TopicFrameState {
    provide_frame_artifacts(
        data,
        FrameReads {
            understanding,
            agreement,
            concepts,
            impact,
            executions,
            attention,
            artifacts: None,
            handoff: None,
            handoff_failed: false,
        },
    )
}

/// What a test frame holds as applied reads; a read given none has not
/// started (the concepts, impact, attention and artifacts reads wait for
/// their screens) or has not answered.
#[cfg(feature = "server")]
#[derive(Default)]
pub(crate) struct FrameReads {
    pub(crate) understanding: Option<ideapot_wire::understanding::TopicUnderstandingWire>,
    pub(crate) agreement: Option<ideapot_wire::agreement::TopicAgreementWire>,
    pub(crate) concepts: Option<ideapot_wire::concept::ConceptsWire>,
    pub(crate) impact: Option<ideapot_wire::impact::ImpactReviewWire>,
    pub(crate) executions: Option<ideapot_wire::execution::ExecutionsWire>,
    pub(crate) attention: Option<ideapot_wire::AttentionListWire>,
    /// The artifacts and handoff reads: given either, a screen of the
    /// artifacts area has opened (both reads started).
    pub(crate) artifacts: Option<ideapot_wire::artifact::ArtifactsWire>,
    pub(crate) handoff: Option<ideapot_wire::delivery::HandoffCandidatesWire>,
    /// The handoff read's latest result is a transient failure (over the
    /// applied `handoff`, if one is given); it fails once the frame runs.
    pub(crate) handoff_failed: bool,
}

/// [`provide_frame_attention`] with every read the frame makes given (see
/// [`FrameReads`]).
#[cfg(feature = "server")]
pub(crate) fn provide_frame_artifacts(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
    reads: FrameReads,
) -> crate::topic_frame::TopicFrameState {
    use crate::topic_frame::{
        panel_read_refused, use_workbench_forms, AgreementSnapshot, ArtifactsSnapshot,
        ConceptsSnapshot, DetailRequest, ExecutionsSnapshot, FrameLatch, HandoffSnapshot,
        ImpactSnapshot, PanelRead, PanelSnapshot, ReadResult, ReadState, TopicFrameState,
        UnderstandingSnapshot, WorkbenchRead, WorkbenchResult, WorkbenchSnapshot,
    };
    let FrameReads {
        understanding,
        agreement,
        concepts,
        impact,
        executions,
        attention,
        artifacts,
        handoff,
        handoff_failed,
    } = reads;
    let detail_request = use_signal(|| None::<DetailRequest>);
    let latch = use_signal(FrameLatch::default);
    let workbench_revision = use_signal(|| 0_u64);
    let understanding_revision = use_signal(|| 0_u64);
    let agreement_revision = use_signal(|| 0_u64);
    let selected_objection = use_signal(|| None::<ideapot_kernel::Uuid>);
    let assistant = crate::private_facilitator::use_assistant_state();
    let sharing = crate::sharing_preview::use_sharing_state(assistant.session, workbench_revision);
    let expert = crate::expert_records::use_expert_state(assistant.session_revision);
    let suggestions = crate::wording_suggestions::use_suggestion_state(assistant.session);
    let resource: Resource<WorkbenchResult> =
        use_resource(|| async { Err(ServerFnError::new("pending")) });
    let snapshot = Rc::new(WorkbenchSnapshot {
        requested: None,
        data: Rc::new(data.clone()),
        cursor: "c1".into(),
        reload: 0,
    });
    let state = use_signal(move || ReadState {
        last: Some(snapshot),
        refusal: None,
    });
    let understanding_resource: Resource<ReadResult<UnderstandingSnapshot>> =
        use_resource(|| async { Err(ServerFnError::new("pending")) });
    let understanding_state = use_signal(move || ReadState {
        last: understanding.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c1".into(),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let agreement_resource: Resource<ReadResult<AgreementSnapshot>> =
        use_resource(|| async { Err(ServerFnError::new("pending")) });
    let agreement_state = use_signal(move || ReadState {
        last: agreement.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c1".into(),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let concepts_resource: Resource<ReadResult<ConceptsSnapshot>> =
        use_resource(std::future::pending);
    let concepts_active = use_signal(|| concepts.is_some());
    let concepts_state = use_signal(move || ReadState {
        last: concepts.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c1".into(),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let concepts_revision = use_signal(|| 0_u64);
    // Unless the impact screen has opened, its two reads have not started.
    let impact_resource: Resource<ReadResult<ImpactSnapshot>> = use_resource(std::future::pending);
    let executions_resource: Resource<ReadResult<ExecutionsSnapshot>> =
        use_resource(std::future::pending);
    let impact_active = use_signal(|| impact.is_some() || executions.is_some());
    let impact_state = use_signal(move || ReadState {
        last: impact.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c1".into(),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let executions_state = use_signal(move || ReadState {
        last: executions.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c2".into(),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let impact_revision = use_signal(|| 0_u64);
    crate::online_material::use_online_material(data.topic_id, 0, workbench_revision);
    // The attention list's read: not started (neither area has opened) unless
    // a list is given, which it holds as an applied read.
    let attention_resource: Resource<ReadResult<crate::attention::AttentionSnapshot>> =
        use_resource(std::future::pending);
    let attention_active = use_signal(|| attention.is_some());
    let attention_state = use_signal(move || ReadState {
        last: attention.map(|list| {
            Rc::new(PanelSnapshot {
                data: Rc::new(list),
                cursor: "c3".into(),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let attention_revision = use_signal(|| 0_u64);
    let attention = crate::attention::TopicAttention {
        read: PanelRead {
            resource: attention_resource,
            state: attention_state,
            latch,
            refused: panel_read_refused,
            active: Some(attention_active),
        },
        active: attention_active,
        marks: crate::attention::use_attention_marks(attention_revision),
        seen: use_signal(|| None),
        announcement: use_signal(String::new),
    };
    // Unless a screen of the artifacts area has opened, its two reads have
    // not started.
    let artifacts_resource: Resource<ReadResult<ArtifactsSnapshot>> =
        use_resource(std::future::pending);
    let handoff_resource: Resource<ReadResult<HandoffSnapshot>> =
        use_resource(move || async move {
            if handoff_failed {
                Err(ServerFnError::new("offline"))
            } else {
                std::future::pending().await
            }
        });
    let artifacts_active = use_signal(|| artifacts.is_some() || handoff.is_some());
    let artifacts_state = use_signal(move || ReadState {
        last: artifacts.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c4".into(),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let handoff_state = use_signal(move || ReadState {
        last: handoff.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c5".into(),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let artifacts_revision = use_signal(|| 0_u64);
    let share_material = use_callback(|_: ideapot_kernel::Uuid| {});
    let claim_form = crate::claim_form::use_claim_form_state(workbench_revision);
    let workbench_forms = use_workbench_forms(workbench_revision);
    let material_forms = crate::material_forms::use_material_forms(workbench_revision);
    let understanding_forms =
        crate::understanding_forms::use_understanding_forms(understanding_revision);
    let agreement_forms = crate::agreement_forms::use_agreement_forms(agreement_revision);
    let concept_forms = crate::concept_forms::use_concept_forms(concepts_revision);
    let impact_forms = crate::impact_forms::use_impact_forms(impact_revision, agreement_revision);
    let artifact_forms = crate::artifact_forms::use_artifact_forms(artifacts_revision);
    // The external handoff's state, with the app layout's store of kept
    // requests and requests that never answer.
    let handoff = crate::handoff_forms::use_idle_handoff(data.topic_id.to_string());
    use_context_provider(|| TopicFrameState {
        detail_request,
        workbench_revision,
        claim_form,
        workbench_forms,
        material_forms,
        selected_objection,
        assistant,
        sharing,
        expert,
        suggestions,
        workbench: WorkbenchRead {
            resource,
            state,
            latch,
            refused: crate::refusal::topic_read_refusal,
            active: None,
        },
        understanding: PanelRead {
            resource: understanding_resource,
            state: understanding_state,
            latch,
            refused: panel_read_refused,
            active: None,
        },
        agreement: PanelRead {
            resource: agreement_resource,
            state: agreement_state,
            latch,
            refused: panel_read_refused,
            active: None,
        },
        understanding_forms,
        agreement_forms,
        concepts: PanelRead {
            resource: concepts_resource,
            state: concepts_state,
            latch,
            refused: panel_read_refused,
            active: Some(concepts_active),
        },
        concepts_active,
        concept_forms,
        impact: PanelRead {
            resource: impact_resource,
            state: impact_state,
            latch,
            refused: panel_read_refused,
            active: Some(impact_active),
        },
        executions: PanelRead {
            resource: executions_resource,
            state: executions_state,
            latch,
            refused: panel_read_refused,
            active: Some(impact_active),
        },
        impact_active,
        impact_forms,
        attention,
        artifacts: PanelRead {
            resource: artifacts_resource,
            state: artifacts_state,
            latch,
            refused: panel_read_refused,
            active: Some(artifacts_active),
        },
        handoff_read: PanelRead {
            resource: handoff_resource,
            state: handoff_state,
            latch,
            refused: panel_read_refused,
            active: Some(artifacts_active),
        },
        artifacts_active,
        artifact_forms,
        handoff,
        share_material,
    })
}
