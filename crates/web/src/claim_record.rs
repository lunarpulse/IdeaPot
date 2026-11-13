//! The claim records of a topic (S-02): the "Claims" section with its
//! on-demand "Record a claim" form beside the list, and one claim-record that
//! keeps the claim's state, condition, scope, review needs and access limits
//! outside the folded history.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::client_relay::ClientStatementKindWire;
use ideapot_wire::workbench::{ClaimWire, ClientStatementCandidateWire, TopicWorkbenchWire};

use crate::claim_form::{ClaimFormState, RecordClaimForm, FORM_CONTAINER};
use crate::context_header::{ContentView, TopicContext};
use crate::controls::{
    ActionControl, ActionKind, DetailDisclosure, EmptyState, FeedbackMessage, Tone,
};
use crate::i18n::{use_text, Msg, Text};
use crate::topic_links::TopicLink;
use crate::workbench::{utc, Objections, WorkbenchForm, REVIEW_CLAIM};
use crate::workspace_nav::Area;

/// The accessible sentence for an access limit on a claim's citations.
pub(crate) fn inaccessible_line(t: Text, count: u32) -> String {
    t.get(Msg::InaccessibleEvidence(count)).into_owned()
}

/// The title a claim is named by in a link: its body, or the catalog's
/// untitled-claim word when the claim is not in the read.
pub(crate) fn claim_title(t: Text, claims: &[ClaimWire], claim_id: Uuid) -> String {
    claims
        .iter()
        .find(|claim| claim.claim_id == claim_id)
        .map_or_else(
            || t.get(Msg::ClaimUntitled).into_owned(),
            |claim| claim.body.clone(),
        )
}

/// What a client statement is: an answer to a numbered question or an opinion
/// the client gave on their own.
pub(crate) fn statement_kind(
    t: Text,
    kind: ClientStatementKindWire,
    question: Option<u64>,
) -> String {
    match (kind, question) {
        (ClientStatementKindWire::Answer, Some(question)) => {
            t.get(Msg::StatementKindAnswerTo(question)).into_owned()
        }
        (ClientStatementKindWire::Answer, None) => t.get(Msg::StatementKindAnswer).into_owned(),
        (ClientStatementKindWire::Opinion, _) => t.get(Msg::StatementKindOpinion).into_owned(),
    }
}

/// Each cited client statement that was corrected after it was cited, or
/// superseded without the claim citing the latest statement of its chain,
/// with the link text that says which; a corrected one says so first.
pub(crate) fn client_statement_changes(
    t: Text,
    data: &TopicWorkbenchWire,
    claim: &ClaimWire,
) -> Vec<(u64, String)> {
    claim
        .interprets
        .iter()
        .filter_map(|citation| {
            let candidate = data
                .client_statements
                .iter()
                .find(|candidate| candidate.statement == citation.statement)?;
            let statement = citation.statement;
            if candidate.version != citation.version {
                return Some((
                    statement,
                    t.get(Msg::StatementCorrected {
                        statement,
                        now: candidate.version,
                        cited: citation.version,
                    })
                    .into_owned(),
                ));
            }
            candidate.superseded_by?;
            let head = data.client_statement_head(statement);
            (!claim.interprets.iter().any(|cited| cited.statement == head)).then(|| {
                (
                    statement,
                    t.get(Msg::StatementSuperseded { statement, head })
                        .into_owned(),
                )
            })
        })
        .collect()
}

/// The review line of a claim whose cited client statement was corrected or
/// superseded, then a link to each such statement on S-11.
pub(crate) fn client_statement_review(
    t: Text,
    data: &TopicWorkbenchWire,
    claim: &ClaimWire,
) -> Element {
    let id = format!("claim-{}", claim.claim_id);
    rsx! {
        p { id: "{id}-client-statement-changed", class: "claim-record__row",
            "{t.get(Msg::ClientStatementChanged)}"
        }
        ul { id: "{id}-client-statement-changes", class: "claim-record__row",
            for (statement , text) in client_statement_changes(t, data, claim) {
                li { key: "{statement}",
                    a {
                        class: "link-control",
                        href: "{crate::client_relay::client_statement_href(data.topic_id, statement)}",
                        "{text}"
                    }
                }
            }
        }
    }
}

/// The review line of a claim linked to an earlier version of a concept
/// meaning that was corrected since, each such meaning by its public numbers,
/// then a link to the first such meaning on S-06.
pub(crate) fn meaning_correction_review(t: Text, topic_id: Uuid, claim: &ClaimWire) -> Element {
    let id = format!("claim-{}", claim.claim_id);
    let open = match claim.meaning_corrections.first() {
        Some(first) => crate::concept::meaning_href(topic_id, first.meaning),
        None => crate::concept::concepts_href(topic_id),
    };
    rsx! {
        p { id: "{id}-meaning-corrected", class: "claim-record__row", "{t.get(Msg::MeaningCorrected)}" }
        ul { id: "{id}-meaning-corrections", class: "claim-record__row",
            for correction in claim.meaning_corrections.iter() {
                li { key: "{correction.concept}-{correction.meaning}",
                    {t.get(Msg::MeaningCorrection { concept: correction.concept, meaning: correction.meaning, linked: correction.linked_version, current: correction.current_version }).into_owned()}
                }
            }
        }
        a {
            id: "{id}-meaning-corrected-open",
            class: "link-control",
            href: "{open}",
            "{t.get(Msg::OpenConceptLink)}"
        }
    }
}

/// A cited statement's link text, named by its number and kind as read.
pub(crate) fn cited_statement_text(
    t: Text,
    statement: u64,
    statements: &[ClientStatementCandidateWire],
) -> String {
    match statements
        .iter()
        .find(|candidate| candidate.statement == statement)
    {
        Some(candidate) => t
            .get(Msg::CitedStatementKind {
                statement,
                kind: statement_kind(t, candidate.kind, candidate.question),
            })
            .into_owned(),
        None => t.get(Msg::CitedStatement(statement)).into_owned(),
    }
}

/// A claim that cites client statements is the team's interpretation of them:
/// the fixed label, then a link to each cited statement on S-11.
pub(crate) fn claim_interpretation(
    t: Text,
    topic_id: Uuid,
    claim: &ClaimWire,
    statements: &[ClientStatementCandidateWire],
) -> Element {
    let id = format!("claim-{}", claim.claim_id);
    rsx! {
        p {
            id: "{id}-interpretation",
            class: "claim-record__row",
            "data-record-kind": "team_interpretation",
            "{t.get(Msg::TeamInterpretationOf)}"
        }
        ul { id: "{id}-interprets", class: "claim-record__row",
            for citation in claim.interprets.iter() {
                li { key: "{citation.statement}",
                    a {
                        class: "link-control",
                        href: "{crate::client_relay::client_statement_href(topic_id, citation.statement)}",
                        "{cited_statement_text(t, citation.statement, statements)}"
                    }
                }
            }
        }
    }
}

/// One claim. The state, the condition, the valid scope, what needs review and
/// what the viewer cannot access stay outside the folded review history. With
/// `readonly` (the evidence an understanding or decision relies on) there are
/// no forms.
#[component]
pub(crate) fn ClaimRecord(
    data: Rc<TopicWorkbenchWire>,
    claim: ClaimWire,
    current: Area,
    readonly: bool,
    reload: u64,
    workbench_revision: Signal<u64>,
    selected_objection: Signal<Option<Uuid>>,
) -> Element {
    let t = use_text();
    let topic = data.topic_id.to_string();
    let unknown = t.get(Msg::ValueUnknown).into_owned();
    let condition = claim.condition.clone().unwrap_or_else(|| unknown.clone());
    let scope = claim.scope.clone().unwrap_or_else(|| unknown.clone());
    rsx! {
        li {
            id: "claim-{claim.claim_id}",
            class: "claim-record",
            tabindex: "-1",
            "data-component": "claim-record",
            h3 { class: "type-heading", "{claim.body}" }
            p { class: "claim-record__row",
                {t.get(Msg::ClaimMeta { state: claim.state.clone(), form: claim.form.clone(), contributor: claim.contributor.clone() }).into_owned()}
            }
            if claim.state == crate::workbench::IF_PREMISE {
                p { class: "claim-record__row", "{t.get(Msg::ClaimNotAdopted)}" }
            }
            p { class: "claim-record__row", "{t.get(Msg::ClaimCondition(condition.clone()))}" }
            p { class: "claim-record__row", "{t.get(Msg::ClaimScope(scope.clone()))}" }
            for citation in &claim.evidence {
                if let Some(material) = data.materials.iter().find(|m| m.material_id == citation.material_id) {
                    TopicLink {
                        key: "{material.material_id}",
                        topic_id: topic.clone(),
                        anchor: format!("material-{}", material.material_id),
                        current,
                        class: "link-control claim-record__row",
                        {t.get(Msg::CitationVersion { title: material.title.clone(), version: citation.version }).into_owned()}
                        if citation.version != material.version {
                            " {t.get(Msg::CitationNow(material.version))}"
                        }
                    }
                }
            }
            if !claim.interprets.is_empty() {
                {claim_interpretation(t, data.topic_id, &claim, &data.client_statements)}
            }
            for revision in &claim.private_material_revisions {
                p { class: "claim-record__row",
                    {t.get(Msg::PrivateRevision { previous: revision.previous_version, current: revision.current_version }).into_owned()}
                }
            }
            if data.claim_cited_evidence_changed(&claim) {
                p { class: "claim-record__row", "{t.get(Msg::ClaimEvidenceChanged)}" }
                a {
                    class: "link-control",
                    href: "{crate::impact::impact_href(data.topic_id)}",
                    "{t.get(Msg::ReviewImpact)}"
                }
            }
            if data.claim_evidence_unavailable(&claim) {
                p { class: "claim-record__row",
                    "{t.get(Msg::ClaimEvidenceUnavailable(claim.evidence_unavailable_count))}"
                }
            }
            if data.claim_cited_client_statement_changed(&claim) {
                {client_statement_review(t, &data, &claim)}
            }
            if data.claim_linked_meaning_corrected(&claim) {
                {meaning_correction_review(t, data.topic_id, &claim)}
            }
            if claim.inaccessible_evidence_count > 0 {
                p { class: "claim-record__row", "{inaccessible_line(t, claim.inaccessible_evidence_count)}" }
            }
            DetailDisclosure {
                id: format!("claim-history-{}", claim.claim_id),
                summary: t.get(Msg::ReviewHistory).into_owned(),
                div { id: "claim-history-content-{claim.claim_id}",
                    if claim.review_history.is_empty() {
                        p { "{t.get(Msg::EmptyNone)}" }
                    }
                    for review in &claim.review_history {
                        p {
                            {t.get(Msg::ReviewEntry { previous: review.previous_state.clone(), state: review.state.clone(), reviewer: review.reviewer.clone(), at: utc(review.recorded_at_micros) }).into_owned()}
                        }
                        p { "{t.get(Msg::ReviewResult(review.result.clone()))}" }
                        p {
                            "{t.get(Msg::ClaimCondition(review.condition.clone().unwrap_or_else(|| unknown.clone())))}"
                        }
                    }
                }
            }
            if !readonly {
                WorkbenchForm {
                    topic_id: data.topic_id,
                    mode: REVIEW_CLAIM,
                    target: Some(claim.claim_id),
                    viewed_version: claim.version,
                    reload_generation: reload,
                    materials: data.materials.clone(),
                    claims: data.claims.clone(),
                    statements: data.client_statements.clone(),
                    oncommitted: move |_| workbench_revision += 1,
                }
            }
            Objections {
                topic_id: data.topic_id,
                claim: claim.clone(),
                materials: data.materials.clone(),
                claims: data.claims.clone(),
                reload_generation: reload,
                oncommitted: move |_| workbench_revision += 1,
                selected_objection,
                current,
                readonly,
            }
        }
    }
}

/// The sentence beside the "Record a claim" button after a confirmed record.
#[component]
pub(crate) fn RecordedOutcome() -> Element {
    let t = use_text();
    rsx! {
        FeedbackMessage {
            id: "record-claim-outcome",
            tone: Tone::Success,
            text: t.get(Msg::ClaimRecorded).into_owned(),
        }
    }
}

/// The claims of a topic: the heading with the button that opens the
/// "Record a claim" form in place (not a dialog), the form, and the list. The
/// form is hidden, never unmounted, so what was typed stays through closing.
/// A confirmed record closes the form, says so beside the button and moves the
/// focus to the button, then to the new claim once the read that holds it is
/// on the screen.
#[component]
pub(crate) fn ClaimsSection(
    data: Rc<TopicWorkbenchWire>,
    reload: u64,
    workbench_revision: Signal<u64>,
    selected_objection: Signal<Option<Uuid>>,
    /// The form's state, kept by the topic frame beyond this screen.
    claim_form: ClaimFormState,
    /// Whether the list (or its empty state) is shown: the whole-area empty
    /// state of a topic with nothing recorded stands in for it.
    show_list: bool,
) -> Element {
    let t = use_text();
    let mut on_demand = claim_form.on_demand;
    let open = on_demand().open;
    let recorded = on_demand().recorded.is_some();
    // The new claim takes the focus once its record is on the screen and
    // shown: not while the official view hides the exploration content, and
    // not while another screen is open (the request stays until it can).
    let official = try_use_context::<TopicContext>()
        .is_some_and(|context| (context.view)() == ContentView::Official);
    let new_claim = on_demand()
        .focus_pending
        .filter(|id| data.claims.iter().any(|claim| claim.claim_id == *id));
    // The claim whose focus is waiting for the content view to come back, for
    // whoever needs to know the attempt was made and deferred.
    let mut deferred = use_signal(|| None::<Uuid>);
    use_effect(use_reactive!(|new_claim, official| {
        let Some(id) = new_claim else {
            return;
        };
        if official {
            if *deferred.peek() != Some(id) {
                deferred.set(Some(id));
            }
            return;
        }
        spawn(async move {
            if crate::section_scroll::focus_element_when_shown(&format!("claim-{id}")).await {
                deferred.set(None);
                on_demand.write().focus_applied();
            }
        });
    }));
    // Leaving the screen ends the wait: coming back much later must not pull
    // the focus to an old claim. The draft, the retained request and the
    // success line are not touched.
    use_drop(move || {
        if let Ok(mut state) = on_demand.try_write() {
            state.focus_applied();
        }
    });
    rsx! {
        section {
            "aria-labelledby": "claims-heading",
            class: "section stack",
            "data-focus-deferred": deferred().map(|id| id.to_string()),
            div { class: "action-row",
                h2 { id: "claims-heading", class: "type-heading", "{t.get(Msg::ClaimsHeading)}" }
                ActionControl {
                    id: "record-claim-toggle",
                    label: t.get(Msg::RecordClaimOpen).into_owned(),
                    kind: ActionKind::Primary,
                    expanded: open,
                    controls: FORM_CONTAINER.to_string(),
                    onclick: move |_| {
                        if on_demand.peek().open {
                            on_demand.write().closed();
                            crate::section_scroll::focus_element_when_settled("record-claim-toggle");
                        } else {
                            on_demand.write().opened();
                            crate::section_scroll::focus_first_field_when_shown(FORM_CONTAINER);
                        }
                    },
                }
                if recorded {
                    RecordedOutcome {}
                }
            }
            div { id: FORM_CONTAINER, class: "section stack", hidden: !open,
                RecordClaimForm {
                    state: claim_form,
                    topic_id: data.topic_id,
                    reload_generation: reload,
                    materials: data.materials.clone(),
                    statements: data.client_statements.clone(),
                }
                ActionControl {
                    id: "record-claim-close",
                    label: t.get(Msg::FormClose).into_owned(),
                    kind: ActionKind::Secondary,
                    onclick: move |_| {
                        on_demand.write().closed();
                        crate::section_scroll::focus_element_when_settled("record-claim-toggle");
                    },
                }
            }
            if show_list {
                if data.claims.is_empty() {
                    EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
                } else {
                    ul { class: "claim-list item-list",
                        for claim in data.claims.iter() {
                            ClaimRecord {
                                key: "{claim.claim_id}",
                                data: data.clone(),
                                claim: claim.clone(),
                                current: Area::Evidence,
                                readonly: false,
                                reload,
                                workbench_revision,
                                selected_objection,
                            }
                        }
                    }
                }
            }
        }
    }
}
