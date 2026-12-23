//! The "Relate claims" form of the evidence screen (S-02) on the shared form
//! behaviour: both claims and the kind chosen explicitly, every problem at
//! once in field order, a claim related to itself refused before any request.
//! A relation that already exists is the server's to say, tied to the second
//! claim through the one `workbench::field_key` table.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{TopicWorkbenchWire, WorkbenchActionWire, WorkbenchCommandWire};

use crate::controls::SelectControl;
use crate::form::{
    use_form, workbench_request, FormDisclosure, FormShell, FormSpec, FormStatus, Issue, Issues,
};
use crate::i18n::{use_text, Msg};
use crate::refusal::Rejection;
use crate::topic_frame::TopicFrameState;
use crate::workbench::server_field_name;

/// The fields of the form; the declaration order is the screen order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RelateField {
    From,
    Kind,
    To,
}

impl RelateField {
    fn slug(self) -> &'static str {
        match self {
            RelateField::From => "from",
            RelateField::Kind => "kind",
            RelateField::To => "to",
        }
    }

    fn from_server_name(name: &str) -> Option<Self> {
        match name {
            crate::machine_text::RELATION_KIND => Some(RelateField::Kind),
            crate::machine_text::TO_CLAIM => Some(RelateField::To),
            _ => None,
        }
    }
}

/// What has been chosen: the two claims by id and the kind by its server
/// token; nothing is chosen for the member.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RelateDraft {
    pub(crate) from: String,
    pub(crate) kind: String,
    pub(crate) to: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RelateEdit {
    From(String),
    Kind(String),
    To(String),
}

/// A claim the draft names, when it names one.
fn chosen_claim(text: &str) -> Option<Uuid> {
    Uuid::parse_str(text).ok()
}

/// The pseudonym of a claim given by its id, never the id itself.
fn claim_pseudonym(id: &str) -> String {
    crate::form::record_anchor_of("claim", id)
}

/// The values the options of the claims the form offers as `(id, body)`
/// carry, in the order offered: the claims' pseudonyms, told apart when two
/// claims share one (see [`crate::form::distinct_values`]).
fn claim_values(offered: &[(String, String)]) -> Vec<String> {
    crate::form::distinct_values(offered.iter().map(|(id, _)| claim_pseudonym(id)).collect())
}

/// What the option of the claim the draft names carries (nothing for no
/// claim). A claim the form no longer offers (it is gone) has no option: its
/// pseudonym, unless another offered claim carries that value, then nothing.
fn shown_claim(offered: &[(String, String)], id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    let values = claim_values(offered);
    if let Some(at) = offered.iter().position(|(offered_id, _)| offered_id == id) {
        return values[at].clone();
    }
    let gone = claim_pseudonym(id);
    if values.contains(&gone) {
        String::new()
    } else {
        gone
    }
}

/// The claim the option carrying `shown` stands for, among the claims the
/// form offers as `(id, body)`; a value it does not offer is no choice.
fn offered_claim(offered: &[(String, String)], shown: &str) -> String {
    claim_values(offered)
        .iter()
        .position(|value| value == shown)
        .map(|at| offered[at].0.clone())
        .unwrap_or_default()
}

fn known_kind(kind: &str) -> bool {
    kind == crate::machine_text::RELATION_DEPENDS_ON
        || kind == crate::machine_text::RELATION_DISPUTES
}

/// Every problem the input alone decides, in the server's rules and sentences
/// (`domain` claim `decide_relate`), all of them, none of them stopping the
/// others. A duplicate relation needs the record and is the server's.
pub(crate) fn relate_validate(draft: &RelateDraft) -> Issues<RelateField> {
    let mut issues = Vec::new();
    let mut add = |field, message| issues.push(Issue { field, message });
    let (from, to) = (chosen_claim(&draft.from), chosen_claim(&draft.to));
    if from.is_none() {
        add(RelateField::From, Msg::ClaimChoiceRequired);
    }
    if !known_kind(&draft.kind) {
        add(RelateField::Kind, Msg::RelationKindRequired);
    }
    match (from, to) {
        (_, None) => add(RelateField::To, Msg::ClaimChoiceRequired),
        (Some(from), Some(to)) if from == to => add(RelateField::To, Msg::SelfRelation),
        _ => {}
    }
    Issues::new(issues)
}

/// The request of a draft that passed [`relate_validate`].
pub(crate) fn relate_action(draft: &RelateDraft) -> WorkbenchActionWire {
    WorkbenchActionWire::RelateClaim {
        claim_id: chosen_claim(&draft.from).unwrap_or_default(),
        related_claim_id: chosen_claim(&draft.to).unwrap_or_default(),
        kind: draft.kind.clone(),
    }
}

/// Nothing is read to start from, so a draft is always the member's own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RelateSpec;

impl FormSpec for RelateSpec {
    type Draft = RelateDraft;
    type Field = RelateField;
    type Edit = RelateEdit;
    type Ctx = ();
    type Request = WorkbenchCommandWire;
    const FOLLOWS_READ: bool = false;

    fn initial(_: &()) -> RelateDraft {
        RelateDraft::default()
    }

    fn apply(draft: &mut RelateDraft, edit: RelateEdit) -> RelateField {
        match edit {
            RelateEdit::From(text) => {
                draft.from = text;
                RelateField::From
            }
            RelateEdit::Kind(text) => {
                draft.kind = text;
                RelateField::Kind
            }
            RelateEdit::To(text) => {
                draft.to = text;
                RelateField::To
            }
        }
    }

    fn validate(draft: &RelateDraft) -> Issues<RelateField> {
        relate_validate(draft)
    }

    /// Choosing either claim decides whether the pair relates a claim to
    /// itself.
    fn revalidates(field: RelateField) -> bool {
        field != RelateField::Kind
    }

    fn request(topic_id: Uuid, draft: &RelateDraft) -> WorkbenchCommandWire {
        workbench_request(topic_id, relate_action(draft))
    }

    fn field_id(field: RelateField, base: &str) -> String {
        format!("{base}-{}", field.slug())
    }

    fn server_field(refusal: Rejection) -> Option<RelateField> {
        server_field_name(refusal, |name| {
            RelateField::from_server_name(name).is_some()
        })
        .and_then(RelateField::from_server_name)
    }
}

/// The form as drawn: the first claim, how it relates, and the second claim.
#[component]
pub(crate) fn RelateClaimsFormView(
    base: String,
    draft: RelateDraft,
    issues: Issues<RelateField>,
    status: Option<FormStatus>,
    busy: bool,
    /// Every claim of the topic as `(id, body)`.
    claims: Vec<(String, String)>,
    #[props(default)] onedit: EventHandler<RelateEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let error = |field: RelateField| {
        issues
            .message_of(field)
            .map(|message| t.get(message.clone()).into_owned())
    };
    let id = |field: RelateField| RelateSpec::field_id(field, &base);
    // The page names a claim by its pseudonym; the draft keeps the id.
    let claim_options: Vec<(String, String)> = claim_values(&claims)
        .into_iter()
        .zip(&claims)
        .map(|(value, (_, body))| (value, body.clone()))
        .collect();
    let (offered_from, offered_to) = (claims.clone(), claims);
    let kinds = [
        (
            crate::machine_text::RELATION_DEPENDS_ON,
            Msg::RelationDependsOn,
        ),
        (
            crate::machine_text::RELATION_DISPUTES,
            Msg::RelationDisputes,
        ),
    ]
    .map(|(token, label)| (token.to_owned(), t.get(label).into_owned()))
    .to_vec();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::RelateClaimsFormName).into_owned(),
            submit: t.get(Msg::RelateClaimsSubmit).into_owned(),
            working: t.get(Msg::FormSubmitting).into_owned(),
            busy,
            status,
            onsubmit,
            p { class: "type-meta", "{t.get(Msg::ContributionAudienceNote)}" }
            SelectControl {
                id: id(RelateField::From),
                label: t.get(Msg::FromClaimLabel).into_owned(),
                options: claim_options.clone(),
                value: shown_claim(&offered_from, &draft.from),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error(RelateField::From),
                onchange: move |event: FormEvent| {
                    onedit.call(RelateEdit::From(offered_claim(&offered_from, &event.value())));
                },
            }
            SelectControl {
                id: id(RelateField::Kind),
                label: t.get(Msg::RelationKindLabel).into_owned(),
                options: kinds,
                value: draft.kind.clone(),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error(RelateField::Kind),
                onchange: move |event: FormEvent| onedit.call(RelateEdit::Kind(event.value())),
            }
            SelectControl {
                id: id(RelateField::To),
                label: t.get(Msg::ToClaimLabel).into_owned(),
                options: claim_options,
                value: shown_claim(&offered_to, &draft.to),
                placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                error: error(RelateField::To),
                onchange: move |event: FormEvent| {
                    onedit.call(RelateEdit::To(offered_claim(&offered_to, &event.value())));
                },
            }
            p { class: "type-meta", "{t.get(Msg::RelationDirectionHelp)}" }
        }
    }
}

/// The "Relate two claims" form on the frame's state.
#[component]
pub(crate) fn RelateClaimsForm(data: Rc<TopicWorkbenchWire>, reload_generation: u64) -> Element {
    let frame = use_context::<TopicFrameState>();
    let base = "relate-claims".to_owned();
    let form = use_form(
        frame.workbench_forms.relate,
        Uuid::nil(),
        data.topic_id,
        base.clone(),
        reload_generation,
    );
    let (draft, issues, status, busy) = form.shown(&());
    let claims: Vec<(String, String)> = data
        .claims
        .iter()
        .map(|claim| (claim.claim_id.to_string(), claim.body.clone()))
        .collect();
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form.clone());
    rsx! {
        FormDisclosure {
            base: base.clone(),
            label: Msg::RelateClaimsOpen,
            outcome: Msg::OutcomeRelationRecorded,
            offered: true,
            on_demand,
            data: data.clone(),
            RelateClaimsFormView {
                base,
                draft,
                issues,
                status,
                busy,
                claims,
                onedit: move |edit| editing.edit(&(), edit),
                onsubmit: move |_| submitting.submit(&()),
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests {
    use super::*;
    use crate::form::tests::fixtures;
    use crate::form::{FormModel, Submission};

    fn id(n: u128) -> String {
        Uuid::from_u128(n).to_string()
    }

    fn draft(from: u128, kind: &str, to: u128) -> RelateDraft {
        RelateDraft {
            from: id(from),
            kind: kind.into(),
            to: id(to),
        }
    }

    fn fields(issues: &Issues<RelateField>) -> Vec<RelateField> {
        [RelateField::From, RelateField::Kind, RelateField::To]
            .into_iter()
            .filter(|field| issues.message_of(*field).is_some())
            .collect()
    }

    #[test]
    fn relation_validation_reports_choices_and_self_relation() {
        // Nothing chosen: all three, in screen order, with the server's sentences.
        let issues = relate_validate(&RelateDraft::default());
        assert_eq!(
            fields(&issues),
            [RelateField::From, RelateField::Kind, RelateField::To]
        );
        assert_eq!(
            issues.message_of(RelateField::From),
            Some(&Msg::ClaimChoiceRequired)
        );
        assert_eq!(
            issues.message_of(RelateField::Kind),
            Some(&Msg::RelationKindRequired)
        );
        assert_eq!(
            issues.first().map(|issue| issue.field),
            Some(RelateField::From)
        );

        // The same claim on both sides: refused, on the second.
        let same = relate_validate(&draft(1, crate::machine_text::RELATION_DISPUTES, 1));
        assert_eq!(fields(&same), [RelateField::To]);
        assert_eq!(same.message_of(RelateField::To), Some(&Msg::SelfRelation));

        // Positive control: two different claims and a kind are fine, both kinds.
        for kind in [
            crate::machine_text::RELATION_DEPENDS_ON,
            crate::machine_text::RELATION_DISPUTES,
        ] {
            assert!(relate_validate(&draft(1, kind, 2)).is_empty(), "{kind}");
        }
        // An unknown kind is no choice.
        assert_eq!(
            fields(&relate_validate(&draft(1, "Supports", 2))),
            [RelateField::Kind]
        );
        // One claim missing is that claim's problem only (never a self relation).
        assert_eq!(
            fields(&relate_validate(&RelateDraft {
                from: id(1),
                kind: crate::machine_text::RELATION_DISPUTES.into(),
                to: String::new(),
            })),
            [RelateField::To]
        );
    }

    #[test]
    fn choosing_another_claim_clears_the_self_relation_and_the_count_follows() {
        let mut model = FormModel::<RelateSpec> {
            draft: draft(1, crate::machine_text::RELATION_DISPUTES, 1),
            ..FormModel::default()
        };
        assert_eq!(
            model.submit(Uuid::from_u128(9)),
            Submission::Invalid(RelateField::To)
        );
        assert_eq!(model.status, Some(FormStatus::Invalid(1)));
        model.edit(RelateEdit::From(id(2)));
        assert!(model.issues.is_empty());
        assert_eq!(model.status, None, "no summary once nothing is left");

        // A problem that still applies stays when another field changes.
        let mut model = FormModel::<RelateSpec>::default();
        model.submit(Uuid::from_u128(9));
        assert_eq!(model.status, Some(FormStatus::Invalid(3)));
        model.edit(RelateEdit::Kind(
            crate::machine_text::RELATION_DEPENDS_ON.into(),
        ));
        assert_eq!(fields(&model.issues), [RelateField::From, RelateField::To]);
        assert_eq!(model.status, Some(FormStatus::Invalid(2)));
    }

    #[test]
    fn the_request_names_both_claims_and_the_kind() {
        let WorkbenchActionWire::RelateClaim {
            claim_id,
            related_claim_id,
            kind,
        } = relate_action(&draft(1, crate::machine_text::RELATION_DEPENDS_ON, 2))
        else {
            panic!("a relate request");
        };
        assert_eq!(claim_id, Uuid::from_u128(1));
        assert_eq!(related_claim_id, Uuid::from_u128(2));
        assert_eq!(kind, "Depends on");
    }

    #[derive(Clone, PartialEq)]
    struct Shown {
        draft: RelateDraft,
        issues: Vec<Issue<RelateField>>,
        status: Option<FormStatus>,
    }

    #[component]
    fn Harness(shown: Shown) -> Element {
        let claims = (1..=2)
            .map(|n| {
                let claim = fixtures::claim(n, 1);
                (claim.claim_id.to_string(), claim.body)
            })
            .collect();
        rsx! {
            RelateClaimsFormView {
                base: "relate-claims".to_owned(),
                draft: shown.draft,
                issues: Issues::new(shown.issues),
                status: shown.status,
                busy: false,
                claims,
            }
        }
    }

    fn render(shown: Shown) -> String {
        let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn offered(ids: &[u128]) -> Vec<(String, String)> {
        ids.iter().map(|n| (id(*n), format!("Claim {n}"))).collect()
    }

    #[test]
    fn a_claim_choice_shows_a_pseudonym_and_round_trips_through_the_offered_claims() {
        let offered = offered(&[1, 2, 3]);
        assert_eq!(shown_claim(&offered, &id(2)), "claim-000000000002");
        assert_eq!(shown_claim(&offered, ""), "");
        for (claim, _) in &offered {
            let shown = shown_claim(&offered, claim);
            assert!(!shown.contains(claim.as_str()), "{shown}");
            assert_eq!(offered_claim(&offered, &shown), *claim);
        }
        // The command carries the id the draft kept.
        let chosen = RelateDraft {
            from: offered_claim(&offered, "claim-000000000001"),
            kind: crate::machine_text::RELATION_DISPUTES.into(),
            to: offered_claim(&offered, "claim-000000000003"),
        };
        assert_eq!(
            relate_action(&chosen),
            WorkbenchActionWire::RelateClaim {
                claim_id: Uuid::from_u128(1),
                related_claim_id: Uuid::from_u128(3),
                kind: crate::machine_text::RELATION_DISPUTES.into(),
            }
        );
        // A value the form did not offer (the placeholder, an id, another
        // claim) is no choice.
        for unoffered in ["", id(1).as_str(), "claim-000000000009"] {
            assert_eq!(offered_claim(&offered, unoffered), "", "{unoffered}");
        }
    }

    /// Two claims whose ids end in the same 12 hex digits.
    fn colliding() -> (u128, u128) {
        ((1_u128 << 100) | 5, (2_u128 << 100) | 5)
    }

    #[test]
    fn two_claims_sharing_a_tail_are_offered_under_distinct_values_that_name_their_own_claim() {
        let (first, second) = colliding();
        let offered = offered(&[first, second, 7]);
        let values = claim_values(&offered);
        assert_eq!(
            values,
            [
                "claim-000000000005",
                "claim-000000000005-2",
                "claim-000000000007"
            ]
        );
        // Choosing either option names the claim it was offered for: the
        // command never carries the other one.
        for (value, (claim, _)) in values.iter().zip(&offered) {
            assert_eq!(&offered_claim(&offered, value), claim);
            assert_eq!(&shown_claim(&offered, claim), value);
            assert!(!value.contains(claim.as_str()));
        }
        let chosen = RelateDraft {
            from: offered_claim(&offered, &values[1]),
            kind: crate::machine_text::RELATION_DEPENDS_ON.into(),
            to: offered_claim(&offered, &values[2]),
        };
        assert_eq!(
            relate_action(&chosen),
            WorkbenchActionWire::RelateClaim {
                claim_id: Uuid::from_u128(second),
                related_claim_id: Uuid::from_u128(7),
                kind: crate::machine_text::RELATION_DEPENDS_ON.into(),
            }
        );
    }

    #[test]
    fn a_selection_follows_its_claim_when_the_offered_claims_are_reordered_or_one_is_gone() {
        let (first, second) = colliding();
        let before = offered(&[first, second]);
        let draft = id(second);
        // The draft keeps the claim, whatever order the form offers them in.
        let reordered = offered(&[second, first]);
        assert_eq!(
            offered_claim(&reordered, &shown_claim(&reordered, &draft)),
            draft
        );
        assert_ne!(
            shown_claim(&before, &draft),
            shown_claim(&reordered, &draft),
            "the values are the offered list's own"
        );
        // The claim is gone: no option stands for the draft (the other
        // claim's value is never shown for it), as before.
        let gone = offered(&[first]);
        assert_eq!(shown_claim(&gone, &draft), "");
        assert_eq!(offered_claim(&gone, &shown_claim(&before, &draft)), "");
        let elsewhere = offered(&[1, 2]);
        assert_eq!(shown_claim(&elsewhere, &id(second)), "claim-000000000005");
    }

    #[test]
    fn the_relation_form_offers_both_claims_the_kind_and_the_direction() {
        let html = render(Shown {
            draft: RelateDraft::default(),
            issues: vec![],
            status: None,
        });
        // Nothing is chosen for the member: three placeholders, all selected.
        assert_eq!(html.matches("Choose explicitly").count(), 3, "{html}");
        assert_eq!(html.matches(" selected").count(), 3, "{html}");
        // A claim is offered by its pseudonym, never by its id.
        assert!(
            html.contains(&format!(
                "<option value=\"{}\">Claim 1</option>",
                crate::form::record_anchor("claim", &Uuid::from_u128(1))
            )),
            "{html}"
        );
        assert!(!html.contains(&id(1)) && !html.contains(&id(2)), "{html}");
        assert!(
            html.contains("<option value=\"Depends on\">Depends on</option>"),
            "{html}"
        );
        assert!(
            html.contains("<option value=\"Disputes\">Disputes</option>"),
            "{html}"
        );
        let at = |text: &str| html.find(text).unwrap_or_else(|| panic!("{text}: {html}"));
        assert!(
            at("id=\"relate-claims-from\"") < at("id=\"relate-claims-kind\"")
                && at("id=\"relate-claims-kind\"") < at("id=\"relate-claims-to\""),
            "{html}"
        );
        assert!(
            html.contains("Direction: From claim depends on or disputes To claim. All disputes remain unresolved."),
            "{html}"
        );
        assert!(html.contains(">Relate claims</button>"), "{html}");
        assert!(
            !html.contains("aria-invalid") && !html.contains("role=\"alert\""),
            "{html}"
        );
    }

    #[test]
    fn the_relation_form_renders_errors_linked_to_their_controls() {
        let html = render(Shown {
            draft: RelateDraft::default(),
            issues: vec![
                Issue {
                    field: RelateField::From,
                    message: Msg::ClaimChoiceRequired,
                },
                Issue {
                    field: RelateField::Kind,
                    message: Msg::RelationKindRequired,
                },
                Issue {
                    field: RelateField::To,
                    message: Msg::ClaimChoiceRequired,
                },
            ],
            status: Some(FormStatus::Invalid(3)),
        });
        let form = &html[html.find("<form").expect("form")..];
        let form = &form[..form.find('>').expect("form end")];
        assert!(form.contains("novalidate"), "{html}");
        assert!(
            form.contains("aria-describedby=\"relate-claims-status\""),
            "{html}"
        );
        for (slug, sentence) in [
            ("from", "Choose a claim."),
            ("kind", "Choose a relation kind"),
            ("to", "Choose a claim."),
        ] {
            let control = &html[html
                .find(&format!("<select id=\"relate-claims-{slug}\""))
                .expect("select")..];
            let control = &control[..control.find('>').expect("select end")];
            assert!(control.contains("aria-invalid=\"true\""), "{control}");
            assert!(
                html.contains(&format!(
                    "<p id=\"relate-claims-{slug}-error\" class=\"input-control__error\">{sentence}</p>"
                )),
                "{html}"
            );
        }
        assert!(
            html.contains("<span>Not submitted: 3 fields need attention.</span>"),
            "{html}"
        );
    }

    /// Whether the refusal of `code` shows on the rendered form, on its
    /// field's control, as the catalog words it.
    pub(crate) fn server_code_is_linked(code: ideapot_wire::MessageCodeWire) -> bool {
        let refusal = crate::test_support::refusal(code);
        let Some(field) = RelateSpec::server_field(refusal) else {
            return false;
        };
        let html = render(Shown {
            draft: draft(1, crate::machine_text::RELATION_DISPUTES, 2),
            issues: vec![Issue {
                field,
                message: Msg::Refused(refusal),
            }],
            status: Some(FormStatus::Rejected(refusal)),
        });
        let control_id = RelateSpec::field_id(field, "relate-claims");
        let Some(at) = html.find(&format!(" id=\"{control_id}\"")) else {
            return false;
        };
        let open = html[..at].rfind('<').unwrap_or(0);
        let tag = &html[open..at + html[at..].find('>').unwrap_or(0)];
        let message = crate::test_support::said(code);
        tag.contains("aria-invalid=\"true\"")
            && tag.contains(&format!("{control_id}-error"))
            && html.contains(&format!(
                "<p id=\"{control_id}-error\" class=\"input-control__error\">{message}</p>"
            ))
    }

    #[test]
    fn every_mapped_relation_refusal_is_linked_on_the_rendered_form() {
        use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};
        let mut checked = 0;
        for code in C::SAMPLES.iter().copied().chain([C::Choose {
            field: F::RelationKind,
        }]) {
            if RelateSpec::server_field(crate::test_support::refusal(code)).is_some() {
                assert!(server_code_is_linked(code), "{code:?}");
                checked += 1;
            }
        }
        // The kind, the self relation and the duplicate.
        assert_eq!(checked, 3);
        assert_eq!(
            RelateSpec::server_field(crate::test_support::refusal(C::ClaimRelationExists)),
            Some(RelateField::To)
        );
        assert!(!server_code_is_linked(C::Required { field: F::Purpose }));
    }
}
