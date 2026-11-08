use super::*;

const TOPIC: u128 = 7;

fn topic() -> Uuid {
    Uuid::from_u128(TOPIC)
}

fn official() -> ArtifactOfficialWire {
    ArtifactOfficialWire {
        official_version: 1,
        wording_version: 2,
        topic_version: 5,
        wording: "Archive folders monthly.\nKeep the pilot.".into(),
        conditions: Some("Only for the pilot team".into()),
        uncertainty: None,
    }
}

fn entry(source: &str, state: Option<&str>, version: Option<u64>) -> ArtifactLineageWire {
    ArtifactLineageWire {
        source: source.into(),
        state: state.map(Into::into),
        version,
        member: None,
    }
}

fn draft(version: u64, standing: DraftStandingWire) -> ArtifactDraftWire {
    let unavailable = standing == DraftStandingWire::SourceUnavailable;
    ArtifactDraftWire {
        kind: "PRD".into(),
        version,
        generated_topic_version: 6,
        official_version: 1,
        wording_version: 2,
        official_topic_version: 5,
        generated_by: "owner".into(),
        standing,
        body: (!unavailable).then(|| format!("# PRD draft\n\nBody {version}")),
        sections: if unavailable {
            vec![]
        } else {
            vec![
                ArtifactSectionWire {
                    heading: "Official decision".into(),
                    lineage: vec![ArtifactLineageWire {
                        member: Some("owner".into()),
                        ..entry("Agreed to the official wording", None, Some(2))
                    }],
                },
                ArtifactSectionWire {
                    heading: "Premises and evidence".into(),
                    lineage: vec![
                        entry("Premise claim", Some("Conditional assumption"), Some(1)),
                        entry("Evidence", Some("Verified fact"), Some(3)),
                    ],
                },
                ArtifactSectionWire {
                    heading: "Unconfirmed".into(),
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

fn artifacts(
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

fn result(version: u64) -> GenerateArtifactResultWire {
    GenerateArtifactResultWire {
        version,
        cursor: "c".into(),
    }
}

fn offline() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

#[derive(Clone, Copy)]
struct Probe {
    reload: Signal<u64>,
    live: Signal<Option<ArtifactsWire>>,
    generate: Signal<Option<Controller<GenerateArtifactWire>>>,
}

/// The records with the generation controller the test can reach, which
/// outlives the form and the live re-reads, as in `ArtifactRecords`.
#[component]
fn Harness(data: ArtifactsWire) -> Element {
    let mut probe = use_context::<Probe>();
    let reload_generation = (probe.reload)();
    let generate = use_controller::<GenerateArtifactWire>(reload_generation);
    use_effect(move || probe.generate.set(Some(generate)));
    let data = (probe.live)().unwrap_or(data);
    rsx! {
        ArtifactsBody { topic_id: topic(), data, generate, ongenerate: move |_| {}, onrecover: move |_| {} }
    }
}

fn settle_dom(dom: &mut VirtualDom) {
    for _ in 0..8 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
}

fn probe(dom: &mut VirtualDom) -> Probe {
    let probe = dom.in_scope(ScopeId::ROOT, || Probe {
        reload: Signal::new(0),
        live: Signal::new(None),
        generate: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    settle_dom(dom);
    probe
}

fn dom_of(data: ArtifactsWire) -> VirtualDom {
    VirtualDom::new_with_props(Harness, HarnessProps { data })
}

fn render(data: ArtifactsWire) -> String {
    let mut dom = dom_of(data);
    probe(&mut dom);
    dioxus_ssr::render(&dom)
}

fn request(kind: &str, source: Source) -> GenerateArtifactWire {
    generate_request(topic(), source, kind.into())
}

fn source_of(data: &ArtifactsWire) -> Source {
    Source::of(data)
}

fn assert_in_order(html: &str, parts: &[&str]) {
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
    let route = crate::Route::Artifacts {
        topic_id: topic().to_string(),
    };
    assert_eq!(
        route.to_string(),
        "/topics/00000000-0000-0000-0000-000000000007/artifacts"
    );
    assert_eq!(
        ARTIFACT_KINDS,
        &[
            ChangeKind::Topic,
            ChangeKind::Agreement,
            ChangeKind::Claim,
            ChangeKind::Material,
            ChangeKind::Share,
            ChangeKind::ClientRelay,
            ChangeKind::Artifact
        ]
    );
    assert_eq!(
        official_href(topic()),
        "/topic/00000000-0000-0000-0000-000000000007#official-content-heading"
    );
}

#[test]
fn the_request_declares_exactly_the_versions_that_were_read_and_only_prd_is_valid() {
    let data = artifacts(Some(official()), vec![draft(1, DraftStandingWire::Current)]);
    let source = source_of(&data);
    assert_eq!(
        source,
        Source {
            topic_version: 6,
            official_version: 1,
            generated_version: 1,
            has_official: true
        }
    );
    let built = request("prd", source);
    assert_eq!(built.topic_id, topic());
    assert_eq!(built.command_id, Uuid::nil());
    assert_eq!(
        (
            built.kind.as_str(),
            built.topic_version,
            built.official_version,
            built.generated_version
        ),
        ("prd", 6, 1, 1)
    );
    // The request is the wire contract's exact key set.
    let json = serde_json::to_string(&built).expect("serializes");
    for key in [
        "command_id",
        "generated_version",
        "kind",
        "official_version",
        "topic_id",
        "topic_version",
    ] {
        assert!(json.contains(&format!("\"{key}\":")), "{key}: {json}");
    }
    assert_eq!(json.matches("\":").count(), 6, "{json}");
    let none = artifacts(None, vec![]);
    assert_eq!(
        source_of(&none),
        Source {
            topic_version: 6,
            official_version: 0,
            generated_version: 0,
            has_official: false
        }
    );
    let chosen = Fields::from([(KIND.to_owned(), "prd".to_owned())]);
    assert_eq!(validate_kind(&chosen), Ok("prd".to_owned()));
    for other in ["", "PRD", "ux", "prd "] {
        let fields = Fields::from([(KIND.to_owned(), other.to_owned())]);
        assert_eq!(
            validate_kind(&fields).map_err(|errors| errors[KIND].clone()),
            Err(CHOOSE_KIND.to_owned()),
            "{other:?}"
        );
    }
    assert!(validate_kind(&Fields::new()).is_err());
}

#[test]
fn the_fixed_labels_are_exact() {
    assert_eq!(generated_text(&result(3)), "PRD draft v3 generated.");
    assert_eq!(HEADING, "Artifacts (S-10)");
    assert_eq!(
        BOUNDARY,
        "Generation is not agreement or fact verification."
    );
    assert_eq!(DRAFT_NOT_OFFICIAL, "Draft — not official content");
    assert_eq!(BASED_ON, "Based on official decision content");
    assert_eq!(
        REVIEW_NEEDED,
        "Review needed — sources changed since generation."
    );
    assert_eq!(
        UNAVAILABLE,
        "Source unavailable; draft cannot be displayed."
    );
    assert_eq!(
        NO_OFFICIAL_REASON,
        "Official content is required before generating a PRD draft."
    );
    assert_eq!(standing_line(DraftStandingWire::Current), None);
    assert_eq!(
        standing_line(DraftStandingWire::ReviewNeeded),
        Some(REVIEW_NEEDED)
    );
    assert_eq!(
        standing_line(DraftStandingWire::SourceUnavailable),
        Some(UNAVAILABLE)
    );
    assert_eq!(
        lineage_text(&ArtifactLineageWire {
            member: Some("a former member".into()),
            ..entry(
                "Agreed to the official wording",
                Some("Unconfirmed"),
                Some(2)
            )
        }),
        "Agreed to the official wording · Unconfirmed · v2 · a former member"
    );
    assert_eq!(
        lineage_text(&entry("Official wording", None, None)),
        "Official wording"
    );
    assert_eq!(
        source_text(&draft(2, DraftStandingWire::Current)),
        "Official version 1 · Decision wording v2 · Official at topic v5 · Generated at topic v6 by owner"
    );
    assert_eq!(RECOVERY.label, "Retry PRD generation to confirm");
}

#[test]
fn failures_map_to_the_conflict_line_the_server_wording_or_the_recovery() {
    assert_eq!(failure(&offline()), Failure::Unknown);
    assert_eq!(failure_text(&Failure::Unknown), None);
    assert_eq!(
        failure_text(&failure(&ServerFnError::new(crate::command::CONFLICT))),
        Some(CONFLICT_TEXT.to_owned())
    );
    assert_eq!(
        failure_text(&failure(&ServerFnError::new(
            "Official content is required before generating a PRD draft."
        ))),
        Some(NO_OFFICIAL_REASON.to_owned())
    );
    assert_eq!(
        failure_text(&failure(&ServerFnError::new("not found"))),
        Some("Topic unavailable".to_owned())
    );
}

#[test]
fn without_official_content_the_reason_shows_and_generation_is_disabled() {
    let html = render(artifacts(None, vec![]));
    assert_in_order(
        &html,
        &[
            "<h2 id=\"artifact-official-heading\"",
            "No official content yet",
            "Official content is required before generating a PRD draft.",
            "Open the official content (S-02)",
            "<details",
            "<summary>Generate a PRD draft</summary>",
            "<p id=\"artifact-generate-disabled\">Official content is required before generating a PRD draft.</p>",
            "disabled",
            "No PRD drafts yet",
        ],
    );
    assert!(
        html.contains("aria-describedby=\"artifact-generate-disabled\""),
        "{html}"
    );
    assert!(!html.contains("<details open"), "{html}");
    assert!(!html.contains("<article"), "{html}");
}

#[test]
fn official_content_and_drafts_show_under_separate_labels_with_their_lineage() {
    let html = render(artifacts(
        Some(official()),
        vec![
            draft(2, DraftStandingWire::Current),
            draft(1, DraftStandingWire::ReviewNeeded),
        ],
    ));
    assert_in_order(
        &html,
        &[
            "Official decision content",
            "Official wording",
            "Archive folders monthly.\nKeep the pilot.",
            "Official conditions",
            "Only for the pilot team",
            "Official uncertainty",
            "None stated",
            "href=\"/topic/00000000-0000-0000-0000-000000000007#official-content-heading\"",
            "<h2 id=\"artifact-generate-heading\"",
            "<details",
            "<h2 id=\"artifact-panel-heading\"",
            "<ol id=\"artifact-drafts\"",
            "PRD draft v2",
            "Draft — not official content",
            "Based on official decision content: Official version 1",
            "Draft text (generated, not the official wording)",
            "# PRD draft\n\nBody 2",
            "Lineage",
            "Official decision",
            "Agreed to the official wording · v2 · owner",
            "Premises and evidence",
            "Premise claim · Conditional assumption · v1",
            "Evidence · Verified fact · v3",
            "Unconfirmed",
            "Partial perspectives omitted · Partial perspectives omitted: objection (2)",
            "PRD draft v1",
            "Review needed — sources changed since generation.",
            "not the current decision",
        ],
    );
    assert!(!html.contains("No PRD drafts yet"), "{html}");
    assert!(!html.contains("<article"), "{html}");
    // A current draft carries no standing line; the review-needed one does.
    assert_eq!(
        html.matches("data-record-kind=\"draft_standing\"").count(),
        1
    );
    assert!(html.contains("data-draft-standing=\"current\""), "{html}");
    assert!(
        html.contains("data-draft-standing=\"review_needed\""),
        "{html}"
    );
}

#[test]
fn an_unavailable_draft_shows_only_the_safe_line_and_no_text_or_lineage() {
    let html = render(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::SourceUnavailable)],
    ));
    assert!(
        html.contains("Source unavailable; draft cannot be displayed."),
        "{html}"
    );
    assert!(
        html.contains("data-draft-standing=\"source_unavailable\""),
        "{html}"
    );
    for absent in ["Body 1", "Draft text", "Lineage", "artifact-draft-1-body"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn an_unknown_generation_shows_only_its_recovery_and_live_reads_and_a_reload_keep_the_exact_request(
) {
    let data = artifacts(Some(official()), vec![]);
    let mut dom = dom_of(data.clone());
    let probe = probe(&mut dom);
    let generate = dom.in_runtime(|| *probe.generate.peek()).expect("mounted");
    let sent = dom.in_runtime(|| {
        let mut retry = generate.retry;
        let sent = retry
            .write()
            .submit(0, |_| request("prd", source_of(&data)));
        generate.sending();
        assert_eq!(
            generate.settle::<GenerateArtifactResultWire>(Err(offline()), CONFLICT_TEXT),
            None
        );
        sent
    });
    assert!(sent.is_some());
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
        &html,
        &[
            "<h2 id=\"artifact-generate-heading\"",
            &format!("<p id=\"artifact-generate-error\" role=\"alert\" class=\"mt-4\">{UNKNOWN_TEXT}</p>"),
            &format!("<p id=\"artifact-generate-recovery-reason\">{}</p>", RECOVERY.reason),
            "<button id=\"artifact-generate-recovery\" type=\"button\"",
            "aria-describedby=\"artifact-generate-recovery-reason\"",
            "Retry PRD generation to confirm</button>",
            "<h2 id=\"artifact-panel-heading\"",
        ],
    );
    let form_html = html
        .split_once("<section id=\"artifact-panel\"")
        .expect("the drafts stay mounted")
        .0;
    for absent in ["<form", "<details", "Generate PRD draft"] {
        assert!(!form_html.contains(absent), "{absent}: {html}");
    }
    // The lost request was committed: a live read shows the draft and new
    // versions, and a reload follows. The retained request does not move.
    dom.in_runtime(|| {
        let mut live = probe.live;
        let mut next = artifacts(Some(official()), vec![draft(1, DraftStandingWire::Current)]);
        next.topic_version = 7;
        live.set(Some(next));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("PRD draft v1"), "{html}");
    assert!(
        html.contains("Retry PRD generation to confirm</button>"),
        "{html}"
    );
    assert!(!html.contains("<form"), "{html}");
    dom.in_runtime(|| {
        assert_eq!(
            generate.retry.read().request,
            sent,
            "live reads and a reload keep the exact request"
        );
        assert!(generate.retry.read().unknown);
        // While the outcome is unknown no other request can be built.
        let mut retry = generate.retry;
        assert_eq!(
            retry.write().submit(0, |_| request(
                "prd",
                Source {
                    topic_version: 7,
                    ..source_of(&data)
                }
            )),
            None
        );
        assert_eq!(generate.recover(), sent, "the exact retained request");
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("Confirming PRD generation…</button>"),
        "{html}"
    );
    dom.in_runtime(|| {
        assert_eq!(
            generate.settle::<GenerateArtifactResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        assert!(generate.retry.read().conflicted);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(&format!(
            "<p id=\"artifact-generate-error\" role=\"alert\">{CONFLICT_TEXT}</p>"
        )),
        "{html}"
    );
    assert!(!html.contains("artifact-generate-recovery"), "{html}");
    assert!(
        html.contains("<summary>Generate a PRD draft</summary>"),
        "{html}"
    );
}

#[test]
fn a_confirmed_retry_clears_the_request_and_a_conflict_alone_starts_a_new_identity() {
    let data = artifacts(Some(official()), vec![]);
    let mut dom = dom_of(data.clone());
    let probe = probe(&mut dom);
    let generate = dom.in_runtime(|| *probe.generate.peek()).expect("mounted");
    let first = dom.in_runtime(|| {
        let mut retry = generate.retry;
        let first = retry
            .write()
            .submit(0, |_| request("prd", source_of(&data)))
            .expect("sent");
        assert_eq!(
            generate.settle::<GenerateArtifactResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        // A resubmission of the unchanged input keeps its identity until a
        // reload forgets the conflicted command.
        let again = retry
            .write()
            .submit(0, |_| request("prd", source_of(&data)))
            .expect("sent");
        assert_eq!(again, first);
        assert_eq!(
            generate.settle::<GenerateArtifactResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                CONFLICT_TEXT
            ),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
        first
    });
    settle_dom(&mut dom);
    dom.in_runtime(|| {
        assert_eq!(
            generate.retry.read().request,
            None,
            "a conflict is forgotten"
        );
        let mut retry = generate.retry;
        let second = retry
            .write()
            .submit(0, |_| request("prd", source_of(&data)))
            .expect("sent");
        assert_ne!(second.command_id, first.command_id);
        assert_eq!(
            generate.settle::<GenerateArtifactResultWire>(Ok(result(1)), CONFLICT_TEXT),
            Some(result(1))
        );
        assert_eq!(generate.retry.read().request, None);
    });
}

fn impact(
    draft: u64,
    part: Option<&str>,
    cause: &str,
    row: Option<u64>,
    reconsideration: Option<ArtifactImpactReconsiderationWire>,
) -> ArtifactImpactWire {
    ArtifactImpactWire {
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

#[test]
fn recorded_impacts_show_their_part_cause_versions_and_the_row_link() {
    let mut reached = draft(2, DraftStandingWire::ReviewNeeded);
    reached.impacts = vec![
        impact(
            2,
            Some("Premises and evidence"),
            "Invariant 1 was revised: version 1 → 2.",
            Some(8),
            Some(ArtifactImpactReconsiderationWire {
                number: 3,
                status: ArtifactImpactReconsiderationStatusWire::Open,
            }),
        ),
        impact(
            2,
            None,
            "Client statement 2 was corrected: wording version 1 → 2.",
            None,
            None,
        ),
    ];
    let html = render(artifacts(
        Some(official()),
        vec![reached, draft(1, DraftStandingWire::Current)],
    ));
    assert_in_order(
        &html,
        &[
            "PRD draft v2",
            "Artifact impact review",
            "<ul id=\"artifact-draft-2-impacts\"",
            "Review needed",
            "Affected part: Premises and evidence",
            "Cause: Invariant 1 was revised: version 1 → 2.",
            "Reconsideration 3 (open)",
            "Draft v2 · based on official v1 · generated at Topic v6 · current Topic v9",
            "href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v8\"",
            "Open recorded change (S-09)",
            "Affected part: undetermined",
            "Cause: Client statement 2 was corrected: wording version 1 → 2.",
            "PRD draft v1",
            "Artifact impact review",
            "<p id=\"artifact-draft-1-no-impacts\">No recorded impacts for this draft.</p>",
        ],
    );
    // The change without an S-09 row has no link.
    assert_eq!(html.matches("Open recorded change (S-09)").count(), 1);
    assert_eq!(html.matches("data-impact-part=\"undetermined\"").count(), 1);
    assert_eq!(html.matches("data-impact-part=\"determined\"").count(), 1);
}

#[test]
fn an_unavailable_draft_never_shows_the_impact_review() {
    let mut blocked = draft(1, DraftStandingWire::SourceUnavailable);
    blocked.impacts = vec![impact(1, None, "hidden", Some(2), None)];
    let html = render(artifacts(Some(official()), vec![blocked]));
    for absent in ["Artifact impact review", "hidden", "No recorded impacts"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn the_impact_labels_are_exact_and_carry_no_identifier() {
    let reached = impact(
        3,
        Some("Open dissent and unresolved points"),
        "Cause text",
        Some(5),
        None,
    );
    assert_eq!(
        impact_part_text(&reached),
        "Affected part: Open dissent and unresolved points"
    );
    assert_eq!(impact_cause_text(&reached), "Cause: Cause text");
    assert_eq!(
        impact_versions_text(&reached),
        "Draft v3 · based on official v1 · generated at Topic v6 · current Topic v9"
    );
    assert_eq!(
        change_href(topic(), 5),
        "/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5"
    );
    let none = impact(3, None, "Cause text", None, None);
    assert_eq!(impact_part_text(&none), "Affected part: undetermined");
}

#[test]
fn a_failed_assessment_is_never_shown_as_no_impacts() {
    let mut failed = draft(1, DraftStandingWire::Current);
    failed.impacts_unavailable = true;
    let html = render(artifacts(Some(official()), vec![failed]));
    assert!(
        html.contains("<p id=\"artifact-draft-1-impacts-unavailable\" role=\"status\">Impact assessment is unavailable for this draft.</p>"),
        "{html}"
    );
    assert!(!html.contains("No recorded impacts"), "{html}");
    assert!(!html.contains("artifact-draft-1-impacts\""), "{html}");
    let ok = render(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::Current)],
    ));
    assert!(!ok.contains("unavailable for this draft"), "{ok}");
}

#[test]
fn the_status_labels_and_part_slugs_are_exact() {
    let label = |status| {
        render(artifacts(
            Some(official()),
            vec![{
                let mut d = draft(1, DraftStandingWire::ReviewNeeded);
                d.impacts = vec![impact(
                    1,
                    Some("Premises and evidence"),
                    "Cause text",
                    None,
                    Some(ArtifactImpactReconsiderationWire { number: 2, status }),
                )];
                d
            }],
        ))
    };
    assert!(
        label(ArtifactImpactReconsiderationStatusWire::Reofficialized)
            .contains("Reconsideration 2 (closed: re-officialized)")
    );
    assert!(
        label(ArtifactImpactReconsiderationStatusWire::NoChangeNeeded)
            .contains("Reconsideration 2 (closed: no change needed)")
    );
    assert_eq!(part_slug(None), "undetermined");
    assert_eq!(
        part_slug(Some("Open dissent and unresolved points")),
        "open-dissent-and-unresolved-points"
    );
}
