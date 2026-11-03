// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stored-byte comparisons and the shared human/AI wording adoption editor.
use crate::workbench::{Fields, TextField};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::agreement::*;

pub(crate) fn effective_optional(value: &str) -> Option<&str> {
    (!value.trim().is_empty()).then_some(value)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RefinementFields {
    pub wording: String,
    pub conditions: String,
    pub uncertainty: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WordingSnapshot {
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChangedField {
    Wording,
    Conditions,
    Uncertainty,
}
impl ChangedField {
    fn name(self) -> &'static str {
        match self {
            Self::Wording => "wording",
            Self::Conditions => "conditions",
            Self::Uncertainty => "uncertainty",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Wording => "Wording",
            Self::Conditions => "Conditions",
            Self::Uncertainty => "Uncertainty",
        }
    }
    fn value(self, snapshot: &WordingSnapshot) -> &str {
        match self {
            Self::Wording => &snapshot.wording,
            Self::Conditions => snapshot.conditions.as_deref().unwrap_or("None stated"),
            Self::Uncertainty => snapshot.uncertainty.as_deref().unwrap_or("None stated"),
        }
    }
}
impl RefinementFields {
    fn snapshot(&self) -> WordingSnapshot {
        WordingSnapshot {
            wording: self.wording.clone(),
            conditions: effective_optional(&self.conditions).map(str::to_owned),
            uncertainty: effective_optional(&self.uncertainty).map(str::to_owned),
        }
    }
}
pub(crate) fn field_changes(base: &WordingSnapshot, draft: &RefinementFields) -> Vec<ChangedField> {
    let mut changes = Vec::new();
    if base.wording != draft.wording {
        changes.push(ChangedField::Wording);
    }
    if base.conditions.as_deref() != effective_optional(&draft.conditions) {
        changes.push(ChangedField::Conditions);
    }
    if base.uncertainty.as_deref() != effective_optional(&draft.uncertainty) {
        changes.push(ChangedField::Uncertainty);
    }
    changes
}
pub(crate) fn premises_changed(
    before: &[DecisionPremiseWire],
    after: &[DecisionPremiseWire],
) -> bool {
    !before
        .iter()
        .map(|p| p.claim_id)
        .eq(after.iter().map(|p| p.claim_id))
}
pub(crate) fn pending_statements(data: &TopicAgreementWire) -> Vec<&str> {
    data.related_members
        .iter()
        .filter(|m| m.statement.is_none())
        .map(|m| m.handle.as_str())
        .collect()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RefinementBase {
    pub topic_version: u64,
    pub wording_version: u64,
    pub snapshot: WordingSnapshot,
    pub premises: Vec<Uuid>,
}
impl RefinementBase {
    pub(crate) fn from_decision(topic_version: u64, decision: &DecisionWordingWire) -> Self {
        Self {
            topic_version,
            wording_version: decision.wording_version,
            snapshot: WordingSnapshot {
                wording: decision.wording.clone(),
                conditions: decision.conditions.clone(),
                uncertainty: decision.uncertainty.clone(),
            },
            premises: decision.premises.iter().map(|p| p.claim_id).collect(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refinement {
    pub base: RefinementBase,
    pub fields: RefinementFields,
    pub reason: String,
    pub retry: Option<AgreementCommandWire>,
    pub pending: bool,
    pub error: Option<String>,
    pub conflicted: bool,
    pub unknown: bool,
    /// The number of the requester's own AI wording suggestion that filled the
    /// editor; `None` for a refinement started from the wording itself.
    pub adopted_from: Option<u32>,
}
impl Refinement {
    pub(crate) fn start(base: RefinementBase) -> Self {
        let fields = RefinementFields {
            wording: base.snapshot.wording.clone(),
            conditions: base.snapshot.conditions.clone().unwrap_or_default(),
            uncertainty: base.snapshot.uncertainty.clone().unwrap_or_default(),
        };
        Self::adopt(base, fields)
    }
    pub(crate) fn adopt(base: RefinementBase, fields: RefinementFields) -> Self {
        Self {
            base,
            fields,
            reason: String::new(),
            retry: None,
            pending: false,
            error: None,
            conflicted: false,
            unknown: false,
            adopted_from: None,
        }
    }
    pub(crate) fn changed(&self) -> bool {
        !field_changes(&self.base.snapshot, &self.fields).is_empty()
    }
    pub(crate) fn request(&self, topic_id: Uuid) -> AgreementCommandWire {
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.base.topic_version,
            wording_version: self.base.wording_version,
            wording: self.fields.wording.clone(),
            conditions: self.fields.conditions.clone(),
            uncertainty: self.fields.uncertainty.clone(),
            reason: self.reason.clone(),
            premises: self.base.premises.clone(),
        };
        self.retry
            .as_ref()
            .filter(|r| r.action == action)
            .cloned()
            .unwrap_or_else(|| AgreementCommandWire {
                command_id: Uuid::now_v7(),
                topic_id,
                action,
            })
    }
}
pub(crate) const UNKNOWN: &str = "Outcome unknown: the new wording version may or may not have been recorded. Your refinement is kept; submit again to confirm (the same request is reused).";
pub(crate) fn refinement_failure(error: &ServerFnError) -> (String, bool) {
    let ServerFnError::ServerError { message, .. } = error else {
        return (UNKNOWN.into(), false);
    };
    match message.as_str() {
        "Context changed since you loaded it; reload to compare" => ("Not submitted: the topic or the decision wording changed after your preview. Your refinement is kept. Reload the decision to compare it with the current wording, then submit again.".into(), true),
        "not found" => ("Topic unavailable".into(), false),
        "Topic workbench unavailable" => (UNKNOWN.into(), false),
        _ => (format!("Not submitted: {message}. Your refinement is kept."), false),
    }
}
#[component]
fn FieldChanges(
    base: WordingSnapshot,
    snapshot: WordingSnapshot,
    changes: Vec<ChangedField>,
    before: String,
    after: String,
) -> Element {
    rsx! { for field in changes { li { "data-field": field.name(), p { "{field.title()} changed" } p { "data-side": "before", class: "whitespace-pre-wrap", "Before ({before}): {field.value(&base)}" } p { "data-side": "after", class: "whitespace-pre-wrap", "After ({after}): {field.value(&snapshot)}" } } } }
}
fn premise_text(premises: &[DecisionPremiseWire]) -> String {
    if premises.is_empty() {
        "None linked".into()
    } else {
        premises
            .iter()
            .map(|p| format!("“{}”", p.claim))
            .collect::<Vec<_>>()
            .join("; ")
    }
}
#[component]
pub(crate) fn WordingChangeSection(data: TopicAgreementWire) -> Element {
    let Some(current) = &data.decision else {
        return rsx! {};
    };
    let Some(previous) = current.earlier_versions.first() else {
        return rsx! {};
    };
    let p = previous.wording_version;
    let n = current.wording_version;
    let base = WordingSnapshot {
        wording: previous.wording.clone(),
        conditions: previous.conditions.clone(),
        uncertainty: previous.uncertainty.clone(),
    };
    let snapshot = WordingSnapshot {
        wording: current.wording.clone(),
        conditions: current.conditions.clone(),
        uncertainty: current.uncertainty.clone(),
    };
    let changes: Vec<_> = [
        ChangedField::Wording,
        ChangedField::Conditions,
        ChangedField::Uncertainty,
    ]
    .into_iter()
    .filter(|field| match field {
        ChangedField::Wording => base.wording != snapshot.wording,
        ChangedField::Conditions => base.conditions != snapshot.conditions,
        ChangedField::Uncertainty => base.uncertainty != snapshot.uncertainty,
    })
    .collect();
    let pending = pending_statements(&data);
    let premise_change = premises_changed(&previous.premises, &current.premises);
    let no_changes = changes.is_empty() && !premise_change;
    rsx! { section { id: "wording-change", "aria-labelledby": "wording-change-heading",
        h4 { id: "wording-change-heading", "Changes from decision wording v{p}" }
        p { id: "wording-review-status", if pending.is_empty() { "Every related member has stated on decision wording v{n}." } else { "Review needed: decision wording v{n} replaces v{p}. Statements on earlier wording do not count; every related member must state on v{n}." } }
        if !pending.is_empty() { p { "Not yet stated on v{n}:" } ul { id: "wording-review-pending", for handle in pending { li { "{handle}" } } } }
        if no_changes { p { id: "wording-change-none", "The wording, conditions, uncertainty and premises are the same as in v{p}." } }
        else { ul { id: "wording-changes", FieldChanges { base, snapshot, changes, before: format!("v{p}"), after: format!("v{n}") }
            if premise_change { li { "data-field": "premises", p { "Premises changed" } p { "data-side": "before", "Before (v{p}): {premise_text(&previous.premises)}" } p { "data-side": "after", "After (v{n}): {premise_text(&current.premises)}" } } }
        } }
    } }
}
const WORDING: &str = "Refined wording";
const CONDITIONS: &str = "Refined conditions (optional)";
const UNCERTAINTY: &str = "Refined uncertainty (optional)";
const REASON: &str = "Reason for the new wording version";
#[component]
pub(crate) fn RefinementEditor(
    mut refinement: Signal<Option<Refinement>>,
    onsubmit: EventHandler<()>,
    ondiscard: EventHandler<()>,
) -> Element {
    let fields = use_signal(|| {
        let initial = refinement
            .peek()
            .as_ref()
            .cloned()
            .expect("mounted refinement");
        Fields::from([
            (WORDING.into(), initial.fields.wording),
            (CONDITIONS.into(), initial.fields.conditions),
            (UNCERTAINTY.into(), initial.fields.uncertainty),
            (REASON.into(), initial.reason),
        ])
    });
    let mut errors = use_signal(Fields::new);
    let Some(state) = refinement() else {
        return rsx! {};
    };
    let sync = move |name: &'static str| {
        let values = fields.read();
        if let Some(state) = refinement.write().as_mut() {
            let target = match name {
                WORDING => &mut state.fields.wording,
                CONDITIONS => &mut state.fields.conditions,
                UNCERTAINTY => &mut state.fields.uncertainty,
                REASON => &mut state.reason,
                _ => return,
            };
            target.clone_from(&values[name]);
        }
    };
    let w = state.base.wording_version;
    let t = state.base.topic_version;
    let changes = field_changes(&state.base.snapshot, &state.fields);
    let changed_names = changes
        .iter()
        .map(|f| f.name())
        .collect::<Vec<_>>()
        .join(", ");
    rsx! { section { id: "wording-refinement", "data-component": "wording-refinement", "aria-labelledby": "wording-refinement-heading", tabindex: "-1",
        onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
        h3 { id: "wording-refinement-heading", "Refine official wording" }
        if let Some(number) = state.adopted_from {
            p { id: "wording-refinement-ai-source", "Filled from AI suggestion {number} — AI generated (not agreement). Edit it and enter your own reason; you will be the author of the new wording version." }
        }
        p { id: "wording-refinement-base", "Refining decision wording v{w} at Topic v{t}. Any difference from it, even a typo fix, is a change of meaning or conditions: it is submitted as a new wording version, every related member must state on it again, and it cannot be officialized directly." }
        p { id: "wording-refinement-state", if changes.is_empty() { "No changes from decision wording v{w}. The preview can be officialized as it is." } else { "Changed from decision wording v{w}: {changed_names}. This cannot be officialized directly." } }
        if !changes.is_empty() { ul { id: "wording-refinement-changes", FieldChanges { base: state.base.snapshot.clone(), snapshot: state.fields.snapshot(), changes, before: format!("v{w}"), after: "refined" } } }
        if let Some(error) = state.error { p { id: "wording-refinement-error", role: "alert", "{error}" } }
        form { "aria-label": "New wording version", onsubmit: move |event| {
            event.prevent_default();
            errors.write().clear();
            let Some(mut current) = refinement() else { return; };
            if current.pending || current.unknown { return; }
            if !current.changed() { current.error = Some(format!("Nothing to submit: the refinement matches decision wording v{}. Officialize the preview as it is, or change the wording, conditions or uncertainty.", current.base.wording_version)); refinement.set(Some(current)); return; }
            let validation = if current.fields.wording.trim().is_empty() { Some((WORDING, "Enter decision wording.")) } else if current.reason.trim().is_empty() { Some((REASON, "Enter a reason for the new wording version.")) } else { None };
            if let Some((name, message)) = validation { errors.write().insert(name.into(), message.into()); current.error = Some(format!("{message} Your refinement is kept.")); refinement.set(Some(current)); return; }
            onsubmit.call(());
        },
            fieldset { disabled: state.pending || state.unknown,
                for name in [WORDING, CONDITIONS, UNCERTAINTY, REASON] { TextField { name, fields, errors, scope: "wording-refinement", multiline: true, onedit: sync } }
                button { r#type: "submit", if state.pending { "Submitting…" } else { "Submit as new wording version" } }
                button { r#type: "button", onclick: move |_| ondiscard.call(()), "Discard refinement" }
            }
        }
        if state.unknown {
            button { id: "wording-refinement-recovery", r#type: "button", disabled: state.pending, onclick: move |_| onsubmit.call(()), "Recover wording refinement" }
        }
    } }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> WordingSnapshot {
        WordingSnapshot {
            wording: "Pilot".into(),
            conditions: None,
            uncertainty: None,
        }
    }
    fn fields(wording: &str) -> RefinementFields {
        RefinementFields {
            wording: wording.into(),
            conditions: String::new(),
            uncertainty: String::new(),
        }
    }
    fn premise(id: u128, claim: &str) -> DecisionPremiseWire {
        DecisionPremiseWire {
            claim_id: Uuid::from_u128(id),
            claim: claim.into(),
            state: "Fact".into(),
            condition: None,
        }
    }
    fn data() -> TopicAgreementWire {
        TopicAgreementWire {
            schema_version: 1,
            topic_id: Uuid::from_u128(101),
            topic_version: 7,
            read_at_micros: 0,
            viewer_related: true,
            decision: Some(DecisionWordingWire {
                wording_version: 2,
                topic_version: 7,
                wording: "Pilot!".into(),
                conditions: None,
                uncertainty: None,
                recorded_by: "owner".into(),
                recorded_at_micros: 0,
                revision_reason: Some("Fix".into()),
                earlier_versions: vec![EarlierDecisionWordingWire {
                    wording_version: 1,
                    topic_version: 7,
                    wording: "Pilot".into(),
                    conditions: None,
                    uncertainty: None,
                    recorded_by: "owner".into(),
                    recorded_at_micros: 0,
                    revision_reason: None,
                    premises: vec![],
                }],
                premises: vec![],
                premise_review: None,
                premise_chain_truncated: false,
            }),
            related_members: ["owner", "observer", "third"]
                .into_iter()
                .map(|handle| RelatedDecisionMemberWire {
                    handle: handle.into(),
                    is_viewer: handle == "owner",
                    participation_reason: "Related".into(),
                    understanding: DecisionUnderstandingWire::NoneYet,
                    statement: None,
                })
                .collect(),
            consensus: ConsensusWire {
                outcome: "NotConsensus".into(),
                block_reason: Some("AgreementMissing".into()),
                related: 3,
                agree: 0,
                dissent: 0,
                hold: 0,
                not_stated: 3,
            },
            history: vec![],
            context_change: None,
            official: None,
            premise_candidates: vec![],
            reconsideration: None,
        }
    }
    fn render(data: TopicAgreementWire) -> String {
        let mut dom =
            VirtualDom::new_with_props(WordingChangeSection, WordingChangeSectionProps { data });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }
    #[test]
    fn comparisons_use_exact_stored_bytes_and_optional_empty_semantics() {
        assert!(field_changes(&base(), &fields("Pilot")).is_empty());
        for changed in ["Pilots", "Pilot ", " Pilot", "pilot", "Pilot."] {
            assert_eq!(
                field_changes(&base(), &fields(changed)),
                [ChangedField::Wording]
            );
        }
        for (before, after) in [("é", "e\u{301}"), ("a\r\nb", "a\nb")] {
            assert_eq!(
                field_changes(
                    &WordingSnapshot {
                        wording: before.into(),
                        ..base()
                    },
                    &fields(after)
                ),
                [ChangedField::Wording]
            );
        }
        for empty in ["", "  ", "\n\t"] {
            let mut draft = fields("Pilot");
            draft.conditions = empty.into();
            draft.uncertainty = empty.into();
            assert!(field_changes(&base(), &draft).is_empty());
        }
        let base = WordingSnapshot {
            conditions: Some("x".into()),
            uncertainty: Some("y".into()),
            ..base()
        };
        let mut draft = fields("Pilot!");
        draft.conditions = "  x".into();
        assert_eq!(
            field_changes(&base, &draft),
            [
                ChangedField::Wording,
                ChangedField::Conditions,
                ChangedField::Uncertainty
            ]
        );
        assert_eq!(
            field_changes(&base, &fields("Pilot")),
            [ChangedField::Conditions, ChangedField::Uncertainty]
        );
    }
    #[test]
    fn premises_compare_identifiers_in_order_not_claim_display() {
        let a = premise(1, "A");
        let b = premise(2, "B");
        assert!(!premises_changed(
            &[a.clone(), b.clone()],
            &[a.clone(), b.clone()]
        ));
        assert!(premises_changed(&[a.clone(), b.clone()], &[b, a.clone()]));
        assert!(premises_changed(&[], &[a]));
    }
    #[test]
    fn pending_is_current_related_order_and_any_position_or_topic_counts() {
        let mut data = data();
        data.related_members[1].statement = Some(DecisionStatementWire {
            position: "Dissent".into(),
            wording_version: 2,
            topic_version: 6,
            reason: None,
            recorded_at_micros: 0,
        });
        assert_eq!(pending_statements(&data), ["owner", "third"]);
        data.related_members.remove(0);
        assert_eq!(pending_statements(&data), ["third"]);
    }
    #[test]
    fn failure_classification_preserves_unknown_and_conflict() {
        let (text, conflict) = refinement_failure(&ServerFnError::new(
            "Context changed since you loaded it; reload to compare",
        ));
        assert!(conflict);
        assert!(text.contains("Your refinement is kept. Reload"));
        assert_eq!(
            refinement_failure(&ServerFnError::new("not found")),
            ("Topic unavailable".into(), false)
        );
        assert_eq!(
            refinement_failure(&ServerFnError::new("Only related members")),
            (
                "Not submitted: Only related members. Your refinement is kept.".into(),
                false
            )
        );
        assert_eq!(
            refinement_failure(&ServerFnError::new("Topic workbench unavailable")),
            (UNKNOWN.into(), false)
        );
        assert_eq!(
            refinement_failure(&ServerFnError::StreamError("lost response".into())),
            (UNKNOWN.into(), false)
        );
    }
    #[test]
    fn change_section_is_absent_until_a_revision_and_then_shows_exact_blocks() {
        let mut value = data();
        value.decision.as_mut().unwrap().earlier_versions.clear();
        assert!(!render(value).contains("wording-change"));
        let mut revised = data();
        revised.related_members.truncate(2);
        let html = render(revised);
        assert_eq!(html.matches("data-field=\"wording\"").count(), 1);
        assert!(html.contains("Before (v1): Pilot"));
        assert!(html.contains("After (v2): Pilot!"));
        assert!(html.contains("Review needed: decision wording v2 replaces v1."));
        assert!(html.find(">owner<").unwrap() < html.find(">observer<").unwrap());
        assert_eq!(html.matches("<li").count(), 3); // Two pending members and one changed field.
        assert!(!html.contains("<article"));
        assert!(!html.contains("role=\"status\""));
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains(&Uuid::from_u128(101).to_string()));
    }
    #[test]
    fn condition_removal_premise_only_identical_and_review_completion_render() {
        let mut value = data();
        let decision = value.decision.as_mut().unwrap();
        decision.wording = "Pilot".into();
        decision.earlier_versions[0].conditions = Some("Limit".into());
        let html = render(value.clone());
        assert!(html.contains("Conditions changed"));
        assert!(html.contains("After (v2): None stated"));
        let decision = value.decision.as_mut().unwrap();
        decision.earlier_versions[0].conditions = None;
        decision.premises = vec![premise(44, "Evidence")];
        let html = render(value.clone());
        assert!(html.contains("Premises changed"));
        assert!(html.contains("Before (v1): None linked"));
        assert!(html.contains("“Evidence”"));
        assert!(!html.contains(&Uuid::from_u128(44).to_string()));
        value.decision.as_mut().unwrap().premises.clear();
        for member in &mut value.related_members {
            member.statement = Some(DecisionStatementWire {
                position: "Hold".into(),
                wording_version: 2,
                topic_version: 6,
                reason: None,
                recorded_at_micros: 0,
            });
        }
        let html = render(value);
        assert!(html.contains("wording-change-none"));
        assert!(html.contains("Every related member has stated on decision wording v2."));
        assert!(!html.contains("wording-review-pending"));
    }
    #[component]
    fn EditorHarness(state: Refinement) -> Element {
        let refinement = use_signal(|| Some(state));
        rsx! { RefinementEditor { refinement, onsubmit: move |_| {}, ondiscard: move |_| {} } }
    }
    fn render_editor(state: Refinement) -> String {
        let mut dom = VirtualDom::new_with_props(EditorHarness, EditorHarnessProps { state });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }
    #[test]
    fn adoption_opens_shared_editor_with_blank_reason_and_preserves_premises_and_retry() {
        let mut value = data();
        value.decision.as_mut().unwrap().premises = vec![premise(44, "Evidence")];
        let base = RefinementBase::from_decision(7, value.decision.as_ref().unwrap());
        let mut state = Refinement::adopt(base, fields("AI proposal"));
        assert!(state.reason.is_empty());
        state.reason = "Human reason".into();
        let first = state.request(value.topic_id);
        assert!(
            matches!(&first.action, AgreementActionWire::ReviseDecision { premises, .. } if premises == &[Uuid::from_u128(44)])
        );
        state.retry = Some(first.clone());
        assert_eq!(state.request(value.topic_id), first);
        state.fields.wording.push('!');
        assert_ne!(state.request(value.topic_id).command_id, first.command_id);
        let html = render_editor(state.clone());
        assert!(html.contains("wording-refinement-changes"));
        assert!(html.contains("AI proposal!"));
        assert!(!html.contains("<article"));
        assert!(html.contains("Changed from decision wording v2: wording."));
        assert!(html.contains("After (refined): AI proposal!"));
        assert!(html.contains("Refining decision wording v2 at Topic v7."));
        assert_eq!(html.matches("<textarea").count(), 4);
        assert_eq!(html.matches("<button").count(), 2);
        for label in [WORDING, CONDITIONS, UNCERTAINTY, REASON] {
            assert!(html.contains(label));
        }
        state.error = Some(UNKNOWN.into());
        state.unknown = true;
        state.pending = true;
        let html = render_editor(state);
        assert!(html.contains("wording-refinement-recovery"));
        assert!(html.contains("disabled"));
        assert!(html.contains("Submitting…"));
        assert!(html.contains("role=\"alert\""));
        let unchanged = Refinement::start(RefinementBase::from_decision(
            7,
            value.decision.as_ref().unwrap(),
        ));
        let html = render_editor(unchanged);
        assert!(html.contains("No changes from decision wording v2."));
        assert!(!html.contains("wording-refinement-changes"));
        assert!(!html.contains("role=\"alert\""));
        assert!(!html.contains("role=\"status\""));
    }

    #[test]
    fn ai_source_line_appears_only_for_an_adopted_suggestion_and_changes_nothing_else() {
        let value = data();
        let base = RefinementBase::from_decision(7, value.decision.as_ref().unwrap());
        let manual = Refinement::adopt(base, fields("Suggested"));
        assert_eq!(manual.adopted_from, None);
        let plain = render_editor(manual.clone());
        assert!(!plain.contains("wording-refinement-ai-source"));
        assert!(!plain.contains("AI suggestion"));
        assert!(!plain.contains("AI generated"));
        let adopted = render_editor(Refinement {
            adopted_from: Some(3),
            ..manual
        });
        let line = "<p id=\"wording-refinement-ai-source\">Filled from AI suggestion 3 — AI generated (not agreement). Edit it and enter your own reason; you will be the author of the new wording version.</p>";
        assert_eq!(adopted.matches(line).count(), 1, "{adopted}");
        let at = adopted.find(line).unwrap();
        assert!(adopted.find("id=\"wording-refinement-heading\"").unwrap() < at);
        assert!(at < adopted.find("id=\"wording-refinement-base\"").unwrap());
        assert_eq!(adopted.replace(line, ""), plain);
    }

    #[test]
    fn pending_and_unknown_requests_lock_the_form_but_leave_recovery_outside() {
        for (pending, unknown) in [(false, false), (true, false), (false, true), (true, true)] {
            let value = data();
            let mut state = Refinement::start(RefinementBase::from_decision(
                value.topic_version,
                value.decision.as_ref().unwrap(),
            ));
            state.pending = pending;
            state.unknown = unknown;
            let html = render_editor(state);
            assert_eq!(html.contains("<fieldset disabled"), pending || unknown);
            assert_eq!(html.contains("wording-refinement-recovery"), unknown);
            if unknown {
                assert!(
                    html.find("</fieldset>").unwrap()
                        < html.find("wording-refinement-recovery").unwrap()
                );
                assert!(
                    html.find("</form>").unwrap()
                        < html.find("wording-refinement-recovery").unwrap()
                );
            }
        }
    }
}
