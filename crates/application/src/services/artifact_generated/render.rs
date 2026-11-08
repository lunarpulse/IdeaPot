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
use super::read::section_heading;
use crate::{ContentRef, DraftSection, EpistemicState, ObjectionStatus, Uuid, DRAFT_SECTIONS};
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

/// The fixed text every PRD draft opens with, before its first section.
pub(super) const PREAMBLE: &str = "# PRD draft\n\nDraft — not official content. Composed by a \
     fixed template from the official decision content and the inputs every topic member \
     may see; generation is not agreement or fact verification.\n\n";

/// The text of one section, from its `## ` heading through its last line
/// (and the blank line that separates it from the next section, except for
/// the last section). User text is always written as a quote block or a list
/// continuation, so no line of a section but its own heading starts with
/// `## `: a section ends exactly where the next heading starts.
pub(super) fn render_section(
    section: DraftSection,
    input: &Collected,
    bodies: &Bodies,
) -> Result<String, MissingBody> {
    let mut out = String::new();
    match section {
        DraftSection::OfficialDecision => official_decision(&mut out, input, bodies)?,
        DraftSection::ConditionsAndUncertainty => conditions(&mut out, input, bodies)?,
        DraftSection::PremisesAndEvidence => premises(&mut out, input, bodies)?,
        DraftSection::OpenDissent => open_dissent(&mut out, input, bodies)?,
        DraftSection::Unconfirmed => unconfirmed(&mut out),
    }
    Ok(out)
}

/// The PRD draft text of `input`: the preamble and every section.
pub(super) fn render_prd(input: &Collected, bodies: &Bodies) -> Result<String, MissingBody> {
    let mut out = String::from(PREAMBLE);
    for section in DRAFT_SECTIONS {
        out.push_str(&render_section(section, input, bodies)?);
    }
    Ok(out)
}

/// A rendered PRD split at its fixed template boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SplitPrd<'a> {
    /// The text of each section in template order, heading included.
    pub(super) sections: [&'a str; 5],
}

/// The body does not have the fixed template's exact boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BadBoundaries;

/// Splits a stored PRD body at the fixed template's boundaries. The preamble
/// must be the template's exactly and the five `## ` headings must each
/// occur once, in order, at the start of a line, with no other line starting
/// with `## `; anything else (a missing, repeated or reordered section, a
/// different preamble) is refused rather than guessed at.
pub(super) fn split_prd(body: &str) -> Result<SplitPrd<'_>, BadBoundaries> {
    let rest = body.strip_prefix(PREAMBLE).ok_or(BadBoundaries)?;
    let mut starts = Vec::new();
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.starts_with("## ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    if starts.len() != DRAFT_SECTIONS.len() || starts.first() != Some(&0) {
        return Err(BadBoundaries);
    }
    let mut sections = [""; 5];
    for (index, section) in DRAFT_SECTIONS.iter().enumerate() {
        let from = starts[index];
        let to = starts.get(index + 1).copied().unwrap_or(rest.len());
        let text = &rest[from..to];
        let expected = format!("## {}\n\n", section_heading(*section));
        if !text.starts_with(&expected) {
            return Err(BadBoundaries);
        }
        sections[index] = text;
    }
    Ok(SplitPrd { sections })
}

fn official_decision(
    out: &mut String,
    input: &Collected,
    bodies: &Bodies,
) -> Result<(), MissingBody> {
    let official = &input.official;
    out.push_str("## Official decision\n\n");
    out.push_str(&format!(
        "Official version {}, wording version {}, agreed at topic version {}.\n\n",
        official.official_version, official.wording_version, official.topic_version
    ));
    quote(out, "", &bodies.text(&official.wording).ok_or(MissingBody)?);
    out.push('\n');
    Ok(())
}

fn conditions(out: &mut String, input: &Collected, bodies: &Bodies) -> Result<(), MissingBody> {
    let official = &input.official;
    out.push_str("## Conditions and uncertainty\n\n");
    optional(
        out,
        "Official conditions",
        official.conditions.as_ref(),
        bodies,
    )?;
    optional(
        out,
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
        quote(out, "  ", &bodies.text(&premise.body).ok_or(MissingBody)?);
        if let Some(condition) = &premise.condition {
            out.push_str("  Stated condition:\n");
            quote(out, "  ", &bodies.text(condition).ok_or(MissingBody)?);
        }
        cited(out, "  ", &premise.condition_citations);
    }
    out.push('\n');
    Ok(())
}

fn premises(out: &mut String, input: &Collected, bodies: &Bodies) -> Result<(), MissingBody> {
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
            out,
            "  ",
            &bodies.text(&invariant.statement).ok_or(MissingBody)?,
        );
    }
    if input.invariants_omitted > 0 {
        omission(out, "invariants", input.invariants_omitted);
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
        quote(out, "  ", &bodies.text(&premise.body).ok_or(MissingBody)?);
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
        cited(out, "  ", &premise.citations);
    }
    if input.chain_truncated {
        omission(out, "premise chain", 0);
    }
    if input.evidence_omitted > 0 {
        omission(out, "premise evidence", input.evidence_omitted);
    }
    if input.citations_omitted > 0 {
        omission(out, "client statement citations", input.citations_omitted);
    }
    out.push('\n');
    Ok(())
}

fn open_dissent(out: &mut String, input: &Collected, bodies: &Bodies) -> Result<(), MissingBody> {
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
                quote(out, "  ", &body);
            }
            PointKind::Conditional { state } => {
                out.push_str(&format!("- Conditional claim [{}]:\n", state_label(*state)));
                quote(out, "  ", &body);
            }
            PointKind::Dispute { related_body, .. } => {
                out.push_str("- Dispute [Unresolved]:\n");
                quote(out, "  ", &body);
                out.push_str("  Disputes:\n");
                quote(out, "  ", &bodies.text(related_body).ok_or(MissingBody)?);
            }
        }
        cited(out, "  ", &point.citations);
    }
    if input.points_omitted > 0 {
        omission(out, "open points", input.points_omitted);
    }
    out.push('\n');
    Ok(())
}

fn unconfirmed(out: &mut String) {
    out.push_str("## Unconfirmed\n\n");
    for item in ["Product requirements", "Scope", "Success measures"] {
        out.push_str(&format!("- {item}: {UNCONFIRMED}\n"));
    }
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

    #[test]
    fn a_rendered_body_splits_at_its_fixed_boundaries_and_rejoins_byte_for_byte() {
        let mut input = collected(official());
        input
            .premises
            .push(premise(10, 0, EpistemicState::ConditionalAssumption));
        let text = render_prd(
            &input,
            &bodies(&[
                (1, "Ship\n## Official decision\n# PRD draft"),
                (2, "Budget\r\n## Premises and evidence"),
                (3, "  "),
                (10, "## Unconfirmed\n\n## Scope"),
            ]),
        )
        .unwrap();
        let split = split_prd(&text).expect("the template's own boundaries");
        assert_eq!(
            format!("{PREAMBLE}{}", split.sections.concat()),
            text,
            "the parts are exact byte ranges"
        );
        for (section, slice) in DRAFT_SECTIONS.iter().zip(split.sections) {
            assert!(slice.starts_with(&format!("## {}\n\n", section_heading(*section))));
            assert_eq!(
                render_section(
                    *section,
                    &input,
                    &bodies(&[
                        (1, "Ship\n## Official decision\n# PRD draft"),
                        (2, "Budget\r\n## Premises and evidence"),
                        (3, "  "),
                        (10, "## Unconfirmed\n\n## Scope"),
                    ])
                )
                .unwrap(),
                slice
            );
        }
        // Quoted user text that looks like a heading is not a boundary.
        assert!(split.sections[0].contains("> ## Official decision\n"));
        assert!(split.sections[1].contains("  > ## Premises and evidence\n"));
        assert!(split.sections[2].contains("  > ## Unconfirmed\n"));
        assert!(split.sections[4].ends_with("- Success measures: Unconfirmed\n"));
        assert!(!split.sections[3].ends_with("\n\n\n"));
    }

    #[test]
    fn a_body_without_the_exact_template_boundaries_is_refused_not_guessed() {
        let input = collected(official());
        let text = render_prd(&input, &bodies(&[(1, "Ship"), (2, "x"), (3, "y")])).unwrap();
        assert!(split_prd(&text).is_ok());
        // A different preamble, a missing, repeated, reordered or extra
        // section, and text before the first heading.
        assert_eq!(
            split_prd(&text.replacen("# PRD draft", "# PRD", 1)),
            Err(BadBoundaries)
        );
        assert_eq!(split_prd(""), Err(BadBoundaries));
        assert_eq!(split_prd(PREAMBLE), Err(BadBoundaries));
        let split = split_prd(&text).unwrap();
        let join = |order: &[usize]| {
            let mut body = String::from(PREAMBLE);
            for index in order {
                body.push_str(split.sections[*index]);
            }
            body
        };
        assert!(split_prd(&join(&[0, 1, 2, 3, 4])).is_ok());
        for bad in [
            &[0, 1, 2, 3][..],
            &[0, 1, 2, 3, 3, 4][..],
            &[1, 0, 2, 3, 4][..],
            &[0, 1, 3, 2, 4][..],
        ] {
            assert_eq!(split_prd(&join(bad)), Err(BadBoundaries), "{bad:?}");
        }
        assert_eq!(
            split_prd(&format!("{text}\n## Extra\n\n")),
            Err(BadBoundaries)
        );
        assert_eq!(
            split_prd(&format!("{PREAMBLE}stray\n{}", split.sections.concat())),
            Err(BadBoundaries)
        );
    }
}
