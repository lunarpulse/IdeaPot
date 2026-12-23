// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Helpers the unit tests of this crate share.

use std::rc::Rc;

use dioxus::history::{provide_history_context, MemoryHistory};
use dioxus::prelude::*;

/// The error a server function answers a refusal with `code` with.
pub(crate) fn coded(code: ideapot_wire::MessageCodeWire) -> ServerFnError {
    crate::refusal::refused(code)
}

/// The refusal of `code`, as a form holds it.
pub(crate) fn refusal(code: ideapot_wire::MessageCodeWire) -> crate::refusal::Rejection {
    crate::refusal::Rejection::of(code)
}

/// The English sentence the catalog words `code` with.
pub(crate) fn said(code: ideapot_wire::MessageCodeWire) -> String {
    crate::i18n::Text::new(ideapot_wire::UiLocale::En)
        .get(crate::i18n::Msg::Refused(refusal(code)))
        .into_owned()
}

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

/// The element ids `html` names more than once (an id is unique in a
/// document: a label, a description or a locator finds one element), in the
/// order they first repeat.
pub(crate) fn repeated_ids(html: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut repeated = Vec::new();
    for (at, start) in html.match_indices(" id=\"") {
        let rest = &html[at + start.len()..];
        let Some(end) = rest.find('"') else { continue };
        let id = &rest[..end];
        if !seen.insert(id) && !repeated.iter().any(|known: &String| known == id) {
            repeated.push(id.to_owned());
        }
    }
    repeated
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
    #[props(default)] mode: Option<crate::work_mode::WorkMode>,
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
    if let Some(mode) = mode {
        let chosen = use_signal(|| mode);
        use_context_provider(|| crate::work_mode::WorkModeState { chosen });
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
            mode: None,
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
    render_routed_with_mode(path, locale, identity, topics, None)
}

/// The same in a work mode (`None`: no mode provided, which is full work).
pub(crate) fn render_routed_in(
    path: &str,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
    mode: Option<crate::work_mode::WorkMode>,
) -> String {
    render_routed_with_mode(path, locale, identity, None, mode)
}

pub(crate) fn render_routed_with_mode(
    path: &str,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
    topics: Option<Vec<ideapot_wire::TopicListItemWire>>,
    mode: Option<crate::work_mode::WorkMode>,
) -> String {
    let mut vdom = VirtualDom::new_with_props(
        RoutedApp,
        RoutedAppProps {
            path: path.to_owned(),
            locale,
            identity,
            topics,
            refusal: None,
            mode,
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
            ..FrameReads::default()
        },
    )
}

/// What a test frame holds as applied reads; a read given none has not
/// started (the concepts, impact, attention, artifacts, client relay,
/// summary and settings reads wait for their screens) or has not answered.
#[cfg(feature = "server")]
#[derive(Clone, Default, PartialEq)]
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
    /// The client relay read: given it (or a failure), the client relay
    /// screen has opened.
    pub(crate) client_relay: Option<ideapot_wire::client_relay::ClientRelayWire>,
    /// The client relay read's latest result is a transient failure (over
    /// the applied `client_relay`, if one is given).
    pub(crate) client_relay_failed: bool,
    /// The client relay summary read: given it (or a failure), the overview
    /// has opened.
    pub(crate) relay_summary: Option<ideapot_wire::client_relay::ClientRelaySummaryWire>,
    pub(crate) relay_summary_failed: bool,
    /// The sharing policy and the person's notification settings: given
    /// either (or a failure), the settings screen has opened.
    pub(crate) sharing_policy: Option<ideapot_wire::SharingPolicyWire>,
    pub(crate) sharing_policy_failed: bool,
    /// The connector scopes the settings screen shows read only: given
    /// them (or a failure), the read answered (or failed in passing).
    pub(crate) connector_scopes: Option<ideapot_wire::connector::ConnectorScopesWire>,
    pub(crate) connector_scopes_failed: bool,
    pub(crate) notifications: Option<ideapot_wire::NotificationSettingsWire>,
    pub(crate) notifications_failed: bool,
    /// The deployment's automation limit (a failure beside a given policy is
    /// a read again that failed); given either, its screens have opened.
    pub(crate) automation_policy: Option<ideapot_wire::AutomationLimitPolicyWire>,
    pub(crate) automation_policy_failed: bool,
    /// The topic's model data-processing approvals (a failure beside a given
    /// read is a read again that failed); given either, the settings screen
    /// has opened.
    pub(crate) data_processing: Option<ideapot_wire::DataProcessingWire>,
    pub(crate) data_processing_failed: bool,
}

/// [`provide_frame`] with the client relay read (the client relay screen
/// has opened) and the summary read (the overview has opened) given; with
/// neither, those reads have not started.
#[cfg(feature = "server")]
pub(crate) fn provide_frame_client_relay(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
    client_relay: Option<ideapot_wire::client_relay::ClientRelayWire>,
    relay_summary: Option<ideapot_wire::client_relay::ClientRelaySummaryWire>,
) -> crate::topic_frame::TopicFrameState {
    provide_frame_artifacts(
        data,
        FrameReads {
            client_relay,
            relay_summary,
            ..FrameReads::default()
        },
    )
}

/// [`provide_frame`] with the sharing policy read and the person's
/// notification settings read given (the settings screen has opened); a
/// `None` read that `failed` failed in passing.
#[cfg(feature = "server")]
pub(crate) fn provide_frame_settings(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
    sharing_policy: Option<ideapot_wire::SharingPolicyWire>,
    notifications: Option<ideapot_wire::NotificationSettingsWire>,
    failed: bool,
) -> crate::topic_frame::TopicFrameState {
    provide_frame_artifacts(
        data,
        FrameReads {
            sharing_policy_failed: failed,
            notifications_failed: failed && notifications.is_none(),
            sharing_policy,
            notifications,
            ..FrameReads::default()
        },
    )
}

/// A read that never answers, or one that fails in passing.
#[cfg(feature = "server")]
async fn pending_or_offline<T>(failed: bool) -> Result<T, ServerFnError> {
    if failed {
        Err(ServerFnError::Response("offline".into()))
    } else {
        std::future::pending().await
    }
}

/// [`provide_frame_attention`] with every read the frame makes given (see
/// [`FrameReads`]).
#[cfg(feature = "server")]
pub(crate) fn provide_frame_artifacts(
    data: &ideapot_wire::workbench::TopicWorkbenchWire,
    reads: FrameReads,
) -> crate::topic_frame::TopicFrameState {
    use crate::topic_frame::ConnectorScopesSnapshot;
    use crate::topic_frame::{
        panel_read_refused, use_workbench_forms, AgreementSnapshot, ArtifactsSnapshot,
        ClientRelaySnapshot, ConceptsSnapshot, DetailRequest, ExecutionsSnapshot, FrameLatch,
        HandoffSnapshot, ImpactSnapshot, NotificationRead, PanelRead, PanelSnapshot, PlainSnapshot,
        ReadResult, ReadState, RelaySummarySnapshot, SharingPolicySnapshot, TopicFrameState,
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
        client_relay,
        client_relay_failed,
        relay_summary,
        relay_summary_failed,
        sharing_policy,
        sharing_policy_failed,
        connector_scopes,
        connector_scopes_failed,
        notifications,
        notifications_failed,
        automation_policy,
        automation_policy_failed,
        data_processing,
        data_processing_failed,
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
        use_resource(|| async { Err(ServerFnError::Response("pending".into())) });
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
        use_resource(|| async { Err(ServerFnError::Response("pending".into())) });
    let understanding_state = use_signal(move || ReadState {
        last: understanding.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c1".into(),
                minimum: None,
                reload: 0,
            })
        }),
        refusal: None,
    });
    let agreement_resource: Resource<ReadResult<AgreementSnapshot>> =
        use_resource(|| async { Err(ServerFnError::Response("pending".into())) });
    let agreement_state = use_signal(move || ReadState {
        last: agreement.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c1".into(),
                minimum: None,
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
                minimum: None,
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
                minimum: None,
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
                minimum: None,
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
                minimum: None,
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
                Err(ServerFnError::Response("offline".into()))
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
                minimum: None,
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
                minimum: None,
                reload: 0,
            })
        }),
        refusal: None,
    });
    let artifacts_revision = use_signal(|| 0_u64);
    // Unless the client relay screen (the overview, the settings screen) has
    // opened, its reads have not started; a failure is transient.
    let client_relay_resource: Resource<ReadResult<ClientRelaySnapshot>> =
        use_resource(move || pending_or_offline(client_relay_failed));
    let client_relay_active = use_signal(|| client_relay.is_some() || client_relay_failed);
    let client_relay_state = use_signal(move || ReadState {
        last: client_relay.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c6".into(),
                minimum: None,
                reload: 0,
            })
        }),
        refusal: None,
    });
    let relay_summary_resource: Resource<ReadResult<RelaySummarySnapshot>> =
        use_resource(move || pending_or_offline(relay_summary_failed));
    let relay_summary_active = use_signal(|| relay_summary.is_some() || relay_summary_failed);
    let relay_summary_state = use_signal(move || ReadState {
        last: relay_summary.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c7".into(),
                minimum: None,
                reload: 0,
            })
        }),
        refusal: None,
    });
    let client_relay_revision = use_signal(|| 0_u64);
    let sharing_policy_resource: Resource<ReadResult<SharingPolicySnapshot>> =
        use_resource(move || pending_or_offline(sharing_policy_failed));
    let settings_active = use_signal(|| {
        sharing_policy.is_some()
            || sharing_policy_failed
            || notifications.is_some()
            || notifications_failed
    });
    let sharing_policy_state = use_signal(move || ReadState {
        last: sharing_policy.map(|data| {
            Rc::new(PlainSnapshot {
                data: Rc::new(data),
                reload: 0,
            })
        }),
        refusal: None,
    });
    let connector_scopes_resource: Resource<ReadResult<ConnectorScopesSnapshot>> =
        use_resource(move || pending_or_offline(connector_scopes_failed));
    let connector_scopes_state = use_signal(move || ReadState {
        last: connector_scopes.map(|data| {
            Rc::new(PanelSnapshot {
                data: Rc::new(data),
                cursor: "c8".into(),
                minimum: None,
                reload: 0,
            })
        }),
        refusal: None,
    });
    // A failure beside given settings is a read again that failed: the
    // last successful read stays (see `NotificationRead`).
    let notifications_resource: Resource<ReadResult<ideapot_wire::NotificationSettingsWire>> =
        use_resource(move || async move {
            match (notifications_failed, notifications) {
                (true, _) => Err(ServerFnError::Response("offline".into())),
                (false, Some(settings)) => Ok(Rc::new(settings)),
                (false, None) => std::future::pending().await,
            }
        });
    let notifications_state = use_signal(move || ReadState {
        last: notifications.map(Rc::new),
        refusal: None,
    });
    let automation_active = use_signal(|| automation_policy.is_some() || automation_policy_failed);
    let automation_resource: Resource<ReadResult<ideapot_wire::AutomationLimitPolicyWire>> =
        use_resource(move || async move {
            match (automation_policy_failed, automation_policy) {
                (true, _) => Err(ServerFnError::Response("offline".into())),
                (false, Some(policy)) => Ok(Rc::new(policy)),
                (false, None) => std::future::pending().await,
            }
        });
    let automation_state = use_signal(move || ReadState {
        last: automation_policy.map(Rc::new),
        refusal: None,
    });
    let data_processing_active = use_signal(|| data_processing.is_some() || data_processing_failed);
    let data_processing_revision = use_signal(|| 0_u64);
    let data_processing_state = use_signal({
        let last = data_processing.clone().map(Rc::new);
        move || ReadState {
            last: last.clone(),
            refusal: None,
        }
    });
    let data_processing_resource: Resource<ReadResult<ideapot_wire::DataProcessingWire>> =
        use_resource(move || {
            let data_processing = data_processing.clone();
            async move {
                match (data_processing_failed, data_processing) {
                    (true, _) => Err(ServerFnError::Response("offline".into())),
                    (false, Some(read)) => Ok(Rc::new(read)),
                    (false, None) => std::future::pending().await,
                }
            }
        });
    let settings_revision = use_signal(|| 0_u64);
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
    let client_relay_forms =
        crate::client_relay_forms::use_client_relay_forms(client_relay_revision);
    let settings_forms = crate::settings_forms::use_settings_forms(settings_revision);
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
        client_relay: PanelRead {
            resource: client_relay_resource,
            state: client_relay_state,
            latch,
            refused: panel_read_refused,
            active: Some(client_relay_active),
        },
        client_relay_active,
        client_relay_forms,
        client_relay_summary: PanelRead {
            resource: relay_summary_resource,
            state: relay_summary_state,
            latch,
            refused: panel_read_refused,
            active: Some(relay_summary_active),
        },
        relay_summary_active,
        sharing_policy: PanelRead {
            resource: sharing_policy_resource,
            state: sharing_policy_state,
            latch,
            refused: panel_read_refused,
            active: Some(settings_active),
        },
        connector_scopes: PanelRead {
            resource: connector_scopes_resource,
            state: connector_scopes_state,
            latch,
            refused: panel_read_refused,
            active: Some(settings_active),
        },
        notifications: NotificationRead {
            resource: notifications_resource,
            state: notifications_state,
            active: settings_active,
        },
        settings_active,
        automation_policy: crate::topic_frame::AutomationPolicyRead {
            resource: automation_resource,
            state: automation_state,
            active: automation_active,
        },
        automation_active,
        data_processing: crate::topic_frame::DataProcessingRead {
            resource: data_processing_resource,
            state: data_processing_state,
            active: data_processing_active,
            revision: data_processing_revision,
        },
        settings_forms,
        share_material,
    })
}

/// Mounts common controls in a signed-in (or signed-out) work-mode scope.
#[component]
pub(crate) fn ModeHarness(
    mode: crate::work_mode::WorkMode,
    #[props(default = true)] applies: bool,
    #[props(default = ideapot_wire::UiLocale::En)] locale: ideapot_wire::UiLocale,
    children: Element,
) -> Element {
    let chosen = use_signal(|| mode);
    let applies = use_signal(|| applies);
    use_context_provider(|| locale);
    use_context_provider(|| crate::work_mode::WorkModeScope { chosen, applies });
    rsx! { {children} }
}

/// A mode provider for existing frame harnesses, without changing their props.
pub(crate) fn provide_mode_root(vdom: &mut VirtualDom, mode: crate::work_mode::WorkMode) {
    let scope = vdom.in_scope(ScopeId::ROOT, || crate::work_mode::WorkModeScope {
        chosen: Signal::new(mode),
        applies: Signal::new(true),
    });
    vdom.provide_root_context(scope);
}

/// Native disclosures have no frame signal; the expanded SSR harness supplies
/// their initial state without rewriting rendered HTML.
#[derive(Clone, Copy)]
pub(crate) struct ExpandedDisclosures(pub(crate) bool);

/// The frame's ten screens; handoff shares the artifacts navigation area.
#[cfg(feature = "server")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopicArea {
    Overview,
    Evidence,
    Understanding,
    Decision,
    Concepts,
    Impact,
    Artifacts,
    Handoff,
    ClientRelay,
    Settings,
}

#[cfg(feature = "server")]
impl TopicArea {
    fn navigation(self) -> crate::workspace_nav::Area {
        use crate::workspace_nav::Area;
        match self {
            Self::Overview => Area::Overview,
            Self::Evidence => Area::Evidence,
            Self::Understanding => Area::Understanding,
            Self::Decision => Area::Decision,
            Self::Concepts => Area::Concepts,
            Self::Impact => Area::Impact,
            Self::Artifacts | Self::Handoff => Area::Artifacts,
            Self::ClientRelay => Area::ClientRelay,
            Self::Settings => Area::SharingSettings,
        }
    }
}

#[cfg(feature = "server")]
#[derive(Clone, Copy, Default)]
pub(crate) struct TopicRender {
    pub(crate) official: bool,
    pub(crate) expanded: bool,
    pub(crate) mode: Option<crate::work_mode::WorkMode>,
}

#[cfg(feature = "server")]
#[component]
fn TopicAreaHarness(
    area: TopicArea,
    data: ideapot_wire::workbench::TopicWorkbenchWire,
    reads: FrameReads,
    locale: ideapot_wire::UiLocale,
    official: bool,
) -> Element {
    use_context_provider(|| locale);
    let state = provide_frame_artifacts(&data, reads);
    if try_use_context::<ExpandedDisclosures>().is_some_and(|expanded| expanded.0) {
        // Open state before rendering children. Polling the VirtualDom's task
        // queue would execute live server reads rather than inspect SSR.
        expand_topic_forms(&state);
    }
    let mut view = use_context::<crate::context_header::TopicContext>().view;
    use_hook(move || {
        view.set(if official {
            crate::context_header::ContentView::Official
        } else {
            crate::context_header::ContentView::Exploration
        });
    });
    let id = data.topic_id.to_string();
    let navigation = area.navigation();
    use_context_provider(|| crate::topic_links::AnchorScope {
        topic_id: id.clone(),
        area: Memo::new(move || navigation),
    });
    let title = crate::i18n::use_text().get(navigation.label()).into_owned();
    let content = match area {
        TopicArea::Overview => rsx! { crate::overview::Overview { id } },
        TopicArea::Evidence => rsx! { crate::workbench::EvidenceArea { topic_id: id } },
        TopicArea::Understanding => rsx! { crate::topic_areas::UnderstandingArea { topic_id: id } },
        TopicArea::Decision => rsx! { crate::topic_areas::DecisionArea { topic_id: id } },
        TopicArea::Concepts => rsx! { crate::relation_list::ConceptsArea { topic_id: id } },
        TopicArea::Impact => rsx! { crate::impact_review::ImpactArea { topic_id: id } },
        TopicArea::Artifacts => rsx! { crate::artifact_panel::ArtifactsArea { topic_id: id } },
        TopicArea::Handoff => rsx! { crate::handoff_area::HandoffArea { topic_id: id } },
        TopicArea::ClientRelay => {
            rsx! { crate::client_relay_area::ClientRelayArea { topic_id: id } }
        }
        TopicArea::Settings => rsx! { crate::settings_area::SettingsArea { topic_id: id } },
    };
    rsx! {
        div { id: "main-content", class: "app-main", tabindex: "-1",
            main { class: "screen",
                h1 { class: "type-title", "{title}" }
                {content}
            }
        }
    }
}

/// Mount actual area components on the same applied frame reads as the browser.
/// Expansion opens mounted frame slots, not a rewritten HTML snapshot.
#[cfg(feature = "server")]
pub(crate) fn render_topic_area(
    area: TopicArea,
    data: ideapot_wire::workbench::TopicWorkbenchWire,
    reads: FrameReads,
    locale: ideapot_wire::UiLocale,
    options: TopicRender,
) -> String {
    let mut dom = VirtualDom::new_with_props(
        TopicAreaHarness,
        TopicAreaHarnessProps {
            area,
            data,
            reads,
            locale,
            official: options.official,
        },
    );
    dom.provide_root_context(ExpandedDisclosures(options.expanded));
    provide_frame_roots(&mut dom);
    if let Some(mode) = options.mode {
        provide_mode_root(&mut dom, mode);
    }
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

#[cfg(feature = "server")]
fn expand_topic_forms(state: &crate::topic_frame::TopicFrameState) {
    let mut claim = state.claim_form.on_demand;
    claim.write().opened();
    let mut choose = state.handoff.choose;
    choose.write().opened();
    if let Some(read) = state.handoff_read.snapshot() {
        for record in &read.data.records {
            if record.delivery.is_none() {
                let mut demand = state.handoff.delivery_slot(record.export).on_demand;
                demand.write().opened();
            }
        }
    }
}
