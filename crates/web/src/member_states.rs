// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The alignment-record's table of members (EXPERIENCE alignment-record and
//! consensus-panel). The three columns are three records of their own:
//! understanding alignment, personal stance and the statement on the decision.
//! A cell is a named state with a symbol (`data-state`, the symbol is the
//! stylesheet's); no column's value says anything about another's, and what
//! the viewer's access cannot confirm is said as a limit of confirmation,
//! never as missing understanding.

use dioxus::prelude::*;
use ideapot_wire::agreement::{
    DecisionStatementWire, DecisionUnderstandingWire, RelatedDecisionMemberWire, TopicAgreementWire,
};
use ideapot_wire::understanding::{AlignmentCheckWire, StanceWire, TopicUnderstandingWire};
use ideapot_wire::workbench::related_member_anchor;

use crate::i18n::{use_text, Msg, Text};
use crate::workbench::utc;

/// The anchor of the viewer's own row.
const OWN_ROW: &str = "alignment-member-you";

// ── States ────────────────────────────────────────────────────────────────

/// The understanding column: the member's alignment at the topic's versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnderstandingState {
    Aligned {
        version: u64,
    },
    Held {
        version: u64,
    },
    /// The latest check was invalidated or is for an earlier version.
    NotCurrent {
        aligned: bool,
        version: u64,
        current: u64,
    },
    NoCheck,
    /// Another member's alignment: never readable by the viewer.
    Limit,
}

impl UnderstandingState {
    pub(crate) fn token(&self) -> &'static str {
        match self {
            Self::Aligned { .. } => "aligned",
            Self::Held { .. } => "held",
            Self::NotCurrent { .. } => "not-current",
            Self::NoCheck => "none",
            Self::Limit => "limit",
        }
    }

    pub(crate) fn name(&self, t: Text) -> String {
        let text = match self {
            Self::Aligned { version } => t.get(Msg::StateAligned { version: *version }),
            Self::Held { version } => t.get(Msg::StateHeld { version: *version }),
            Self::NotCurrent {
                aligned,
                version,
                current,
            } => {
                let base = if *aligned {
                    Msg::StateAligned { version: *version }
                } else {
                    Msg::StateHeld { version: *version }
                };
                let mut text = t.get(base).into_owned();
                if version != current {
                    text.push_str(&t.get(Msg::StateNotCurrentSuffix { current: *current }));
                }
                return text;
            }
            Self::NoCheck => t.get(Msg::StateNoCheck),
            Self::Limit => t.get(Msg::StateLimit),
        };
        text.into_owned()
    }

    fn of_check(aligned: bool, version: u64, invalidated: bool, current: u64) -> Self {
        if invalidated || version != current {
            Self::NotCurrent {
                aligned,
                version,
                current,
            }
        } else if aligned {
            Self::Aligned { version }
        } else {
            Self::Held { version }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StanceKind {
    Support,
    Oppose,
    Undecided,
}

impl StanceKind {
    pub(crate) fn of_wire(position: &str) -> Self {
        match position {
            crate::machine_text::STANCE_SUPPORT => Self::Support,
            crate::machine_text::STANCE_OPPOSE => Self::Oppose,
            _ => Self::Undecided,
        }
    }
}

/// The stance column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StanceState {
    Recorded {
        kind: StanceKind,
        version: u64,
        current: u64,
        /// The viewer's own stance says who can see it; a shared one is
        /// visible to the viewer by being here.
        only_me: Option<bool>,
        /// Another member's stance carries its reason.
        reason: Option<String>,
    },
    None,
    /// No stance of this member was shared with the viewer.
    NoneShared,
}

impl StanceState {
    pub(crate) fn token(&self) -> &'static str {
        match self {
            Self::Recorded { kind, .. } => match kind {
                StanceKind::Support => "support",
                StanceKind::Oppose => "oppose",
                StanceKind::Undecided => "undecided",
            },
            Self::None => "none",
            Self::NoneShared => "none-shared",
        }
    }

    pub(crate) fn name(&self, t: Text) -> String {
        let text = match self {
            Self::Recorded { kind, .. } => t.get(match kind {
                StanceKind::Support => Msg::StanceSupport,
                StanceKind::Oppose => Msg::StanceOppose,
                StanceKind::Undecided => Msg::StanceUndecided,
            }),
            Self::None => t.get(Msg::StanceNone),
            Self::NoneShared => t.get(Msg::StanceNoneShared),
        };
        text.into_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatementPosition {
    Agree,
    Dissent,
    Hold,
}

impl StatementPosition {
    pub(crate) fn of_wire(position: &str) -> Self {
        match position {
            crate::machine_text::STATEMENT_AGREE => Self::Agree,
            crate::machine_text::STATEMENT_DISSENT => Self::Dissent,
            crate::machine_text::STATEMENT_HOLD => Self::Hold,
            _ => Self::Hold,
        }
    }

    pub(crate) fn msg(self) -> Msg {
        match self {
            Self::Agree => Msg::PositionAgree,
            Self::Dissent => Msg::PositionDissent,
            Self::Hold => Msg::PositionHold,
        }
    }
}

/// The statement column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StatementState {
    NoDecision,
    NotRelated,
    Stated {
        position: StatementPosition,
        wording_version: u64,
    },
    NotStated,
    /// A statement made at an earlier topic version: it does not count now.
    Earlier {
        current: u64,
        position: StatementPosition,
        wording_version: u64,
        topic_version: u64,
    },
}

impl StatementState {
    pub(crate) fn token(&self) -> &'static str {
        match self {
            Self::NoDecision => "no-decision",
            Self::NotRelated => "not-related",
            Self::Stated { position, .. } => match position {
                StatementPosition::Agree => "agree",
                StatementPosition::Dissent => "dissent",
                StatementPosition::Hold => "hold",
            },
            Self::NotStated => "not-stated",
            Self::Earlier { .. } => "earlier",
        }
    }

    pub(crate) fn name(&self, t: Text) -> String {
        let position = |position: StatementPosition| t.get(position.msg()).into_owned();
        let text = match self {
            Self::NoDecision => t.get(Msg::StatementNoDecision),
            Self::NotRelated => t.get(Msg::StatementNotRelated),
            Self::Stated {
                position: stated,
                wording_version,
            } => t.get(Msg::StatementPosition {
                position: position(*stated),
                wording_version: *wording_version,
            }),
            Self::NotStated => t.get(Msg::StatementNotStated),
            Self::Earlier {
                current,
                position: stated,
                wording_version,
                topic_version,
            } => t.get(Msg::StatementEarlier {
                current: *current,
                position: position(*stated),
                wording_version: *wording_version,
                topic_version: *topic_version,
            }),
        };
        text.into_owned()
    }
}

// ── Rows ──────────────────────────────────────────────────────────────────

/// One member of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberRow {
    pub(crate) anchor: String,
    /// `None` for the viewer who is not related to the decision (the
    /// agreement read does not name them).
    pub(crate) handle: Option<String>,
    pub(crate) is_viewer: bool,
    pub(crate) participation_reason: Option<String>,
    pub(crate) understanding: UnderstandingState,
    pub(crate) stance: StanceState,
    pub(crate) statement: StatementState,
    /// When the statement was recorded: its topic version and time.
    pub(crate) statement_at: Option<(u64, i64)>,
    pub(crate) statement_reason: Option<Option<String>>,
}

impl MemberRow {
    pub(crate) fn limited(&self) -> bool {
        self.understanding == UnderstandingState::Limit
    }
}

/// The newest of a member's stances.
fn latest_stance<'a>(stances: impl Iterator<Item = &'a StanceWire>) -> Option<&'a StanceWire> {
    stances.max_by_key(|stance| stance.recorded_at_micros)
}

pub(crate) fn own_stance(
    understanding: Option<&TopicUnderstandingWire>,
    current: u64,
) -> StanceState {
    match understanding.and_then(|data| latest_stance(data.my_stances.iter())) {
        Some(stance) => StanceState::Recorded {
            kind: StanceKind::of_wire(&stance.position),
            version: stance.topic_version,
            current,
            only_me: Some(stance.audience == crate::machine_text::STANCE_ONLY_ME),
            reason: None,
        },
        None => StanceState::None,
    }
}

/// Another member's stance is only what was shared with the viewer, found by
/// the handle: a stance the viewer's own record holds is never theirs.
fn shared_stance(
    understanding: Option<&TopicUnderstandingWire>,
    handle: &str,
    current: u64,
) -> StanceState {
    let shared = understanding.and_then(|data| {
        latest_stance(
            data.shared_stances
                .iter()
                .filter(|stance| stance.member == handle),
        )
    });
    match shared {
        Some(stance) => StanceState::Recorded {
            kind: StanceKind::of_wire(&stance.position),
            version: stance.topic_version,
            current,
            only_me: None,
            reason: Some(stance.reason.clone()),
        },
        None => StanceState::NoneShared,
    }
}

pub(crate) fn own_understanding(
    check: Option<&AlignmentCheckWire>,
    agreement: &DecisionUnderstandingWire,
    current: u64,
) -> UnderstandingState {
    match check {
        Some(check) => UnderstandingState::of_check(
            check.outcome == crate::machine_text::OUTCOME_ALIGNED,
            check.topic_version,
            check.invalidation.is_some(),
            current,
        ),
        None => match agreement {
            DecisionUnderstandingWire::Own {
                outcome,
                topic_version,
            } => UnderstandingState::of_check(
                outcome == crate::machine_text::OUTCOME_ALIGNED,
                *topic_version,
                false,
                current,
            ),
            _ => UnderstandingState::NoCheck,
        },
    }
}

fn statement_state(
    decision_exists: bool,
    statement: Option<&DecisionStatementWire>,
    current: u64,
) -> StatementState {
    if !decision_exists {
        return StatementState::NoDecision;
    }
    match statement {
        None => StatementState::NotStated,
        Some(statement) if statement.topic_version == current => StatementState::Stated {
            position: StatementPosition::of_wire(&statement.position),
            wording_version: statement.wording_version,
        },
        Some(statement) => StatementState::Earlier {
            current,
            position: StatementPosition::of_wire(&statement.position),
            wording_version: statement.wording_version,
            topic_version: statement.topic_version,
        },
    }
}

fn related_row(
    member: &RelatedDecisionMemberWire,
    anchor: String,
    agreement: &TopicAgreementWire,
    understanding: Option<&TopicUnderstandingWire>,
) -> MemberRow {
    let current = agreement.topic_version;
    let (understanding_state, stance) = if member.is_viewer {
        (
            own_understanding(
                understanding.and_then(|data| data.my_checks.first()),
                &member.understanding,
                current,
            ),
            own_stance(understanding, current),
        )
    } else {
        (
            // Whatever the read says, another member's alignment is a limit
            // of confirmation.
            UnderstandingState::Limit,
            shared_stance(understanding, &member.handle, current),
        )
    };
    MemberRow {
        anchor,
        handle: Some(member.handle.clone()),
        is_viewer: member.is_viewer,
        participation_reason: Some(member.participation_reason.clone()),
        understanding: understanding_state,
        stance,
        statement: statement_state(
            agreement.decision.is_some(),
            member.statement.as_ref(),
            current,
        ),
        statement_at: member
            .statement
            .as_ref()
            .map(|statement| (statement.topic_version, statement.recorded_at_micros)),
        statement_reason: member
            .statement
            .as_ref()
            .map(|statement| statement.reason.clone()),
    }
}

/// The rows of the table: the decision's related members in the read's order
/// and, when the viewer is not one of them, the viewer's own row last.
pub(crate) fn member_rows(
    agreement: &TopicAgreementWire,
    understanding: Option<&TopicUnderstandingWire>,
) -> Vec<MemberRow> {
    // The related anchors already taken, in `related_member_anchor`'s own
    // namespace (the viewer's row is `alignment-member-you`, so no other
    // member's may come out as that).
    let mut taken = vec!["related-member-you".to_owned()];
    let mut rows: Vec<MemberRow> = agreement
        .related_members
        .iter()
        .map(|member| {
            let anchor = if member.is_viewer {
                OWN_ROW.to_owned()
            } else {
                let base = related_member_anchor(&member.handle, &taken);
                taken.push(base.clone());
                format!(
                    "alignment-member-{}",
                    base.strip_prefix("related-member-").unwrap_or(&base)
                )
            };
            related_row(member, anchor, agreement, understanding)
        })
        .collect();
    if !agreement.viewer_related {
        let current = agreement.topic_version;
        rows.push(MemberRow {
            anchor: OWN_ROW.to_owned(),
            handle: None,
            is_viewer: true,
            participation_reason: None,
            understanding: own_understanding(
                understanding.and_then(|data| data.my_checks.first()),
                &DecisionUnderstandingWire::NoneYet,
                current,
            ),
            stance: own_stance(understanding, current),
            statement: StatementState::NotRelated,
            statement_at: None,
            statement_reason: None,
        });
    }
    rows
}

// ── The consensus line ────────────────────────────────────────────────────

/// What the server's consensus says, as one sentence: only the server says
/// whether there is consensus (silence and a sole declaration are not).
pub(crate) fn tally_text(agreement: &TopicAgreementWire, t: Text) -> String {
    let tally = &agreement.consensus;
    if tally.outcome == crate::machine_text::OUTCOME_CONSENSUS {
        return t
            .get(Msg::TallyConsensus {
                related: tally.related,
                wording_version: agreement
                    .decision
                    .as_ref()
                    .map_or(0, |decision| decision.wording_version),
            })
            .into_owned();
    }
    if tally.related == 0 {
        return t.get(Msg::TallyNoRelated).into_owned();
    }
    let counts = [
        (tally.agree, Msg::TallyAgree { count: tally.agree }),
        (
            tally.dissent,
            Msg::TallyDissent {
                count: tally.dissent,
            },
        ),
        (tally.hold, Msg::TallyHold { count: tally.hold }),
        (
            tally.not_stated,
            Msg::TallyNotStated {
                count: tally.not_stated,
            },
        ),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(_, msg)| t.get(msg).into_owned())
    .collect::<Vec<_>>()
    .join(", ");
    t.get(Msg::TallyNotConsensus {
        related: tally.related,
        counts,
    })
    .into_owned()
}

/// Whether the server says there is consensus.
pub(crate) fn is_consensus(agreement: &TopicAgreementWire) -> bool {
    agreement.consensus.outcome == crate::machine_text::OUTCOME_CONSENSUS
}

// ── Components ────────────────────────────────────────────────────────────

/// A named state with its symbol: the text is the name, the symbol is the
/// stylesheet's (`::before`), the colour is the same for every state.
#[component]
pub(crate) fn StateMark(token: &'static str, name: String) -> Element {
    rsx! {
        span { class: "state-mark", "data-state": "{token}", "{name}" }
    }
}

/// One line under the table: how many members' alignment the viewer's access
/// cannot confirm.
#[component]
pub(crate) fn LimitLine(count: usize) -> Element {
    let t = use_text();
    if count == 0 {
        return rsx! {};
    }
    let text = t.get(Msg::MemberUnderstandingLimit { count });
    rsx! {
        p { class: "limit-line", "{text}" }
    }
}

/// The one sentence that keeps the three columns apart.
#[component]
pub(crate) fn SeparationNote() -> Element {
    let t = use_text();
    rsx! {
        p { class: "type-meta", "{t.get(Msg::MemberStatesSeparation)}" }
    }
}

/// The name a row's header cell shows.
fn row_name(row: &MemberRow, t: Text) -> String {
    match &row.handle {
        Some(handle) if row.is_viewer => t
            .get(Msg::YouSuffix {
                handle: handle.clone(),
            })
            .into_owned(),
        Some(handle) => handle.clone(),
        None => t.get(Msg::RowYou).into_owned(),
    }
}

#[component]
fn StanceCell(stance: StanceState) -> Element {
    let t = use_text();
    let (audience, version) = match &stance {
        StanceState::Recorded {
            version,
            current,
            only_me,
            ..
        } => (
            only_me.map(|only_me| {
                t.get(if only_me {
                    Msg::AudienceOnlyMe
                } else {
                    Msg::AudienceTopicMembers
                })
                .into_owned()
            }),
            Some(
                t.get(if version == current {
                    Msg::AtTopicVersion { version: *version }
                } else {
                    Msg::StanceRecordedAt { version: *version }
                })
                .into_owned(),
            ),
        ),
        _ => (None, None),
    };
    let reason = match &stance {
        StanceState::Recorded { reason, .. } => reason.clone(),
        _ => None,
    };
    rsx! {
        StateMark { token: stance.token(), name: stance.name(t) }
        if let Some(audience) = audience {
            p { class: "type-meta", "{audience}" }
        }
        if let Some(reason) = reason {
            p { class: "type-meta", "{reason}" }
        }
        if let Some(version) = version {
            p { class: "type-meta", "{version}" }
        }
    }
}

#[component]
fn StatementCell(row: MemberRow) -> Element {
    let t = use_text();
    let at = row.statement_at.map(|(version, at)| {
        t.get(Msg::TopicVersionAt {
            version,
            at: utc(at, &t),
        })
        .into_owned()
    });
    let reason = row
        .statement_reason
        .clone()
        .map(|reason| reason.unwrap_or_else(|| t.get(Msg::ReasonNotShared).into_owned()));
    rsx! {
        StateMark { token: row.statement.token(), name: row.statement.name(t) }
        if let Some(at) = at {
            p { class: "type-meta", "{at}" }
        }
        if let Some(reason) = reason {
            p { class: "type-meta", "{reason}" }
        }
    }
}

/// The table of members with its limit line and separation sentence: one row
/// per related member (and the viewer's own when they are not one), one cell
/// per record.
#[component]
pub(crate) fn MemberStateTable(rows: Vec<MemberRow>, decision_area: bool) -> Element {
    let t = use_text();
    let limited = rows.iter().filter(|row| row.limited()).count();
    let caption = t.get(if decision_area {
        Msg::MemberStatesDecisionCaption
    } else {
        Msg::MemberStatesUnderstandingCaption
    });
    rsx! {
        div {
            class: "member-states__scroll",
            role: "region",
            tabindex: "0",
            "aria-label": "{caption}",
            table { class: "member-states",
                caption { class: "member-states__caption",
                    if decision_area {
                        h3 { class: "type-heading", "{caption}" }
                    } else {
                        h2 { class: "type-heading", "{caption}" }
                    }
                }
                thead {
                    tr {
                        th { scope: "col", "{t.get(Msg::ColMember)}" }
                        th { scope: "col", "{t.get(Msg::ColUnderstanding)}" }
                        th { scope: "col", "{t.get(Msg::ColStance)}" }
                        th { scope: "col", "{t.get(Msg::ColStatement)}" }
                    }
                }
                tbody {
                    for row in rows.iter() {
                        tr {
                            key: "{row.anchor}",
                            id: "{row.anchor}",
                            class: "member-states__row",
                            tabindex: "-1",
                            th { scope: "row",
                                "{row_name(row, t)}"
                                if let Some(reason) = &row.participation_reason {
                                    p { class: "type-meta", "{reason}" }
                                }
                            }
                            td {
                                StateMark {
                                    token: row.understanding.token(),
                                    name: row.understanding.name(t),
                                }
                            }
                            td { StanceCell { stance: row.stance.clone() } }
                            td { StatementCell { row: row.clone() } }
                        }
                    }
                }
            }
        }
        LimitLine { count: limited }
        SeparationNote {}
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests {
    use super::*;
    use ideapot_kernel::Uuid;
    use ideapot_wire::agreement::{ConsensusWire, DecisionWordingWire};
    use ideapot_wire::UiLocale;

    /// The needles of `gone` that `html` contains (an absence check is empty).
    pub(crate) fn present<'a>(html: &str, gone: &[&'a str]) -> Vec<&'a str> {
        gone.iter()
            .copied()
            .filter(|needle| html.contains(needle))
            .collect()
    }

    /// Markup of the legacy panel read controls and its read time line: the
    /// positive control of an absence check on them.
    pub(crate) fn legacy_markup() -> String {
        #[component]
        fn Legacy() -> Element {
            rsx! {
                button { "Reload understanding" }
                button { "Reload decision" }
                p { "Topic v3 · Read at 2026-01-01 00:00:00 UTC" }
            }
        }
        let mut dom = VirtualDom::new(Legacy);
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    pub(crate) fn member(handle: &str, viewer: bool) -> RelatedDecisionMemberWire {
        RelatedDecisionMemberWire {
            handle: handle.into(),
            is_viewer: viewer,
            participation_reason: "Related".into(),
            understanding: DecisionUnderstandingWire::NotVisible,
            statement: None,
        }
    }

    pub(crate) fn decision() -> DecisionWordingWire {
        DecisionWordingWire {
            wording_version: 1,
            topic_version: 3,
            wording: "Pilot".into(),
            conditions: None,
            uncertainty: None,
            recorded_by: "owner".into(),
            recorded_at_micros: 0,
            revision_reason: None,
            earlier_versions: vec![],
            premises: vec![],
            premise_review: None,
            premise_chain_truncated: false,
        }
    }

    pub(crate) fn agreement(members: Vec<RelatedDecisionMemberWire>) -> TopicAgreementWire {
        TopicAgreementWire {
            schema_version: 1,
            topic_id: Uuid::from_u128(1),
            topic_version: 3,
            read_at_micros: 0,
            viewer_related: members.iter().any(|member| member.is_viewer),
            decision: None,
            consensus: ConsensusWire {
                outcome: "NotConsensus".into(),
                block_reason: None,
                related: members.len(),
                agree: 0,
                dissent: 0,
                hold: 0,
                not_stated: members.len(),
            },
            related_members: members,
            history: vec![],
            context_change: None,
            official: None,
            premise_candidates: vec![],
            reconsideration: None,
        }
    }

    pub(crate) fn understanding() -> TopicUnderstandingWire {
        TopicUnderstandingWire {
            schema_version: 1,
            topic_id: Uuid::from_u128(1),
            topic_version: 3,
            read_at_micros: 0,
            key_questions: vec![],
            my_checks: vec![],
            my_stances: vec![],
            shared_stances: vec![],
            my_key_questions: None,
        }
    }

    pub(crate) fn check(outcome: &str, version: u64) -> AlignmentCheckWire {
        AlignmentCheckWire {
            alignment_id: Uuid::from_u128(7),
            topic_version: version,
            answers: vec![],
            reason: "My private reason".into(),
            outcome: outcome.into(),
            recorded_at_micros: 0,
            invalidation: None,
            context_changed: false,
            invalidation_reasons: vec![],
            personal_answers: vec![],
        }
    }

    pub(crate) fn stance(
        member: &str,
        position: &str,
        audience: &str,
        at: i64,
        version: u64,
    ) -> StanceWire {
        StanceWire {
            stance_id: Uuid::from_u128(at as u128 + 100),
            member: member.into(),
            topic_version: version,
            position: position.into(),
            reason: format!("{member} {position} reason"),
            audience: audience.into(),
            recorded_at_micros: at,
        }
    }

    pub(crate) fn en() -> Text {
        Text::new(UiLocale::En)
    }

    #[test]
    fn others_understanding_is_only_a_limit_of_confirmation() {
        // Even when the read says an alignment is the viewer's own (it never
        // does for another member), the cell is a limit, with no result.
        let mut other = member("observer", false);
        other.understanding = DecisionUnderstandingWire::Own {
            outcome: "Aligned".into(),
            topic_version: 3,
        };
        let rows = member_rows(&agreement(vec![member("owner", true), other]), None);
        assert_eq!(rows[1].understanding, UnderstandingState::Limit);
        assert_eq!(
            rows[1].understanding.name(en()),
            "Cannot be confirmed with your access"
        );
        assert!(!rows[1].understanding.name(en()).contains("Aligned"));
        // The server's `NotVisible` is the same limit; a limit is never a
        // missing understanding.
        let rows = member_rows(
            &agreement(vec![member("owner", true), member("observer", false)]),
            None,
        );
        assert_eq!(rows[1].understanding, UnderstandingState::Limit);
        assert_ne!(rows[1].understanding, UnderstandingState::NoCheck);
        assert_eq!(rows.iter().filter(|row| row.limited()).count(), 1);
    }

    #[test]
    fn the_viewer_row_takes_its_understanding_from_the_latest_check() {
        let mut data = understanding();
        let members = vec![member("owner", true), member("observer", false)];
        // Aligned at the current version, from the understanding read.
        data.my_checks = vec![check("Aligned", 3)];
        let row = &member_rows(&agreement(members.clone()), Some(&data))[0];
        assert_eq!(
            row.understanding,
            UnderstandingState::Aligned { version: 3 }
        );
        assert_eq!(row.understanding.name(en()), "Aligned at Topic v3");
        // Held, then an older version: not current, and the sentence says so.
        data.my_checks = vec![check("Held", 3)];
        let row = &member_rows(&agreement(members.clone()), Some(&data))[0];
        assert_eq!(row.understanding.name(en()), "Alignment held at Topic v3");
        data.my_checks = vec![check("Aligned", 2), check("Aligned", 3)];
        let row = &member_rows(&agreement(members.clone()), Some(&data))[0];
        assert_eq!(row.understanding.token(), "not-current");
        assert_eq!(
            row.understanding.name(en()),
            "Aligned at Topic v2; the topic is now at v3"
        );
        // Nothing checked yet.
        data.my_checks.clear();
        let row = &member_rows(&agreement(members.clone()), Some(&data))[0];
        assert_eq!(row.understanding, UnderstandingState::NoCheck);
        // Without the understanding read, the agreement read's own value.
        let mut own = members.clone();
        own[0].understanding = DecisionUnderstandingWire::Own {
            outcome: "Aligned".into(),
            topic_version: 3,
        };
        let row = &member_rows(&agreement(own), None)[0];
        assert_eq!(
            row.understanding,
            UnderstandingState::Aligned { version: 3 }
        );
    }

    #[test]
    fn a_stance_cell_shows_only_shared_stances_of_others() {
        let mut data = understanding();
        // The viewer's own, private, stance names the observer's handle by
        // chance of a test: it is never the observer's.
        data.my_stances = vec![stance("observer", "Oppose", "Holder", 5, 3)];
        data.shared_stances = vec![stance("third", "Support", "TopicMembers", 6, 3)];
        let members = vec![
            member("owner", true),
            member("observer", false),
            member("third", false),
        ];
        let rows = member_rows(&agreement(members), Some(&data));
        // The viewer's own row holds the own stance, with who can see it.
        assert!(matches!(
            &rows[0].stance,
            StanceState::Recorded {
                kind: StanceKind::Oppose,
                only_me: Some(true),
                ..
            }
        ));
        // The observer shared nothing: the own stance of the viewer is not
        // theirs, and no private stance is hinted at.
        assert_eq!(rows[1].stance, StanceState::NoneShared);
        assert_eq!(rows[1].stance.name(en()), "No stance shared with you");
        // A shared stance is the member's, with its reason.
        match &rows[2].stance {
            StanceState::Recorded {
                kind,
                reason,
                only_me,
                ..
            } => {
                assert_eq!(*kind, StanceKind::Support);
                assert_eq!(reason.as_deref(), Some("third Support reason"));
                assert_eq!(*only_me, None);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_latest_stance_per_member_wins() {
        let mut data = understanding();
        data.my_stances = vec![
            stance("owner", "Support", "Holder", 1, 3),
            stance("owner", "Undecided", "Holder", 9, 3),
            stance("owner", "Oppose", "Holder", 4, 3),
        ];
        data.shared_stances = vec![
            stance("observer", "Support", "TopicMembers", 2, 3),
            stance("observer", "Oppose", "TopicMembers", 8, 3),
        ];
        let rows = member_rows(
            &agreement(vec![member("owner", true), member("observer", false)]),
            Some(&data),
        );
        assert_eq!(rows[0].stance.token(), "undecided");
        assert_eq!(rows[1].stance.token(), "oppose");
    }

    #[test]
    fn statements_at_an_earlier_topic_version_are_named_earlier() {
        let mut members = vec![member("owner", true), member("observer", false)];
        let at = |position: &str, topic_version: u64| DecisionStatementWire {
            position: position.into(),
            wording_version: 1,
            topic_version,
            reason: None,
            recorded_at_micros: 0,
        };
        members[0].statement = Some(at("Agree", 3));
        members[1].statement = Some(at("Agree", 2));
        let mut data = agreement(members);
        data.decision = Some(decision());
        let rows = member_rows(&data, None);
        assert_eq!(rows[0].statement.token(), "agree");
        assert_eq!(rows[0].statement.name(en()), "Agree (v1)");
        assert_eq!(rows[1].statement.token(), "earlier");
        assert_eq!(
            rows[1].statement.name(en()),
            "Not stated at Topic v3 (earlier: Agree (v1) at Topic v2)"
        );
        // No statement and no decision are different states.
        data.related_members[0].statement = None;
        assert_eq!(
            member_rows(&data, None)[0].statement,
            StatementState::NotStated
        );
        data.decision = None;
        assert_eq!(
            member_rows(&data, None)[0].statement,
            StatementState::NoDecision
        );
    }

    #[test]
    fn a_viewer_outside_the_decision_gets_a_not_related_row() {
        let mut data = agreement(vec![member("owner", false), member("third", false)]);
        data.viewer_related = false;
        data.decision = Some(decision());
        let rows = member_rows(&data, Some(&understanding()));
        assert_eq!(rows.len(), 3);
        let own = rows.last().unwrap();
        assert!(own.is_viewer);
        assert_eq!(own.anchor, "alignment-member-you");
        assert_eq!(own.handle, None);
        assert_eq!(own.statement, StatementState::NotRelated);
        assert_eq!(own.statement.name(en()), "Not related to this decision");
        assert_eq!(own.understanding, UnderstandingState::NoCheck);
        // A related viewer has no extra row.
        data.viewer_related = true;
        data.related_members[0].is_viewer = true;
        assert_eq!(member_rows(&data, None).len(), 2);
    }

    #[test]
    fn rows_have_unique_anchors_and_the_viewers_is_alignment_member_you() {
        let data = agreement(vec![
            member("owner", true),
            member("a b", false),
            member("a-b", false),
            member("you", false),
        ]);
        let anchors: Vec<String> = member_rows(&data, None)
            .into_iter()
            .map(|row| row.anchor)
            .collect();
        assert_eq!(anchors[0], "alignment-member-you");
        let mut unique = anchors.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), anchors.len(), "{anchors:?}");
    }

    #[test]
    fn each_state_has_its_own_token_and_name() {
        let understanding = [
            UnderstandingState::Aligned { version: 1 },
            UnderstandingState::Held { version: 1 },
            UnderstandingState::NotCurrent {
                aligned: true,
                version: 1,
                current: 2,
            },
            UnderstandingState::NoCheck,
            UnderstandingState::Limit,
        ];
        let recorded = |kind| StanceState::Recorded {
            kind,
            version: 1,
            current: 1,
            only_me: None,
            reason: None,
        };
        let stance = [
            recorded(StanceKind::Support),
            recorded(StanceKind::Oppose),
            recorded(StanceKind::Undecided),
            StanceState::None,
            StanceState::NoneShared,
        ];
        let statement = [
            StatementState::NoDecision,
            StatementState::NotRelated,
            StatementState::Stated {
                position: StatementPosition::Agree,
                wording_version: 1,
            },
            StatementState::Stated {
                position: StatementPosition::Dissent,
                wording_version: 1,
            },
            StatementState::Stated {
                position: StatementPosition::Hold,
                wording_version: 1,
            },
            StatementState::NotStated,
            StatementState::Earlier {
                current: 2,
                position: StatementPosition::Agree,
                wording_version: 1,
                topic_version: 1,
            },
        ];
        // Within a column no two states share a token or a name.
        let tokens: Vec<String> = understanding
            .iter()
            .map(|state| state.token().to_owned())
            .collect();
        let names: Vec<_> = understanding.iter().map(|state| state.name(en())).collect();
        for (list, what) in [
            (tokens, "understanding tokens"),
            (names, "understanding names"),
        ] {
            let mut unique = list.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), list.len(), "{what}: {list:?}");
        }
        let tokens: Vec<_> = stance.iter().map(|state| state.token()).collect();
        let mut unique = tokens.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), tokens.len(), "{tokens:?}");
        let tokens: Vec<_> = statement.iter().map(|state| state.token()).collect();
        let mut unique = tokens.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), tokens.len(), "{tokens:?}");
        // The names the contract gives.
        assert_eq!(stance[3].name(en()), "No stance recorded");
        assert_eq!(statement[5].name(en()), "Not stated");
    }

    #[test]
    fn the_consensus_line_is_the_servers_and_its_sentences_are_the_current_ones() {
        let mut data = agreement(vec![
            member("owner", true),
            member("observer", false),
            member("third", false),
        ]);
        data.consensus = ConsensusWire {
            outcome: "NotConsensus".into(),
            block_reason: None,
            related: 3,
            agree: 1,
            dissent: 0,
            hold: 1,
            not_stated: 1,
        };
        assert_eq!(
            tally_text(&data, en()),
            "Not consensus — of 3 related members: 1 agree, 1 hold, 1 not stated"
        );
        assert!(!is_consensus(&data));
        data.consensus.related = 1;
        data.consensus.agree = 1;
        data.consensus.hold = 0;
        data.consensus.not_stated = 0;
        assert_eq!(
            tally_text(&data, en()),
            "Not consensus — of 1 related member: 1 agree"
        );
        data.consensus.outcome = "Consensus".into();
        data.consensus.related = 3;
        data.decision = Some(decision());
        assert_eq!(
            tally_text(&data, en()),
            "Consensus — all 3 related members agree to wording v1."
        );
        assert!(is_consensus(&data));
        data.consensus.outcome = "NotConsensus".into();
        data.consensus.related = 0;
        assert_eq!(
            tally_text(&data, en()),
            "Not consensus — this topic has no related members."
        );
    }
}
