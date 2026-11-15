// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The addresses of the S-10 module and the draft fixtures the artifacts
//! screen's and forms' tests share.
use super::*;

const TOPIC: u128 = 7;

pub(crate) fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

pub(crate) fn official() -> ArtifactOfficialWire {
    ArtifactOfficialWire {
        official_version: 1,
        wording_version: 2,
        topic_version: 5,
        wording: "Archive folders monthly.\nKeep the pilot.".into(),
        conditions: Some("Only for the pilot team".into()),
        uncertainty: None,
    }
}

pub(crate) fn entry(
    source: &str,
    state: Option<&str>,
    version: Option<u64>,
) -> ArtifactLineageWire {
    ArtifactLineageWire {
        source: source.into(),
        state: state.map(Into::into),
        version,
        member: None,
    }
}

pub(crate) fn basis(rendered_version: u64) -> ArtifactPartBasisWire {
    ArtifactPartBasisWire {
        rendered_version,
        topic_version: 6,
        official_version: 1,
        wording_version: 2,
        official_topic_version: 5,
    }
}

pub(crate) fn draft(version: u64, standing: DraftStandingWire) -> ArtifactDraftWire {
    draft_of("PRD", version, standing)
}

/// A draft of the kind `label` names; the number alone does not name it.
pub(crate) fn draft_of(
    label: &str,
    version: u64,
    standing: DraftStandingWire,
) -> ArtifactDraftWire {
    let unavailable = standing == DraftStandingWire::SourceUnavailable;
    ArtifactDraftWire {
        kind: label.into(),
        version,
        generated_topic_version: 6,
        official_version: 1,
        wording_version: 2,
        official_topic_version: 5,
        generated_by: "owner".into(),
        standing,
        status: ArtifactStatusWire::Draft,
        superseded: false,
        mark: None,
        update: None,
        pending: None,
        body: (!unavailable).then(|| format!("# {label} draft\n\nBody {version}")),
        sections: if unavailable {
            vec![]
        } else {
            vec![
                ArtifactSectionWire {
                    heading: "Official decision".into(),
                    basis: basis(version),
                    lineage: vec![ArtifactLineageWire {
                        member: Some("owner".into()),
                        ..entry("Agreed to the official wording", None, Some(2))
                    }],
                },
                ArtifactSectionWire {
                    heading: "Premises and evidence".into(),
                    basis: basis(version),
                    lineage: vec![
                        entry("Premise claim", Some("Conditional assumption"), Some(1)),
                        entry("Evidence", Some("Verified fact"), Some(3)),
                    ],
                },
                ArtifactSectionWire {
                    heading: "Unconfirmed".into(),
                    basis: basis(version),
                    lineage: vec![entry(
                        "Partial perspectives omitted",
                        Some("Partial perspectives omitted: objection (2)"),
                        None,
                    )],
                },
            ]
        },
        impacts: vec![],
        impacts_unavailable: false,
    }
}

pub(crate) fn artifacts(
    official: Option<ArtifactOfficialWire>,
    drafts: Vec<ArtifactDraftWire>,
) -> ArtifactsWire {
    ArtifactsWire {
        schema_version: 1,
        topic_version: 6,
        read_at_micros: 5_000_000,
        official_stream_version: if official.is_some() { 1 } else { 0 },
        generated_version: drafts.len() as u64,
        official,
        drafts,
    }
}

pub(crate) fn assert_in_order(html: &str, parts: &[&str]) {
    let mut from = 0;
    for part in parts {
        match html[from..].find(part) {
            Some(at) => from += at + part.len(),
            None => panic!("`{part}` missing or out of order in {html}"),
        }
    }
}

#[test]
fn the_screen_has_its_own_route_and_wakes_only_on_the_kinds_that_change_it() {
    // The artifacts screen is the topic frame's (its seventh address).
    let route = crate::Route::Artifacts {
        topic_id: topic().to_string(),
    };
    assert_eq!(
        route.to_string(),
        "/topics/00000000-0000-0000-0000-000000000007/artifacts"
    );
    assert_eq!(artifacts_href(topic()), route.to_string());
    // A meaning correction records a change that marks a draft's parts, so
    // `Concept` wakes the screen too.
    assert_eq!(
        WAKE_KINDS,
        &[
            ChangeKind::Topic,
            ChangeKind::Agreement,
            ChangeKind::Claim,
            ChangeKind::Material,
            ChangeKind::Share,
            ChangeKind::ClientRelay,
            ChangeKind::Concept,
            ChangeKind::Artifact
        ]
    );
    // Its link to the official content leads to the overview's.
    assert_eq!(
        crate::topic_links::anchor_href(
            &topic().to_string(),
            "official-content-heading",
            crate::workspace_nav::Area::Artifacts
        ),
        "/topic/00000000-0000-0000-0000-000000000007#official-content-heading"
    );
}

pub(crate) fn impact(
    draft: u64,
    part: Option<&str>,
    cause: &str,
    row: Option<u64>,
    reconsideration: Option<ArtifactImpactReconsiderationWire>,
) -> ArtifactImpactWire {
    ArtifactImpactWire {
        kind: "PRD".into(),
        draft_version: draft,
        official_version: 1,
        generated_topic_version: 6,
        current_topic_version: 9,
        part: part.map(Into::into),
        reconsideration,
        cause: cause.into(),
        change_topic_version: row,
    }
}

// ── Update and official mark (entry 3) ─────────────────────────────────────

pub(crate) const DISSENT: &str = "Open dissent and unresolved points";
pub(crate) const PREMISES: &str = "Premises and evidence";

pub(crate) fn asks(parts: &[(&str, &str)], undetermined: bool) -> ArtifactPendingWire {
    ArtifactPendingWire {
        parts: parts
            .iter()
            .map(|(heading, cause)| ArtifactPendingPartWire {
                heading: (*heading).into(),
                causes: vec![(*cause).into()],
            })
            .collect(),
        undetermined,
    }
}

pub(crate) fn superseded(version: u64) -> ArtifactDraftWire {
    ArtifactDraftWire {
        superseded: true,
        ..draft(version, DraftStandingWire::Current)
    }
}

pub(crate) fn diff(heading: &str, regenerated: bool, changed: bool) -> ArtifactPartDiffWire {
    ArtifactPartDiffWire {
        heading: heading.into(),
        regenerated,
        changed,
        causes: if regenerated {
            vec![format!("Cause of {heading}")]
        } else {
            vec![]
        },
        before: regenerated.then(|| format!("## {heading}\n\nBefore of {heading}\n")),
        after: regenerated.then(|| format!("## {heading}\n\nAfter of {heading}\n")),
    }
}

#[test]
fn the_kind_slug_keeps_the_earlier_prd_links_and_gives_every_other_kind_its_own() {
    assert_eq!(draft_id("PRD", 3), "artifact-draft-3");
    assert_eq!(draft_id("UX", 3), "artifact-draft-ux-3");
    assert_eq!(draft_id("Architecture", 1), "artifact-draft-architecture-1");
    assert_eq!(draft_id("Epic", 12), "artifact-draft-epic-12");
    assert_eq!(draft_id("Story", 1), "artifact-draft-story-1");
    assert_eq!(draft_slug("PRD", 2), "2");
    assert_eq!(draft_slug("UX", 2), "ux-2");
}
