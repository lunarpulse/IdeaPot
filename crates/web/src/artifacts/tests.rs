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

fn basis(rendered_version: u64) -> ArtifactPartBasisWire {
    ArtifactPartBasisWire {
        rendered_version,
        topic_version: 6,
        official_version: 1,
        wording_version: 2,
        official_topic_version: 5,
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
        status: ArtifactStatusWire::Draft,
        superseded: false,
        mark: None,
        update: None,
        pending: None,
        body: (!unavailable).then(|| format!("# PRD draft\n\nBody {version}")),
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
    update: Signal<Option<Controller<UpdateArtifactWire>>>,
    update_reviewed: Signal<Option<Signal<Option<Reviewed>>>>,
    mark: Signal<Option<Controller<MarkArtifactWire>>>,
    mark_reviewed: Signal<Option<Signal<Option<Reviewed>>>>,
    /// Lost access: the records render without data.
    denied: Signal<bool>,
}

/// The records with the generation, update and mark controllers the test
/// can reach, which outlive the forms, the live re-reads and lost access,
/// as in `ArtifactRecords`.
#[component]
fn Harness(data: ArtifactsWire) -> Element {
    let mut probe = use_context::<Probe>();
    let reload_generation = (probe.reload)();
    let generate = use_controller::<GenerateArtifactWire>(reload_generation);
    let update = use_controller::<UpdateArtifactWire>(reload_generation);
    let mark = use_controller::<MarkArtifactWire>(reload_generation);
    let update_reviewed = use_signal(|| None::<Reviewed>);
    let mark_reviewed = use_signal(|| None::<Reviewed>);
    use_effect(move || probe.generate.set(Some(generate)));
    use_effect(move || probe.update.set(Some(update)));
    use_effect(move || probe.update_reviewed.set(Some(update_reviewed)));
    use_effect(move || probe.mark.set(Some(mark)));
    use_effect(move || probe.mark_reviewed.set(Some(mark_reviewed)));
    let data = (probe.live)().unwrap_or(data);
    rsx! {
        if (probe.denied)() {
            RetainedRecoveries { generate, ongenerate: move |_| {}, update, onupdate: move |_| {}, mark, onmark: move |_| {} }
        } else {
            ArtifactsBody { topic_id: topic(), data, generate, ongenerate: move |_| {}, onrecover: move |_| {},
                update, update_reviewed, onupdate: move |_| {}, onrecoverupdate: move |_| {},
                mark, mark_reviewed, onmark: move |_| {}, onrecovermark: move |_| {}
            }
        }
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
        update: Signal::new(None),
        update_reviewed: Signal::new(None),
        mark: Signal::new(None),
        mark_reviewed: Signal::new(None),
        denied: Signal::new(false),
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
    // The generation form is gone; the newest draft's own mark form is a
    // different command.
    let generate_html = html
        .split_once("<section id=\"artifact-update-section\"")
        .expect("the update section follows")
        .0;
    assert!(!generate_html.contains("<form"), "{html}");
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

// ── Update and official mark (entry 3) ─────────────────────────────────────

const DISSENT: &str = "Open dissent and unresolved points";
const PREMISES: &str = "Premises and evidence";

fn asks(parts: &[(&str, &str)], undetermined: bool) -> ArtifactPendingWire {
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

fn superseded(version: u64) -> ArtifactDraftWire {
    ArtifactDraftWire {
        superseded: true,
        ..draft(version, DraftStandingWire::Current)
    }
}

fn diff(heading: &str, regenerated: bool, changed: bool) -> ArtifactPartDiffWire {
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
fn update_and_mark_requests_declare_exactly_the_versions_read_and_the_reviewed_draft() {
    let data = artifacts(Some(official()), vec![draft(3, DraftStandingWire::Current)]);
    let source = source_of(&data);
    let update = update_request(topic(), source, 3);
    assert_eq!(
        update,
        UpdateArtifactWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            base_version: 3,
            topic_version: 6,
            official_version: 1,
            generated_version: 1,
        }
    );
    let mark = mark_request(topic(), source, 3);
    assert_eq!(
        mark,
        MarkArtifactWire {
            command_id: Uuid::nil(),
            topic_id: topic(),
            version: 3,
            topic_version: 6,
            official_version: 1,
            generated_version: 1,
        }
    );
    // Each request is the wire contract's exact key set: no part, cause or
    // text is sent; the server judges them on its own snapshot.
    for (json, named) in [
        (
            serde_json::to_string(&update).expect("serializes"),
            "base_version",
        ),
        (serde_json::to_string(&mark).expect("serializes"), "version"),
    ] {
        for key in [
            "command_id",
            "generated_version",
            named,
            "official_version",
            "topic_id",
            "topic_version",
        ] {
            assert!(json.contains(&format!("\"{key}\":")), "{key}: {json}");
        }
        assert_eq!(json.matches("\":").count(), 6, "{json}");
    }
    // The newest draft is the first one that is not superseded.
    let listed = artifacts(
        Some(official()),
        vec![draft(2, DraftStandingWire::Current), superseded(1)],
    );
    assert_eq!(newest_draft(&listed).map(|draft| draft.version), Some(2));
    let none = artifacts(Some(official()), vec![superseded(1)]);
    assert_eq!(newest_draft(&none), None);
    assert_eq!(newest_draft(&artifacts(Some(official()), vec![])), None);
}

#[test]
fn the_mark_needs_the_confirmation_of_the_exact_version_on_screen() {
    assert_eq!(
        validate_confirm(&Fields::new(), 2).map_err(|errors| errors[MARK_CONFIRM].clone()),
        Err(MARK_CONFIRM_MISSING.to_owned())
    );
    let confirmed = Fields::from([(MARK_CONFIRM.to_owned(), "2".to_owned())]);
    assert_eq!(validate_confirm(&confirmed, 2), Ok(()));
    // A confirmation given for an earlier newest draft does not carry over.
    assert!(validate_confirm(&confirmed, 3).is_err());
    assert_eq!(
        confirm_label(2),
        "I reviewed PRD draft v2 as shown and mark this exact version"
    );
    assert_eq!(mark_button(2), "Mark PRD draft v2 as an official artifact");
    assert_eq!(update_button(2), "Update PRD draft v2");
    assert_eq!(MARK_FORM, "Mark as official artifact");
    assert_eq!(UPDATE_FORM, "Update affected parts");
    assert_eq!(UPDATE_RECOVERY.label, "Retry artifact update to confirm");
    assert_eq!(
        MARK_RECOVERY.label,
        "Retry artifact official mark to confirm"
    );
}

#[test]
fn status_badges_are_independent_facts_beside_the_mark_boundary() {
    let mut newest = draft(3, DraftStandingWire::ReviewNeeded);
    newest.status = ArtifactStatusWire::OfficialMarked;
    newest.mark = Some(ArtifactMarkWire {
        marked_by: "observer".into(),
        marked_topic_version: 8,
    });
    newest.pending = Some(asks(&[(DISSENT, "A new objection")], true));
    let mut marked_before = superseded(2);
    marked_before.status = ArtifactStatusWire::OfficialMarked;
    marked_before.mark = Some(ArtifactMarkWire {
        marked_by: "a former member".into(),
        marked_topic_version: 7,
    });
    let plain = superseded(1);
    let label = |draft: &ArtifactDraftWire| {
        badges(draft)
            .into_iter()
            .map(|(_, text)| text)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        label(&newest),
        [STATUS_MARKED, REVIEW_BADGE, UNDETERMINED_BADGE]
    );
    assert_eq!(label(&marked_before), [STATUS_MARKED, STATUS_SUPERSEDED]);
    assert_eq!(label(&plain), [STATUS_DRAFT, STATUS_SUPERSEDED]);
    assert_eq!(label(&draft(1, DraftStandingWire::Current)), [STATUS_DRAFT]);
    // Input that asks for an update needs review even when the recorded
    // sources are unchanged.
    let mut asked = draft(1, DraftStandingWire::Current);
    asked.pending = Some(asks(&[(DISSENT, "A new objection")], false));
    assert_eq!(label(&asked), [STATUS_DRAFT, REVIEW_BADGE]);
    assert_eq!(STATUS_DRAFT, "Artifact status: Draft");
    assert_eq!(STATUS_MARKED, "Artifact status: Official-marked artifact");
    assert_eq!(STATUS_SUPERSEDED, "Artifact status: Superseded");
    assert_eq!(UNDETERMINED_BADGE, "Affected part: undetermined");
    assert_eq!(
        MARK_BOUNDARY,
        "Official-marked artifact is a member's artifact label, not an S-08 official decision, agreement, or fact verification."
    );
    assert_eq!(
        mark_text(newest.mark.as_ref().expect("marked")),
        "Marked as an official artifact by observer at Topic v8."
    );

    let html = render(artifacts(
        Some(official()),
        vec![newest, marked_before, plain],
    ));
    // The boundary sits beside every draft's status and once above the mark form.
    assert_eq!(
        html.matches("data-record-kind=\"mark_boundary\"").count(),
        3
    );
    assert!(html.contains("id=\"artifact-mark-boundary\""), "{html}");
    assert_in_order(
        &html,
        &[
            "PRD draft v3",
            "<ul id=\"artifact-draft-3-status\"",
            "data-badge=\"official_marked\"",
            "Artifact status: Official-marked artifact",
            "data-badge=\"review_needed\"",
            "Review needed</li>",
            "data-badge=\"undetermined\"",
            "Affected part: undetermined</li>",
            "artifact label, not an S-08 official decision, agreement, or fact verification.",
            "Marked as an official artifact by observer at Topic v8.",
            "Draft — not official content",
            "the artifact status above is recorded separately.",
            "Review needed — sources changed since generation.",
            "<section id=\"artifact-draft-3-pending\"",
            PENDING_UNDETERMINED,
            "Affected part: Open dissent and unresolved points",
            "Cause: A new objection",
            "PRD draft v2",
            "Artifact status: Official-marked artifact",
            "Artifact status: Superseded",
            "Marked as an official artifact by a former member at Topic v7.",
            "PRD draft v1",
            "Artifact status: Draft",
            "Artifact status: Superseded",
        ],
    );
    // Only the newest draft says what the current input asks of it.
    assert_eq!(html.matches("data-record-kind=\"pending_part\"").count(), 1);
    assert!(!html.contains("artifact-draft-2-pending"), "{html}");
    // A marked newest draft offers no mark form.
    assert!(
        html.contains(&format!("<p id=\"artifact-mark-none\">{MARK_NONE}</p>")),
        "{html}"
    );
    assert!(
        !html.contains("<summary>Mark as official artifact</summary>"),
        "{html}"
    );
}

#[test]
fn an_updated_draft_shows_its_base_every_part_and_the_exact_before_and_after() {
    let mut updated = draft(2, DraftStandingWire::Current);
    updated.update = Some(ArtifactUpdateWire {
        base_version: 1,
        diff_hidden: false,
        parts: vec![
            diff("Official decision", false, false),
            diff(PREMISES, true, false),
            diff(DISSENT, true, true),
        ],
    });
    // Only the premises part was rendered again; the others keep draft 1's.
    updated.sections[0].basis = basis(1);
    updated.sections[2].basis = basis(1);
    let html = render(artifacts(Some(official()), vec![updated, superseded(1)]));
    assert_in_order(
        &html,
        &[
            "PRD draft v2",
            "<pre id=\"artifact-draft-2-body\"",
            "<section id=\"artifact-draft-2-update\"",
            "Comparison with the base draft",
            "<p id=\"artifact-draft-2-update-base\" data-record-kind=\"update_base\">Based on draft 1</p>",
            "<ol id=\"artifact-draft-2-parts\"",
            "data-part=\"official-decision\" data-part-change=\"unchanged\" data-part-regenerated=\"false\"",
            "Official decision",
            "Unchanged",
            PART_KEPT,
            "data-part=\"premises-and-evidence\" data-part-change=\"unchanged\" data-part-regenerated=\"true\"",
            "Unchanged",
            "Cause: Cause of Premises and evidence",
            "Before",
            "Before of Premises and evidence",
            "After",
            "After of Premises and evidence",
            "data-part=\"open-dissent-and-unresolved-points\" data-part-change=\"changed\" data-part-regenerated=\"true\"",
            "Changed",
            "Cause: Cause of Open dissent and unresolved points",
            "data-side=\"before\"",
            "Before of Open dissent and unresolved points",
            "data-side=\"after\"",
            "After of Open dissent and unresolved points",
            "Lineage",
            "Official decision",
            "Rendered in draft 1, judged at topic version 6",
            "Premises and evidence",
            "Rendered in draft 2, judged at topic version 6",
            "Unconfirmed",
            "Rendered in draft 1, judged at topic version 6",
            "PRD draft v1",
        ],
    );
    // A part that was not rendered again carries no before or after text.
    assert_eq!(html.matches("data-side=\"before\"").count(), 2);
    assert_eq!(html.matches("data-side=\"after\"").count(), 2);
    // Each part states its own basis: the copied part keeps draft 1's.
    assert_eq!(
        html.matches("Rendered in draft 1, judged at topic version 6")
            .count(),
        2 + 3
    );
    // A draft generated whole has no comparison.
    assert!(!html.contains("artifact-draft-1-update"), "{html}");

    let mut hidden = draft(2, DraftStandingWire::Current);
    hidden.update = Some(ArtifactUpdateWire {
        base_version: 1,
        diff_hidden: true,
        parts: vec![],
    });
    let html = render(artifacts(Some(official()), vec![hidden]));
    assert!(
        html.contains(
            "<p id=\"artifact-draft-2-update-hidden\" role=\"status\">Comparison unavailable</p>"
        ),
        "{html}"
    );
    assert!(html.contains("Based on draft 1"), "{html}");
    for absent in ["data-side=", "artifact-draft-2-parts", "Before of"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn the_newest_draft_offers_closed_update_and_mark_forms_that_name_its_exact_version() {
    let mut newest = draft(2, DraftStandingWire::ReviewNeeded);
    newest.pending = Some(asks(&[(DISSENT, "A new objection")], false));
    let html = render(artifacts(Some(official()), vec![newest, superseded(1)]));
    assert_in_order(
        &html,
        &[
            "<h2 id=\"artifact-generate-heading\"",
            "<h2 id=\"artifact-update-heading\"",
            "<details",
            "<summary>Update affected parts</summary>",
            "<p id=\"artifact-update-help\">",
            "<form aria-label=\"Update affected parts\" aria-describedby=\"artifact-update-help\"",
            "Update PRD draft v2</button>",
            "<h2 id=\"artifact-mark-heading\"",
            "<p id=\"artifact-mark-boundary\">",
            "<details",
            "<summary>Mark as official artifact</summary>",
            "<form aria-label=\"Mark as official artifact\" aria-describedby=\"artifact-mark-help\"",
            "type=\"checkbox\"",
            "I reviewed PRD draft v2 as shown and mark this exact version",
            "Mark PRD draft v2 as an official artifact</button>",
            "<h2 id=\"artifact-panel-heading\"",
        ],
    );
    assert!(!html.contains("<details open"), "{html}");
    assert!(!html.contains("artifact-update-none"), "{html}");
    // A newest draft nothing asks of has no update form; one whose text
    // cannot be shown has no mark form.
    let html = render(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::Current)],
    ));
    assert!(
        html.contains(&format!("<p id=\"artifact-update-none\">{UPDATE_NONE}</p>")),
        "{html}"
    );
    assert!(
        html.contains("<summary>Mark as official artifact</summary>"),
        "{html}"
    );
    let html = render(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::SourceUnavailable)],
    ));
    assert!(html.contains("artifact-mark-none"), "{html}");
    assert!(
        !html.contains("<summary>Mark as official artifact</summary>"),
        "{html}"
    );
    assert!(
        !html.contains("<summary>Update affected parts</summary>"),
        "{html}"
    );
    // An undetermined scope still offers both forms: the server refuses
    // them in its own wording.
    let mut undetermined = draft(1, DraftStandingWire::ReviewNeeded);
    undetermined.pending = Some(asks(&[], true));
    let html = render(artifacts(Some(official()), vec![undetermined]));
    assert!(
        html.contains("<summary>Update affected parts</summary>"),
        "{html}"
    );
    assert!(html.contains(PENDING_UNDETERMINED), "{html}");
    assert!(!html.contains("artifact-draft-1-pending-parts"), "{html}");
}

#[test]
fn an_unknown_update_keeps_its_byte_identical_request_and_reviewed_baseline_through_live_reads_and_a_reload(
) {
    let mut first = draft(1, DraftStandingWire::ReviewNeeded);
    first.pending = Some(asks(&[(DISSENT, "Objection 1 was raised.")], false));
    let data = artifacts(Some(official()), vec![first.clone()]);
    let mut dom = dom_of(data.clone());
    let probe = probe(&mut dom);
    let update = dom.in_runtime(|| *probe.update.peek()).expect("mounted");
    let reviewed = dom
        .in_runtime(|| *probe.update_reviewed.peek())
        .expect("mounted");
    let sent = dom.in_runtime(|| {
        let sent = submit_reviewed(
            update,
            reviewed,
            update_request(topic(), source_of(&data), 1),
            &first,
        )
        .expect("sent");
        update.sending();
        assert_eq!(
            update.settle::<UpdateArtifactResultWire>(Err(offline()), UPDATE_CONFLICT),
            None
        );
        sent
    });
    assert_ne!(sent.command_id, Uuid::nil());
    let bytes = serde_json::to_string(&sent).expect("serializes");
    let baseline = Reviewed {
        command_id: sent.command_id,
        version: 1,
        parts: vec![ArtifactPendingPartWire {
            heading: DISSENT.into(),
            causes: vec!["Objection 1 was raised.".into()],
        }],
        undetermined: false,
    };
    dom.in_runtime(|| assert_eq!(*reviewed.read(), Some(baseline.clone())));
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
        &html,
        &[
            "<h2 id=\"artifact-update-heading\"",
            "<section id=\"artifact-update-reviewed\"",
            "Your retained request is for PRD draft v1 as you reviewed it.",
            "Affected part: Open dissent and unresolved points",
            "Cause: Objection 1 was raised.",
            &format!("<p id=\"artifact-update-error\" role=\"alert\" class=\"mt-4\">{UPDATE_UNKNOWN}</p>"),
            "<button id=\"artifact-update-recovery\" type=\"button\"",
            "Retry artifact update to confirm</button>",
            "<h2 id=\"artifact-mark-heading\"",
        ],
    );
    assert!(
        !html.contains("<summary>Update affected parts</summary>"),
        "{html}"
    );
    assert!(
        !html.contains(&sent.command_id.to_string()),
        "no identifier in the DOM"
    );

    // The lost update was committed and another change landed: the live read
    // replaces the newest draft and what it asks; a reload follows. Neither
    // the request nor its baseline moves.
    let mut second = draft(2, DraftStandingWire::ReviewNeeded);
    second.pending = Some(asks(&[(PREMISES, "Material 2 was registered.")], false));
    let mut next = artifacts(Some(official()), vec![second.clone(), superseded(1)]);
    next.topic_version = 8;
    dom.in_runtime(|| {
        let mut live = probe.live;
        live.set(Some(next.clone()));
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
        &html,
        &[
            "Your retained request is for PRD draft v1 as you reviewed it.",
            "Cause: Objection 1 was raised.",
            "Retry artifact update to confirm</button>",
            "<section id=\"artifact-draft-2-pending\"",
            "Affected part: Premises and evidence",
            "Cause: Material 2 was registered.",
        ],
    );
    assert!(
        !html.contains("<summary>Update affected parts</summary>"),
        "{html}"
    );
    dom.in_runtime(|| {
        assert_eq!(update.retry.read().request.as_ref(), Some(&sent));
        assert_eq!(
            *reviewed.read(),
            Some(baseline.clone()),
            "the baseline stays"
        );
        // No other update can be built while the outcome is unknown.
        assert_eq!(
            submit_reviewed(
                update,
                reviewed,
                update_request(topic(), source_of(&next), 2),
                &second
            ),
            None
        );
        assert_eq!(*reviewed.read(), Some(baseline.clone()));
        let again = update.recover().expect("the retained request");
        assert_eq!(
            serde_json::to_string(&again).expect("serializes"),
            bytes,
            "byte-identical"
        );
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("Confirming artifact update…</button>"),
        "{html}"
    );
    assert!(
        html.contains("Your retained request is for PRD draft v1"),
        "{html}"
    );

    // Only a definitive conflict forgets the identity and its baseline, at
    // the next reload; the newest draft is then reviewed again.
    dom.in_runtime(|| {
        assert_eq!(
            update.settle::<UpdateArtifactResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                UPDATE_CONFLICT
            ),
            None
        );
        let mut reload = probe.reload;
        reload += 1;
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("artifact-update-reviewed"), "{html}");
    assert!(
        html.contains("<summary>Update affected parts</summary>"),
        "{html}"
    );
    dom.in_runtime(|| {
        assert_eq!(update.retry.read().request, None);
        let renewed = submit_reviewed(
            update,
            reviewed,
            update_request(topic(), source_of(&next), 2),
            &second,
        )
        .expect("a new command");
        assert_ne!(renewed.command_id, sent.command_id);
        assert_eq!(renewed.base_version, 2);
        assert_eq!(
            reviewed
                .read()
                .as_ref()
                .map(|baseline| (baseline.command_id, baseline.version)),
            Some((renewed.command_id, 2))
        );
        // A confirmed result clears the request.
        assert_eq!(
            update.settle::<UpdateArtifactResultWire>(
                Ok(UpdateArtifactResultWire {
                    version: 3,
                    cursor: "c".into()
                }),
                UPDATE_CONFLICT
            ),
            Some(UpdateArtifactResultWire {
                version: 3,
                cursor: "c".into()
            })
        );
        assert_eq!(update.retry.read().request, None);
        assert_eq!(
            retained_reviewed(&update.retry.read(), reviewed.read().as_ref()),
            None
        );
    });
}

#[test]
fn an_unknown_mark_keeps_its_recovery_when_access_is_lost_and_shows_no_protected_text() {
    let newest = draft(2, DraftStandingWire::Current);
    let data = artifacts(Some(official()), vec![newest.clone(), superseded(1)]);
    let mut dom = dom_of(data.clone());
    let probe = probe(&mut dom);
    let mark = dom.in_runtime(|| *probe.mark.peek()).expect("mounted");
    let reviewed = dom
        .in_runtime(|| *probe.mark_reviewed.peek())
        .expect("mounted");
    let sent = dom.in_runtime(|| {
        let sent = submit_reviewed(
            mark,
            reviewed,
            mark_request(topic(), source_of(&data), 2),
            &newest,
        )
        .expect("sent");
        mark.sending();
        assert_eq!(
            mark.settle::<MarkArtifactResultWire>(Err(offline()), MARK_CONFLICT),
            None
        );
        sent
    });
    let bytes = serde_json::to_string(&sent).expect("serializes");
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
        &html,
        &[
            "<h2 id=\"artifact-mark-heading\"",
            "<section id=\"artifact-mark-reviewed\"",
            "Your retained request is for PRD draft v2 as you reviewed it.",
            &format!(
                "<p id=\"artifact-mark-error\" role=\"alert\" class=\"mt-4\">{MARK_UNKNOWN}</p>"
            ),
            "Retry artifact official mark to confirm</button>",
        ],
    );
    assert!(
        !html.contains("<summary>Mark as official artifact</summary>"),
        "{html}"
    );

    // Access is lost: every protected text goes at once, the recovery stays.
    dom.in_runtime(|| {
        let mut denied = probe.denied;
        denied.set(true);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("<button id=\"artifact-mark-recovery\" type=\"button\""),
        "{html}"
    );
    assert!(html.contains(MARK_UNKNOWN), "{html}");
    for absent in [
        "Body 2",
        "PRD draft v",
        "Lineage",
        "Affected part",
        "Your retained request",
        "Official decision",
        "Archive folders",
        "artifact-update-recovery",
        "artifact-generate-recovery",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    dom.in_runtime(|| {
        let again = mark.recover().expect("the retained request");
        assert_eq!(
            serde_json::to_string(&again).expect("serializes"),
            bytes,
            "byte-identical"
        );
        // The server refuses a member who lost the topic.
        assert_eq!(
            mark.settle::<MarkArtifactResultWire>(
                Err(ServerFnError::new("not found")),
                MARK_CONFLICT
            ),
            None
        );
        assert!(!mark.retry.read().unknown);
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains("<p id=\"artifact-mark-error\" role=\"alert\">Topic unavailable</p>"),
        "{html}"
    );
    assert!(!html.contains("artifact-mark-recovery"), "{html}");
}

#[test]
fn update_and_mark_failures_keep_the_servers_refusals_and_their_own_conflict_lines() {
    let data = artifacts(Some(official()), vec![draft(1, DraftStandingWire::Current)]);
    let mut dom = dom_of(data.clone());
    let probe = probe(&mut dom);
    let mark = dom.in_runtime(|| *probe.mark.peek()).expect("mounted");
    let reviewed = dom
        .in_runtime(|| *probe.mark_reviewed.peek())
        .expect("mounted");
    let newest = data.drafts[0].clone();
    let not_related = "Only related members can mark an artifact version as official.";
    let first = dom.in_runtime(|| {
        let first = submit_reviewed(
            mark,
            reviewed,
            mark_request(topic(), source_of(&data), 1),
            &newest,
        )
        .expect("sent");
        assert_eq!(
            mark.settle::<MarkArtifactResultWire>(
                Err(ServerFnError::new(not_related)),
                MARK_CONFLICT
            ),
            None
        );
        // A refusal keeps the request: the same read sends the same command.
        let again = submit_reviewed(
            mark,
            reviewed,
            mark_request(topic(), source_of(&data), 1),
            &newest,
        )
        .expect("sent");
        assert_eq!(again, first);
        assert_eq!(
            mark.settle::<MarkArtifactResultWire>(
                Err(ServerFnError::new(crate::command::CONFLICT)),
                MARK_CONFLICT
            ),
            None
        );
        first
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(
        html.contains(&format!(
            "<p id=\"artifact-mark-error\" role=\"alert\">{MARK_CONFLICT}</p>"
        )),
        "{html}"
    );
    // A settled refusal shows no retained baseline.
    assert!(!html.contains("artifact-mark-reviewed"), "{html}");
    assert_ne!(first.command_id, Uuid::nil());
    assert_eq!(
        UPDATE_CONFLICT,
        "Not updated: the topic, its official content or the drafts changed. Reload the artifacts and review the newest draft again."
    );
    assert_eq!(
        updated_text(&UpdateArtifactResultWire {
            version: 4,
            cursor: "c".into()
        }),
        "PRD draft v4 created by the update."
    );
    assert_eq!(
        marked_text(&MarkArtifactResultWire {
            version: 4,
            cursor: "c".into()
        }),
        "PRD draft v4 marked as an official artifact."
    );
}

#[test]
fn a_retained_baseline_shows_nothing_protected_once_its_draft_is_unavailable() {
    let mut first = draft(1, DraftStandingWire::ReviewNeeded);
    first.pending = Some(asks(&[(DISSENT, "Objection 1 was raised.")], true));
    let data = artifacts(Some(official()), vec![first.clone()]);
    let mut dom = dom_of(data.clone());
    let probe = probe(&mut dom);
    let update = dom.in_runtime(|| *probe.update.peek()).expect("mounted");
    let reviewed = dom
        .in_runtime(|| *probe.update_reviewed.peek())
        .expect("mounted");
    let sent = dom.in_runtime(|| {
        let sent = submit_reviewed(
            update,
            reviewed,
            update_request(topic(), source_of(&data), 1),
            &first,
        )
        .expect("sent");
        update.sending();
        assert_eq!(
            update.settle::<UpdateArtifactResultWire>(Err(offline()), UPDATE_CONFLICT),
            None
        );
        sent
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    assert!(html.contains("Cause: Objection 1 was raised."), "{html}");
    assert!(html.contains(UNDETERMINED_BADGE), "{html}");
    // The source is withdrawn: the reviewed draft reads unavailable.
    let mut gone = draft(1, DraftStandingWire::SourceUnavailable);
    gone.body = None;
    gone.sections = Vec::new();
    dom.in_runtime(|| {
        let mut live = probe.live;
        live.set(Some(artifacts(Some(official()), vec![gone.clone()])));
    });
    settle_dom(&mut dom);
    let html = dioxus_ssr::render(&dom);
    for protected in [
        "Cause: Objection 1 was raised.",
        "Affected part: Open dissent and unresolved points",
        "Objection 1 was raised.",
    ] {
        assert!(!html.contains(protected), "{protected}: {html}");
    }
    assert!(
        html.contains("Your retained request is for PRD draft v1 as you reviewed it."),
        "{html}"
    );
    assert!(
        html.contains("data-record-kind=\"reviewed_unavailable\""),
        "{html}"
    );
    assert!(
        html.contains("Retry artifact update to confirm</button>"),
        "{html}"
    );
    // The request and its baseline are still kept for the exact retry.
    dom.in_runtime(|| {
        assert_eq!(update.retry.read().request.as_ref(), Some(&sent));
        assert_eq!(
            reviewed
                .read()
                .as_ref()
                .map(|baseline| baseline.parts.len()),
            Some(1)
        );
        let again = update.recover().expect("the retained request");
        assert_eq!(
            serde_json::to_string(&again).unwrap(),
            serde_json::to_string(&sent).unwrap()
        );
    });
}

#[test]
fn a_superseded_draft_with_a_recorded_impact_keeps_its_review_needed_badge() {
    let mut old = superseded(1);
    old.impacts = vec![impact(
        1,
        Some(PREMISES),
        "Invariant 1 was revised: version 1 → 2.",
        None,
        None,
    )];
    let labels = badges(&old)
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>();
    assert_eq!(labels, [STATUS_DRAFT, STATUS_SUPERSEDED, REVIEW_BADGE]);
    assert_eq!(
        badges(&superseded(2))
            .into_iter()
            .map(|(_, text)| text)
            .collect::<Vec<_>>(),
        [STATUS_DRAFT, STATUS_SUPERSEDED]
    );
}

#[test]
fn a_topic_without_a_draft_says_so_instead_of_naming_a_newest_draft() {
    let html = render(artifacts(Some(official()), vec![]));
    assert!(html.contains("id=\"artifact-update-no-draft\""), "{html}");
    assert!(html.contains("id=\"artifact-mark-no-draft\""), "{html}");
    assert_eq!(html.matches(NO_DRAFT).count(), 2, "{html}");
    assert!(!html.contains(UPDATE_NONE), "{html}");
    assert!(!html.contains(MARK_NONE), "{html}");
    // With a draft nothing is asked of, the earlier wording stays.
    let html = render(artifacts(
        Some(official()),
        vec![draft(1, DraftStandingWire::Current)],
    ));
    assert!(
        html.contains(UPDATE_NONE) && !html.contains(NO_DRAFT),
        "{html}"
    );
}
