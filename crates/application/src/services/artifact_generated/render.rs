// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The pure PRD template: the same [`Collected`] inputs and bodies always give
//! the same UTF-8, LF-only text. No clock, id, hash-map iteration, generator
//! value or model is read here, and no id, handle or member name is written:
//! people appear only in lineage and are shown by their handle at read time.
//!
//! Each user text is written verbatim as a quote block (`> `) so no value can
//! forge a heading or a list item. A value that is empty or missing is written
//! as `Unconfirmed`; nothing is promoted to an agreement or a verification.
use super::context::{CitationItem, Collected, PointKind, PremiseItem};
use crate::{ContentRef, EpistemicState, ObjectionStatus, Uuid};
use std::collections::BTreeMap;

use super::super::workbench::state_label;

pub(super) const UNCONFIRMED: &str = "Unconfirmed";

/// The bodies a draft reads, by content reference.
#[derive(Debug, Default, Clone)]
pub(super) struct Bodies(BTreeMap<(Uuid, u64), String>);

impl Bodies {
    pub(super) fn insert(&mut self, reference: &ContentRef, body: String) {
        self.0
            .insert((reference.content_id, reference.version), body);
    }

    pub(super) fn contains(&self, reference: &ContentRef) -> bool {
        self.0
            .contains_key(&(reference.content_id, reference.version))
    }

    /// The body with line breaks normalized to LF and surrounding blank space
    /// removed.
    fn text(&self, reference: &ContentRef) -> Option<String> {
        self.0
            .get(&(reference.content_id, reference.version))
            .map(|body| {
                body.replace("\r\n", "\n")
                    .replace('\r', "\n")
                    .trim()
                    .to_owned()
            })
    }
}

/// A body the draft reads was not supplied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MissingBody;

fn quote(out: &mut String, indent: &str, text: &str) {
    if text.is_empty() {
        out.push_str(indent);
        out.push_str(UNCONFIRMED);
        out.push('\n');
        return;
    }
    for line in text.split('\n') {
        out.push_str(indent);
        if line.is_empty() {
            out.push_str(">\n");
        } else {
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
        }
    }
}

fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        UNCONFIRMED.to_owned()
    } else {
        line
    }
}

fn optional(
    out: &mut String,
    label: &str,
    reference: Option<&ContentRef>,
    bodies: &Bodies,
) -> Result<(), MissingBody> {
    let text = match reference {
        Some(reference) => bodies.text(reference).ok_or(MissingBody)?,
        None => String::new(),
    };
    if text.is_empty() {
        out.push_str(&format!("- {label}: {UNCONFIRMED}\n"));
    } else {
        out.push_str(&format!("- {label}:\n"));
        quote(out, "  ", &text);
    }
    Ok(())
}

fn condition_label(premise: &PremiseItem) -> &'static str {
    if premise.state == EpistemicState::Uncertainty {
        "Uncertainty"
    } else {
        "Condition"
    }
}

fn omission(out: &mut String, what: &str, count: u64) {
    if count == 0 {
        out.push_str(&format!(
            "- Partial perspectives omitted: {what} (count not known).\n"
        ));
    } else {
        out.push_str(&format!(
            "- Partial perspectives omitted: {what} ({count} not listed).\n"
        ));
    }
}

/// A client statement a claim cites: its number and the wording version the
/// claim named. The statement's words are never copied and the citation is
/// not a check.
fn cited(out: &mut String, indent: &str, items: &[CitationItem]) {
    for item in items {
        out.push_str(&format!(
            "{indent}- Cited client statement {}, wording v{} (cited by a claim; not verified)\n",
            item.number, item.version
        ));
    }
}

/// The PRD draft text of `input`.
pub(super) fn render_prd(input: &Collected, bodies: &Bodies) -> Result<String, MissingBody> {
    let official = &input.official;
    let mut out = String::new();
    out.push_str("# PRD draft\n\n");
    out.push_str(
        "Draft — not official content. Composed by a fixed template from the official \
         decision content and the inputs every topic member may see; generation is not \
         agreement or fact verification.\n\n",
    );

    out.push_str("## Official decision\n\n");
    out.push_str(&format!(
        "Official version {}, wording version {}, agreed at topic version {}.\n\n",
        official.official_version, official.wording_version, official.topic_version
    ));
    quote(
        &mut out,
        "",
        &bodies.text(&official.wording).ok_or(MissingBody)?,
    );
    out.push('\n');

    out.push_str("## Conditions and uncertainty\n\n");
    optional(
        &mut out,
        "Official conditions",
        official.conditions.as_ref(),
        bodies,
    )?;
    optional(
        &mut out,
        "Official uncertainty",
        official.uncertainty.as_ref(),
        bodies,
    )?;
    for premise in input
        .premises
        .iter()
        .filter(|premise| premise.is_condition())
    {
        out.push_str(&format!(
            "- {} [{}]:\n",
            condition_label(premise),
            state_label(premise.state)
        ));
        quote(
            &mut out,
            "  ",
            &bodies.text(&premise.body).ok_or(MissingBody)?,
        );
        if let Some(condition) = &premise.condition {
            out.push_str("  Stated condition:\n");
            quote(&mut out, "  ", &bodies.text(condition).ok_or(MissingBody)?);
        }
        cited(&mut out, "  ", &premise.condition_citations);
    }
    out.push('\n');

    out.push_str("## Premises and evidence\n\n");
    if input.invariants.is_empty() {
        out.push_str("- Invariants: none recorded for this topic.\n");
    }
    for invariant in &input.invariants {
        out.push_str(&format!(
            "- Invariant {} (version {}):\n",
            invariant.number, invariant.version
        ));
        quote(
            &mut out,
            "  ",
            &bodies.text(&invariant.statement).ok_or(MissingBody)?,
        );
    }
    if input.invariants_omitted > 0 {
        omission(&mut out, "invariants", input.invariants_omitted);
    }
    if input.premises.is_empty() {
        out.push_str(&format!("- Premises: {UNCONFIRMED}\n"));
    }
    for premise in &input.premises {
        let kind = if premise.depth == 0 {
            "Premise".to_owned()
        } else {
            format!("Dependency (depth {})", premise.depth)
        };
        out.push_str(&format!("- {kind} [{}]:\n", state_label(premise.state)));
        quote(
            &mut out,
            "  ",
            &bodies.text(&premise.body).ok_or(MissingBody)?,
        );
        if premise.evidence.is_empty() {
            out.push_str(&format!("  - Evidence: {UNCONFIRMED}\n"));
        }
        for evidence in &premise.evidence {
            let title = one_line(&bodies.text(&evidence.title).ok_or(MissingBody)?);
            out.push_str(&format!(
                "  - Evidence: {title} (version {})\n",
                evidence.version
            ));
        }
        cited(&mut out, "  ", &premise.citations);
    }
    if input.chain_truncated {
        omission(&mut out, "premise chain", 0);
    }
    if input.evidence_omitted > 0 {
        omission(&mut out, "premise evidence", input.evidence_omitted);
    }
    if input.citations_omitted > 0 {
        omission(
            &mut out,
            "client statement citations",
            input.citations_omitted,
        );
    }
    out.push('\n');

    out.push_str("## Open dissent and unresolved points\n\n");
    if input.points.is_empty() {
        out.push_str(
            "- No unresolved objection, dispute or conditional claim is recorded in the \
             shared topic input.\n",
        );
    }
    for point in &input.points {
        let body = bodies.text(&point.body).ok_or(MissingBody)?;
        match &point.kind {
            PointKind::Objection { status, .. } => {
                let status = match status {
                    ObjectionStatus::Reviewing => "Under review",
                    _ => "Unresolved",
                };
                out.push_str(&format!("- Objection [{status}] to the claim:\n"));
                quote(&mut out, "  ", &body);
            }
            PointKind::Conditional { state } => {
                out.push_str(&format!("- Conditional claim [{}]:\n", state_label(*state)));
                quote(&mut out, "  ", &body);
            }
            PointKind::Dispute { related_body, .. } => {
                out.push_str("- Dispute [Unresolved]:\n");
                quote(&mut out, "  ", &body);
                out.push_str("  Disputes:\n");
                quote(
                    &mut out,
                    "  ",
                    &bodies.text(related_body).ok_or(MissingBody)?,
                );
            }
        }
        cited(&mut out, "  ", &point.citations);
    }
    if input.points_omitted > 0 {
        omission(&mut out, "open points", input.points_omitted);
    }
    out.push('\n');

    out.push_str("## Unconfirmed\n\n");
    for item in ["Product requirements", "Scope", "Success measures"] {
        out.push_str(&format!("- {item}: {UNCONFIRMED}\n"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::context::{EvidenceItem, OfficialInput, PointItem};
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn reference(n: u128) -> ContentRef {
        ContentRef {
            content_id: id(n),
            version: 1,
        }
    }

    fn official() -> OfficialInput {
        OfficialInput {
            event_id: id(900),
            official_version: 2,
            wording_version: 3,
            topic_version: 14,
            wording: reference(1),
            conditions: Some(reference(2)),
            uncertainty: Some(reference(3)),
            agreements: vec![(id(80), id(81))],
            officialized_by: id(82),
        }
    }

    fn collected(official: OfficialInput) -> Collected {
        Collected {
            official,
            invariants: Vec::new(),
            invariants_omitted: 0,
            citations_omitted: 0,
            premises: Vec::new(),
            chain_truncated: false,
            evidence_omitted: 0,
            points: Vec::new(),
            points_omitted: 0,
            visible_materials: BTreeSet::new(),
            streams: BTreeMap::new(),
        }
    }

    fn premise(n: u128, depth: usize, state: EpistemicState) -> PremiseItem {
        PremiseItem {
            claim: id(n),
            depth,
            state,
            body: reference(n),
            condition: None,
            version: 1,
            event_id: id(n + 500),
            condition_event_id: None,
            evidence: Vec::new(),
            citations: Vec::new(),
            condition_citations: Vec::new(),
        }
    }

    fn bodies(entries: &[(u128, &str)]) -> Bodies {
        let mut bodies = Bodies::default();
        for (n, text) in entries {
            bodies.insert(&reference(*n), (*text).to_owned());
        }
        bodies
    }

    const HEADER: &str = "# PRD draft\n\nDraft — not official content. Composed by a fixed \
        template from the official decision content and the inputs every topic member may \
        see; generation is not agreement or fact verification.\n\n";
    const UNCONFIRMED_SECTION: &str = "## Unconfirmed\n\n- Product requirements: Unconfirmed\n\
        - Scope: Unconfirmed\n- Success measures: Unconfirmed\n";

    #[test]
    fn minimal_official_content_renders_the_golden_text() {
        let mut input = collected(official());
        input.official.conditions = None;
        input.official.uncertainty = None;
        let text = render_prd(&input, &bodies(&[(1, "Ship the export.")])).unwrap();
        let expected = format!(
            "{HEADER}## Official decision\n\n\
             Official version 2, wording version 3, agreed at topic version 14.\n\n\
             > Ship the export.\n\n\
             ## Conditions and uncertainty\n\n\
             - Official conditions: Unconfirmed\n\
             - Official uncertainty: Unconfirmed\n\n\
             ## Premises and evidence\n\n\
             - Invariants: none recorded for this topic.\n\
             - Premises: Unconfirmed\n\n\
             ## Open dissent and unresolved points\n\n\
             - No unresolved objection, dispute or conditional claim is recorded in the \
             shared topic input.\n\n\
             {UNCONFIRMED_SECTION}"
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn multiline_values_become_quote_blocks_with_lf_only() {
        let input = collected(official());
        let text = render_prd(
            &input,
            &bodies(&[
                (1, "  First line\r\n\r\n## Not a heading\rlast  "),
                (2, "Budget\nis fixed"),
                (3, "   "),
            ]),
        )
        .unwrap();
        assert!(!text.contains('\r'));
        assert!(text.contains("> First line\n>\n> ## Not a heading\n> last\n\n"));
        assert!(text.contains("- Official conditions:\n  > Budget\n  > is fixed\n"));
        // An empty body is an empty value, not an invented one.
        assert!(text.contains("- Official uncertainty: Unconfirmed\n"));
        assert_eq!(text.matches("\n## ").count(), 5);
    }

    #[test]
    fn two_premise_kinds_render_as_conditions_with_explicit_states() {
        let mut input = collected(official());
        let mut conditional = premise(10, 0, EpistemicState::ConditionalAssumption);
        conditional.condition = Some(reference(11));
        let if_premise = premise(12, 1, EpistemicState::IfPremise);
        let fact = premise(13, 0, EpistemicState::VerifiedFact);
        input.premises = vec![conditional, if_premise, fact];
        let text = render_prd(
            &input,
            &bodies(&[
                (1, "Decision"),
                (2, "Official condition"),
                (3, "Official doubt"),
                (10, "Users export weekly"),
                (11, "Only for paid plans"),
                (12, "Legal approves"),
                (13, "The API exists"),
            ]),
        )
        .unwrap();
        let expected = format!(
            "{HEADER}## Official decision\n\n\
             Official version 2, wording version 3, agreed at topic version 14.\n\n\
             > Decision\n\n\
             ## Conditions and uncertainty\n\n\
             - Official conditions:\n  > Official condition\n\
             - Official uncertainty:\n  > Official doubt\n\
             - Condition [Conditional assumption]:\n  > Users export weekly\n  Stated condition:\n  > Only for paid plans\n\
             - Condition [If premise]:\n  > Legal approves\n\n\
             ## Premises and evidence\n\n\
             - Invariants: none recorded for this topic.\n\
             - Premise [Conditional assumption]:\n  > Users export weekly\n  - Evidence: Unconfirmed\n\
             - Dependency (depth 1) [If premise]:\n  > Legal approves\n  - Evidence: Unconfirmed\n\
             - Premise [Verified fact]:\n  > The API exists\n  - Evidence: Unconfirmed\n\n\
             ## Open dissent and unresolved points\n\n\
             - No unresolved objection, dispute or conditional claim is recorded in the \
             shared topic input.\n\n\
             {UNCONFIRMED_SECTION}"
        );
        assert_eq!(text, expected);
    }

    #[test]
    fn uncertainty_premise_is_labelled_uncertainty() {
        let mut input = collected(official());
        input.premises = vec![premise(10, 0, EpistemicState::Uncertainty)];
        let text = render_prd(
            &input,
            &bodies(&[(1, "D"), (2, "C"), (3, "U"), (10, "Might change")]),
        )
        .unwrap();
        assert!(text.contains("- Uncertainty [Uncertainty]:\n  > Might change\n"));
    }

    #[test]
    fn unresolved_dissent_lists_every_kind_in_input_order() {
        let mut input = collected(official());
        let point = |n: u128, kind: PointKind| PointItem {
            kind,
            claim: id(n),
            body: reference(n),
            version: Some(1),
            event_id: id(n + 500),
            citations: Vec::new(),
        };
        input.points = vec![
            point(
                20,
                PointKind::Objection {
                    objection: id(21),
                    objector: id(22),
                    status: ObjectionStatus::Unresolved,
                },
            ),
            point(
                23,
                PointKind::Objection {
                    objection: id(24),
                    objector: id(22),
                    status: ObjectionStatus::Reviewing,
                },
            ),
            point(
                25,
                PointKind::Conditional {
                    state: EpistemicState::IfPremise,
                },
            ),
            point(
                26,
                PointKind::Dispute {
                    related: id(27),
                    related_body: reference(27),
                },
            ),
        ];
        let text = render_prd(
            &input,
            &bodies(&[
                (1, "D"),
                (2, "C"),
                (3, "U"),
                (20, "Claim A"),
                (23, "Claim B"),
                (25, "Claim C"),
                (26, "Claim D"),
                (27, "Claim E"),
            ]),
        )
        .unwrap();
        let section = text
            .split("## Open dissent and unresolved points\n\n")
            .nth(1)
            .unwrap()
            .split("\n\n## Unconfirmed")
            .next()
            .unwrap();
        assert_eq!(
            section,
            "- Objection [Unresolved] to the claim:\n  > Claim A\n\
             - Objection [Under review] to the claim:\n  > Claim B\n\
             - Conditional claim [If premise]:\n  > Claim C\n\
             - Dispute [Unresolved]:\n  > Claim D\n  Disputes:\n  > Claim E"
        );
        // Dissent is never written as agreement or verification.
        assert!(!text.contains("Agreed to"));
        assert!(!text.contains("Verified"));
    }

    #[test]
    fn multiple_evidence_keeps_citation_order_and_flattens_titles() {
        let mut input = collected(official());
        let mut claim = premise(10, 0, EpistemicState::VerifiedFact);
        claim.evidence = vec![
            EvidenceItem {
                material: id(30),
                version: 2,
                title: reference(31),
                event_id: id(530),
            },
            EvidenceItem {
                material: id(32),
                version: 1,
                title: reference(33),
                event_id: id(532),
            },
            EvidenceItem {
                material: id(34),
                version: 4,
                title: reference(35),
                event_id: id(534),
            },
        ];
        input.premises = vec![claim];
        let text = render_prd(
            &input,
            &bodies(&[
                (1, "D"),
                (2, "C"),
                (3, "U"),
                (10, "Claim"),
                (31, "Interview notes"),
                (33, "Survey\nresults"),
                (35, "  "),
            ]),
        )
        .unwrap();
        assert!(text.contains(
            "  - Evidence: Interview notes (version 2)\n\
             \x20 - Evidence: Survey results (version 1)\n\
             \x20 - Evidence: Unconfirmed (version 4)\n"
        ));
    }

    #[test]
    fn truncation_and_overflow_are_named_with_their_counts() {
        let mut input = collected(official());
        input.chain_truncated = true;
        input.points_omitted = 7;
        let text = render_prd(&input, &bodies(&[(1, "D"), (2, "C"), (3, "U")])).unwrap();
        assert!(text.contains(
            "- Premises: Unconfirmed\n\
             - Partial perspectives omitted: premise chain (count not known).\n"
        ));
        assert!(text.contains(
            "- No unresolved objection, dispute or conditional claim is recorded in the \
             shared topic input.\n\
             - Partial perspectives omitted: open points (7 not listed).\n"
        ));
        input.chain_truncated = false;
        input.evidence_omitted = 3;
        let text = render_prd(&input, &bodies(&[(1, "D"), (2, "C"), (3, "U")])).unwrap();
        assert!(text.contains("- Partial perspectives omitted: premise evidence (3 not listed).\n"));
        input.chain_truncated = true;
        let text = render_prd(&input, &bodies(&[(1, "D"), (2, "C"), (3, "U")])).unwrap();
        assert!(text.contains(
            "- Partial perspectives omitted: premise chain (count not known).\n\
             - Partial perspectives omitted: premise evidence (3 not listed).\n"
        ));
    }

    #[test]
    fn rendering_is_deterministic_and_never_writes_ids() {
        let mut input = collected(official());
        input.premises = vec![premise(10, 0, EpistemicState::VerifiedFact)];
        let supplied = bodies(&[(1, "D"), (2, "C"), (3, "U"), (10, "Claim")]);
        let first = render_prd(&input, &supplied).unwrap();
        assert_eq!(first, render_prd(&input, &supplied).unwrap());
        assert!(!first.contains(&id(900).to_string()));
        assert!(!first.contains(&id(1).to_string()));
        assert_eq!(
            render_prd(&input, &bodies(&[(1, "D")])),
            Err(MissingBody),
            "a missing body is never replaced by an invented one"
        );
    }

    #[test]
    fn invariants_and_cited_statement_numbers_render_without_any_statement_text() {
        use super::super::context::InvariantItem;
        let mut input = collected(official());
        input.invariants = vec![
            InvariantItem {
                number: 1,
                invariant: id(30),
                version: 2,
                statement: reference(31),
                event_id: id(32),
            },
            InvariantItem {
                number: 2,
                invariant: id(33),
                version: 1,
                statement: reference(34),
                event_id: id(35),
            },
        ];
        input.invariants_omitted = 4;
        input.citations_omitted = 5;
        let mut cited = premise(10, 0, EpistemicState::ConditionalAssumption);
        cited.condition = Some(reference(11));
        let item = CitationItem {
            claim: id(10),
            statement: id(60),
            number: 3,
            version: 2,
            event_id: id(61),
        };
        cited.citations = vec![item.clone()];
        cited.condition_citations = vec![item];
        input.premises = vec![cited];
        let text = render_prd(
            &input,
            &bodies(&[
                (1, "D"),
                (2, "C"),
                (3, "U"),
                (10, "Users export weekly"),
                (11, "Only for paid plans"),
                (31, "Keep a rollback path"),
                (34, "Spend at most the budget"),
            ]),
        )
        .unwrap();
        let cite = "  - Cited client statement 3, wording v2 (cited by a claim; not verified)\n";
        assert!(text.contains(&format!(
            "  Stated condition:\n  > Only for paid plans\n{cite}"
        )));
        assert!(text.contains(&format!(
            "## Premises and evidence\n\n\
             - Invariant 1 (version 2):\n  > Keep a rollback path\n\
             - Invariant 2 (version 1):\n  > Spend at most the budget\n\
             - Partial perspectives omitted: invariants (4 not listed).\n\
             - Premise [Conditional assumption]:\n  > Users export weekly\n  - Evidence: Unconfirmed\n{cite}\
             - Partial perspectives omitted: client statement citations (5 not listed).\n"
        )));
        assert!(!text.contains("Invariants: none recorded"));
    }
}
