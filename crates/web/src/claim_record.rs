//! The claim records of a topic (S-02): the "Claims" section with its
//! on-demand "Record a claim" form beside the list, and one claim-record that
//! keeps the claim's state, condition, scope, review needs and access limits
//! outside the folded history.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::client_relay::ClientStatementKindWire;
use ideapot_wire::workbench::{ClaimWire, ClientStatementCandidateWire, TopicWorkbenchWire};

use crate::claim_form::{ClaimFormState, RecordClaimForm};
use crate::controls::{DetailDisclosure, EmptyState};
use crate::form::{record_anchor, use_landing, FormRegion, FormToggle};
use crate::i18n::{use_text, Msg, Text};
use crate::review_form::ReviewClaimForm;
use crate::topic_links::TopicLink;
use crate::workbench::{utc, Objections};
use crate::workspace_nav::Area;

/// The accessible sentence for an access limit on a claim's citations.
pub(crate) fn inaccessible_line(t: Text, count: u32) -> String {
    t.get(Msg::InaccessibleEvidence(count)).into_owned()
}

/// Whether the claim cites an online material the viewer can read: only such
/// a viewer is told that what cites it never goes to the AI or a hand-off.
pub(crate) fn cites_online_material(data: &TopicWorkbenchWire, claim: &ClaimWire) -> bool {
    claim.evidence.iter().any(|citation| {
        data.materials.iter().any(|material| {
            material.material_id == citation.material_id && material.online.is_some()
        })
    })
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
    let id = record_anchor("claim", &claim.claim_id);
    rsx! {
        p { id: "{id}-client-statement-changed", class: "claim-record__row",
            "{t.get(Msg::ClientStatementChanged)}"
        }
        ul { id: "{id}-client-statement-changes", class: "claim-record__row",
            for (statement , text) in client_statement_changes(t, data, claim) {
                li { key: "{statement}",
                    crate::topic_links::InAppLink {
                        class: "link-control".to_owned(),
                        href: crate::client_relay::client_statement_href(data.topic_id, statement),
                        "{text}"
                    }
                }
            }
        }
    }
}

/// The review line of a claim linked to an earlier version of a concept
/// meaning that was corrected since, each such meaning by its public numbers,
/// then a link to the first such meaning on the concepts screen (a router
/// move inside the frame, scrolled to once drawn).
pub(crate) fn meaning_correction_review(
    t: Text,
    topic_id: Uuid,
    claim: &ClaimWire,
    current: Area,
) -> Element {
    let id = record_anchor("claim", &claim.claim_id);
    rsx! {
        p { id: "{id}-meaning-corrected", class: "claim-record__row", "{t.get(Msg::MeaningCorrected)}" }
        ul { id: "{id}-meaning-corrections", class: "claim-record__row",
            for correction in claim.meaning_corrections.iter() {
                li { key: "{correction.concept}-{correction.meaning}",
                    {t.get(Msg::MeaningCorrection { concept: correction.concept, meaning: correction.meaning, linked: correction.linked_version, current: correction.current_version }).into_owned()}
                }
            }
        }
        if let Some(first) = claim.meaning_corrections.first() {
            TopicLink {
                topic_id: topic_id.to_string(),
                anchor: format!("meaning-{}", first.meaning),
                current,
                id: format!("{id}-meaning-corrected-open"),
                "{t.get(Msg::OpenConceptLink)}"
            }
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
    let id = record_anchor("claim", &claim.claim_id);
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
                    crate::topic_links::InAppLink {
                        class: "link-control".to_owned(),
                        href: crate::client_relay::client_statement_href(topic_id, citation.statement),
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
    selected_objection: Signal<Option<Uuid>>,
) -> Element {
    let t = use_text();
    let topic = data.topic_id.to_string();
    let unknown = t.get(Msg::ValueUnknown).into_owned();
    let condition = claim.condition.clone().unwrap_or_else(|| unknown.clone());
    let scope = claim.scope.clone().unwrap_or_else(|| unknown.clone());
    {
        let machine_if_premise = crate::machine_text::IF_PREMISE;
        rsx! {
            li {
                id: record_anchor("claim", &claim.claim_id),
                class: "claim-record",
                tabindex: "-1",
                "data-component": "claim-record",
                h3 { class: "type-heading", "{claim.body}" }
                p { class: "claim-record__row",
                    {t.get(Msg::ClaimMeta { state: claim.state.clone(), form: claim.form.clone(), contributor: claim.contributor.clone() }).into_owned()}
                }
                if claim.ai_proposed {
                    p {
                        id: format!("{}-ai-origin", record_anchor("claim", &claim.claim_id)),
                        class: "claim-record__row",
                        "data-component": "claim-ai-origin",
                        {t.get(Msg::ClaimAiOrigin { contributor: claim.contributor.clone() }).into_owned()}
                    }
                }
                if claim.state == machine_if_premise {
                    p { class: "claim-record__row", "{t.get(Msg::ClaimNotAdopted)}" }
                }
                p { class: "claim-record__row", "{t.get(Msg::ClaimCondition(condition.clone()))}" }
                p { class: "claim-record__row", "{t.get(Msg::ClaimScope(scope.clone()))}" }
                for citation in &claim.evidence {
                    if let Some(material) = data.materials.iter().find(|m| m.material_id == citation.material_id) {
                        TopicLink {
                            key: "{material.material_id}",
                            topic_id: topic.clone(),
                            anchor: record_anchor("material", &material.material_id),
                            current,
                            class: "link-control claim-record__row",
                            {t.get(Msg::CitationVersion { title: material.title.clone(), version: citation.version }).into_owned()}
                            if citation.version != material.version {
                                " {t.get(Msg::CitationNow(material.version))}"
                            }
                        }
                    }
                }
                if cites_online_material(&data, &claim) {
                    p {
                        class: "claim-record__row",
                        "data-component": "claim-online-source",
                        "{t.get(Msg::CitesOnlineMaterialNote)}"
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
                    crate::topic_links::InAppLink {
                        class: "link-control".to_owned(),
                        href: crate::impact::impact_href(data.topic_id),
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
                    {meaning_correction_review(t, data.topic_id, &claim, current)}
                }
                if claim.inaccessible_evidence_count > 0 {
                    p { class: "claim-record__row", "{inaccessible_line(t, claim.inaccessible_evidence_count)}" }
                }
                DetailDisclosure {
                    id: record_anchor("claim-history", &claim.claim_id),
                    summary: t.get(Msg::ReviewHistory).into_owned(),
                    div { id: record_anchor("claim-history-content", &claim.claim_id),
                        if claim.review_history.is_empty() {
                            p { "{t.get(Msg::EmptyNone)}" }
                        }
                        for review in &claim.review_history {
                            p {
                                {t.get(Msg::ReviewEntry { previous: review.previous_state.clone(), state: review.state.clone(), reviewer: review.reviewer.clone(), at: utc(review.recorded_at_micros, &t) }).into_owned()}
                            }
                            p { "{t.get(Msg::ReviewResult(review.result.clone()))}" }
                            p {
                                "{t.get(Msg::ClaimCondition(review.condition.clone().unwrap_or_else(|| unknown.clone())))}"
                            }
                        }
                    }
                }
                if !readonly {
                    ReviewClaimForm {
                        data: data.clone(),
                        claim_id: claim.claim_id,
                        reload_generation: reload,
                    }
                }
                Objections {
                    data: data.clone(),
                    claim: claim.clone(),
                    reload_generation: reload,
                    selected_objection,
                    current,
                    readonly,
                }
            }
        }
    }
}

/// A claim as another record names it: a claim-record in short, for the claims
/// that cite one material. It is the claim's body as a link to the full record
/// on this screen (which holds the id, the forms and the history, so none are
/// drawn twice), its state and condition, and the version of `material_id` it
/// cites.
#[component]
pub(crate) fn ClaimReference(
    data: Rc<TopicWorkbenchWire>,
    claim: ClaimWire,
    material_id: Uuid,
    current: Area,
) -> Element {
    let t = use_text();
    let condition = claim
        .condition
        .clone()
        .unwrap_or_else(|| t.get(Msg::ValueUnknown).into_owned());
    let cited = claim
        .evidence
        .iter()
        .find(|citation| citation.material_id == material_id);
    let material = data
        .materials
        .iter()
        .find(|material| material.material_id == material_id);
    {
        let machine_if_premise = crate::machine_text::IF_PREMISE;
        rsx! {
            li { class: "claim-record", "data-component": "claim-record",
                TopicLink {
                    topic_id: data.topic_id.to_string(),
                    anchor: record_anchor("claim", &claim.claim_id),
                    current,
                    "{claim.body}"
                }
                p { class: "claim-record__row",
                    {t.get(Msg::ClaimMeta { state: claim.state.clone(), form: claim.form.clone(), contributor: claim.contributor.clone() }).into_owned()}
                }
                if claim.state == machine_if_premise {
                    p { class: "claim-record__row", "{t.get(Msg::ClaimNotAdopted)}" }
                }
                p { class: "claim-record__row", "{t.get(Msg::ClaimCondition(condition.clone()))}" }
                if let (Some(citation), Some(material)) = (cited, material) {
                    p { class: "claim-record__row",
                        {t.get(Msg::CitationVersion { title: material.title.clone(), version: citation.version }).into_owned()}
                        if citation.version != material.version {
                            "{t.get(Msg::CitationNow(material.version))}"
                        }
                    }
                }
            }
        }
    }
}

/// A claim an S-06 link names: a claim-record in short, drawn from the
/// concepts read alone (the claim's number in that read and, as `children`,
/// the facts the link recorded of it). The read carries no claim identifier,
/// so the record links to nothing itself; the link's way to the claims goes
/// to their area.
#[component]
pub(crate) fn LinkedClaim(number: u64, children: Element) -> Element {
    let t = use_text();
    rsx! {
        div { class: "claim-record", "data-component": "claim-record",
            p { class: "claim-record__row", {t.get(Msg::TargetNameClaim { number }).into_owned()} }
            {children}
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
    selected_objection: Signal<Option<Uuid>>,
    /// The form's state, kept by the topic frame beyond this screen.
    claim_form: ClaimFormState,
    /// Whether the list (or its empty state) is shown: the whole-area empty
    /// state of a topic with nothing recorded stands in for it.
    show_list: bool,
    /// Whether this section carries the screen's one material-version gloss:
    /// the first place a `title vN` appears (the form's sources, the
    /// citations), so the materials list below does not repeat it.
    #[props(default)]
    material_gloss: bool,
) -> Element {
    let t = use_text();
    let on_demand = claim_form.on_demand;
    let deferred = use_landing(on_demand, data.clone());
    rsx! {
        section {
            "aria-labelledby": "claims-heading",
            class: "section stack",
            "data-focus-deferred": deferred().map(|landing| landing.element_id()),
            div { class: "action-row",
                h2 { id: "claims-heading", class: "type-heading", "{t.get(Msg::ClaimsHeading)}" }
                FormToggle {
                    base: "record-claim",
                    label: Msg::RecordClaimOpen,
                    outcome: Msg::ClaimRecorded,
                    on_demand,
                    offered: true,
                }
            }
            // <12.29>
            if material_gloss {
                p { class: "type-meta", "data-gloss": "material", "{t.get(Msg::MaterialVersionGloss)}" }
            }
            FormRegion { base: "record-claim", on_demand,
                RecordClaimForm {
                    state: claim_form,
                    topic_id: data.topic_id,
                    reload_generation: reload,
                    materials: data.materials.clone(),
                    statements: data.client_statements.clone(),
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
                                selected_objection,
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::tests::fixtures;
    use ideapot_wire::connector::OnlineMaterialWire;
    use ideapot_wire::workbench::MaterialCitationWire;

    fn online() -> OnlineMaterialWire {
        OnlineMaterialWire {
            source: "Team docs".into(),
            boundary: "Connection-internal document".into(),
            collected_at_micros: 0,
            version_kind: Some("ETag".into()),
            sha256: None,
            issue: None,
            can_import_again: false,
            scope_revoked: false,
            can_refresh: false,
            newer: None,
            access_restored: Vec::new(),
            git: None,
            conversation: None,
        }
    }

    fn citing(materials: &[u128]) -> ClaimWire {
        ClaimWire {
            evidence: materials
                .iter()
                .map(|id| MaterialCitationWire {
                    material_id: Uuid::from_u128(*id),
                    version: 1,
                })
                .collect(),
            ..fixtures::claim(1, 1)
        }
    }

    #[test]
    fn a_claim_is_marked_only_for_a_viewer_who_can_see_the_online_material_it_cites() {
        let mut shown = fixtures::material(10, "Doc", 1);
        shown.online = Some(online());
        let file = fixtures::material(11, "Notes", 1);
        let data = fixtures::topic_data_with_materials(vec![shown, file]);
        assert!(cites_online_material(&data, &citing(&[10])));
        assert!(cites_online_material(&data, &citing(&[11, 10])));
        assert!(!cites_online_material(&data, &citing(&[11])));
        assert!(!cites_online_material(&data, &citing(&[])));
        // A viewer whose read does not carry the material gets no mark, only
        // the existing count of evidence they cannot see.
        let without = fixtures::topic_data_with_materials(vec![fixtures::material(11, "Notes", 1)]);
        assert!(!cites_online_material(&without, &citing(&[10])));
    }
}
