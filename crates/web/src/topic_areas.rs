//! The understanding and stance screen and the decision screen of a topic.
//! Each puts the context-summary and the evidence the judgment relies on above
//! the existing panel, which is mounted as it is: the panel's own structure,
//! wording and member states are not part of this screen.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{ClaimWire, TopicWorkbenchWire};

use crate::claim_record::ClaimRecord;
use crate::context_header::{ContentView, TopicContext};
use crate::context_summary::ContextSummary;
use crate::controls::{DetailDisclosure, EmptyState};
use crate::i18n::{use_text, Msg};
use crate::topic_frame::{use_hydrated, AreaPending, TopicFrameState};
use crate::workspace_nav::Area;

/// The summary and, closed by default, the claims and objections the judgment
/// relies on, shown in place. The access limit stays in the closed
/// disclosure's summary line, and the summary above it keeps the disagreements,
/// conditions and uncertainty, so closing it hides nothing that must be seen.
/// A link to a claim or an objection (the address fragment, or a request from
/// the private AI) opens the disclosure and scrolls to the record; opening and
/// closing never touch the panel below.
#[component]
pub(crate) fn ReliedEvidence(
    data: Rc<TopicWorkbenchWire>,
    current: Area,
    reload: u64,
    selected_objection: Signal<Option<Uuid>>,
    mut detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
    /// The claims the current decision wording links as premises (the decision
    /// screen only): they come first, the topic's other claims below them.
    #[props(default)]
    premises: Vec<Uuid>,
) -> Element {
    let t = use_text();
    use_effect(crate::section_scroll::reveal_fragment_in_relied_evidence);
    use_effect(move || {
        let Some(request) = detail_request() else {
            return;
        };
        let target = request.target;
        if target.starts_with("claim-") || target.starts_with("objection-") {
            crate::section_scroll::reveal_record_in_relied_evidence(&target);
            detail_request.set(None);
        }
    });
    let note = (data.inaccessible_evidence_count > 0).then(|| {
        t.get(Msg::InaccessibleEvidence(data.inaccessible_evidence_count))
            .into_owned()
    });
    let (relied, others) = if current == Area::Decision {
        relied_split(&data.claims, &premises)
    } else {
        (Vec::new(), data.claims.iter().collect())
    };
    let summary = if !relied.is_empty() {
        Msg::ReliedPremises {
            count: relied.len(),
        }
    } else if current == Area::Decision {
        Msg::EvidenceOnTopic {
            count: data.claims.len(),
        }
    } else {
        Msg::EvidenceReliedOn(data.claims.len())
    };
    let others_summary = t
        .get(Msg::OtherClaims {
            count: others.len(),
        })
        .into_owned();
    rsx! {
        ContextSummary { data: data.clone(), current, related_members: false }
        DetailDisclosure {
            id: "relied-evidence".to_owned(),
            summary: t.get(summary).into_owned(),
            note,
            if data.claims.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            }
            if !relied.is_empty() {
                ul { class: "claim-list item-list",
                    for claim in relied.iter() {
                        ClaimRecord {
                            key: "{claim.claim_id}",
                            data: data.clone(),
                            claim: (*claim).clone(),
                            current,
                            readonly: true,
                            reload,
                            selected_objection,
                        }
                    }
                }
                if !others.is_empty() {
                    DetailDisclosure {
                        id: "other-evidence".to_owned(),
                        summary: others_summary,
                        ul { class: "claim-list item-list",
                            for claim in others.iter() {
                                ClaimRecord {
                                    key: "{claim.claim_id}",
                                    data: data.clone(),
                                    claim: (*claim).clone(),
                                    current,
                                    readonly: true,
                                    reload,
                                    selected_objection,
                                }
                            }
                        }
                    }
                }
            } else if !others.is_empty() {
                ul { class: "claim-list item-list",
                    for claim in others.iter() {
                        ClaimRecord {
                            key: "{claim.claim_id}",
                            data: data.clone(),
                            claim: (*claim).clone(),
                            current,
                            readonly: true,
                            reload,
                            selected_objection,
                        }
                    }
                }
            }
        }
    }
}

/// The topic's claims under the decision screen's relied-on evidence: the
/// ones the decision wording links as premises, in recorded order, and the
/// rest. A decision whose premises are none of the claims read (or has none)
/// relies on nothing here: every claim stays below the one summary.
pub(crate) fn relied_split<'a>(
    claims: &'a [ClaimWire],
    premises: &[Uuid],
) -> (Vec<&'a ClaimWire>, Vec<&'a ClaimWire>) {
    let (relied, others): (Vec<&ClaimWire>, Vec<&ClaimWire>) = claims
        .iter()
        .partition(|claim| premises.contains(&claim.claim_id));
    if relied.is_empty() {
        (Vec::new(), others)
    } else {
        (relied, others)
    }
}

/// `/topics/:topic_id/understanding`.
#[component]
pub(crate) fn UnderstandingArea(topic_id: String) -> Element {
    let state = use_context::<TopicFrameState>();
    let hydrated = use_hydrated();
    // A document load or a router move to an address with a fragment.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let Some(snapshot) = state.workbench.snapshot() else {
        return rsx! { AreaPending {} };
    };
    rsx! {
        section {
            class: "section stack",
            "data-area": "understanding",
            "data-hydrated": "{hydrated}",
            "data-reflected-cursor": "{snapshot.cursor}",
            ReliedEvidence {
                data: snapshot.data.clone(),
                current: Area::Understanding,
                reload: snapshot.reload,
                selected_objection: state.selected_objection,
                detail_request: state.detail_request,
            }
            crate::understanding::TopicUnderstanding { key: "understanding-{topic_id}" }
        }
    }
}

/// `/topics/:topic_id/decision`. The official view shows the official content
/// in place of the relied-on evidence; the decision panel is the same in both.
#[component]
pub(crate) fn DecisionArea(topic_id: String) -> Element {
    let official_text = crate::i18n::use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    // A document load or a router move to an address with a fragment.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let Some(snapshot) = state.workbench.snapshot() else {
        return rsx! { AreaPending {} };
    };
    let official = (context.view)() == ContentView::Official;
    // The claims the current decision wording relies on, from the frame's
    // agreement read; none until it is read.
    let premises: Vec<Uuid> = state
        .agreement
        .snapshot()
        .and_then(|read| {
            read.data.decision.as_ref().map(|decision| {
                decision
                    .premises
                    .iter()
                    .map(|premise| premise.claim_id)
                    .collect()
            })
        })
        .unwrap_or_default();
    rsx! {
        section {
            class: "section stack",
            "data-area": "decision",
            "data-hydrated": "{hydrated}",
            "data-reflected-cursor": "{snapshot.cursor}",
            if official {
                crate::official::OfficialContent {
                    key: "official-{topic_id}",
                    topic_id: topic_id.clone(),
                    points: crate::official::open_points(&snapshot.data, official_text),
                    detail_request: state.detail_request,
                }
            }
            // Exploration content is hidden in the official view, never
            // unmounted: the decision panel's premise links name claims in it.
            div { hidden: official,
                ReliedEvidence {
                    data: snapshot.data.clone(),
                    current: Area::Decision,
                    reload: snapshot.reload,
                    selected_objection: state.selected_objection,
                    detail_request: state.detail_request,
                    premises,
                }
            }
            crate::agreement::TopicAgreement {
                key: "agreement-{topic_id}",
                private_session: state.assistant.session,
            }
        }
    }
}
