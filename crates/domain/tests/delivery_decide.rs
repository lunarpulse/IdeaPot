// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Delivery decisions and the delivery-stream fold: every refusal of
//! `decide_export` and `decide_confirm_delivery`, the order the checks run in,
//! the delivery-day arithmetic, and `evolve` over valid and invalid streams.
use ideapot_domain::{
    access::TopicAccessFacts, artifact::generated::GeneratedArtifactKind,
    client_relay::SOURCE_TIME_LEEWAY_MICROS, delivery::*, topic::ContentRef,
};
use ideapot_kernel::Uuid;
use std::collections::BTreeSet;

const TOPIC: Uuid = Uuid::from_u128(1);
const OTHER_TOPIC: Uuid = Uuid::from_u128(2);
const EXPORTER: Uuid = Uuid::from_u128(11);
const CONFIRMER: Uuid = Uuid::from_u128(12);
const OUTSIDER: Uuid = Uuid::from_u128(15);
const SHA: &str = "b28f5d30a1c94e7766d0f3c82e1b45a9d7f06c3e8a512b94c0d7e3f1a6b8e1d6";
const OTHER_SHA: &str = "0000000000000000000000000000000000000000000000000000000000000001";
const DAY: i64 = 86_400_000_000;
const HOUR: i64 = 3_600_000_000;
/// 2024-06-26T00:00:00Z.
const D0: i64 = 1_719_360_000_000_000;
/// The export is recorded at 10:00 UTC on `D0`.
const EXPORTED_AT: i64 = D0 + 10 * HOUR;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: TOPIC,
        members: BTreeSet::from([EXPORTER, CONFIRMER]),
        related: BTreeSet::from([OUTSIDER]),
        version: 9,
    }
}

fn meaning(meaning: u64, version: u64) -> ExportedMeaning {
    ExportedMeaning { meaning, version }
}

fn official(official_version: u64) -> ExportedItem {
    ExportedItem::OfficialRecord {
        official_version,
        official_event_id: id(100),
    }
}

fn draft(kind: GeneratedArtifactKind, version: u64) -> ExportedItem {
    ExportedItem::ArtifactDraft {
        kind,
        version,
        draft_event_id: id(101),
    }
}

fn concept(concept: u64, meanings: Vec<ExportedMeaning>) -> ExportedItem {
    ExportedItem::Concept { concept, meanings }
}

fn relation(relation: u64, version: u64) -> ExportedItem {
    ExportedItem::Relation { relation, version }
}

fn input(event: u128, content: Option<ContentRef>) -> ExportInput {
    ExportInput {
        event_id: id(event),
        content,
    }
}

fn command() -> ExportHandoff {
    ExportHandoff {
        topic_id: TOPIC,
        exported_by: EXPORTER,
        schema_version: EXPORT_SCHEMA_VERSION,
        bundle_sha256: SHA.to_owned(),
        bundle: r(20),
        target: r(21),
        purpose: r(22),
        items: vec![
            official(2),
            draft(GeneratedArtifactKind::Prd, 3),
            concept(4, vec![meaning(5, 1), meaning(7, 2)]),
            relation(6, 1),
        ],
        inputs: vec![
            input(100, Some(r(30))),
            input(101, None),
            input(101, Some(r(31))),
        ],
    }
}

/// The event `command()` records as export `export`.
fn exported(export: u64) -> HandoffExported {
    let command = command();
    HandoffExported {
        export,
        topic_id: command.topic_id,
        exported_by: command.exported_by,
        topic_version: 9,
        schema_version: command.schema_version,
        bundle_sha256: command.bundle_sha256,
        bundle: command.bundle,
        target: command.target,
        purpose: command.purpose,
        items: command.items,
        inputs: command.inputs,
    }
}

fn export_event(export: u64) -> DeliveryEvent {
    DeliveryEvent::HandoffExported(exported(export))
}

/// Header event id of export `export` in the streams these tests fold.
fn export_event_id(export: u64) -> Uuid {
    id(200 + u128::from(export))
}

fn confirmed(delivery: u64, export: u64, delivered_on_micros: i64) -> HandoffDeliveryConfirmed {
    HandoffDeliveryConfirmed {
        delivery,
        export,
        export_event_id: export_event_id(export),
        topic_id: TOPIC,
        bundle_sha256: SHA.to_owned(),
        confirmed_by: CONFIRMER,
        delivered_on_micros,
        topic_version: 9,
    }
}

fn delivery_event(delivery: u64, export: u64, delivered_on_micros: i64) -> DeliveryEvent {
    DeliveryEvent::HandoffDeliveryConfirmed(confirmed(delivery, export, delivered_on_micros))
}

/// A stream with `exports` exports, each recorded at `EXPORTED_AT`.
fn exported_state(exports: u64) -> DeliveryState {
    let mut state = DeliveryState::default();
    for export in 1..=exports {
        evolve(
            &mut state,
            export_event_id(export),
            EXPORTED_AT,
            &export_event(export),
        )
        .expect("a valid export folds");
    }
    state
}

fn confirm(export: u64, delivered_on_micros: i64, recorded_at_micros: i64) -> ConfirmDelivery {
    ConfirmDelivery {
        topic_id: TOPIC,
        confirmed_by: CONFIRMER,
        export,
        delivered_on_micros,
        recorded_at_micros,
    }
}

fn export_with(change: impl FnOnce(&mut ExportHandoff)) -> Result<HandoffExported, DeliveryError> {
    let mut command = command();
    change(&mut command);
    decide_export(&facts(), &DeliveryState::default(), command)
}

/// Folds `event` and asserts that a rejection leaves the state exactly as it
/// was.
fn fold(
    state: &mut DeliveryState,
    event_id: Uuid,
    recorded_at_micros: i64,
    event: &DeliveryEvent,
) -> Result<(), DeliveryError> {
    let before = state.clone();
    let result = evolve(state, event_id, recorded_at_micros, event);
    if result.is_err() {
        assert_eq!(*state, before, "a rejected event changed the state");
    }
    result
}

// ---------------------------------------------------------------- export

#[test]
fn a_member_exports_with_the_next_number_and_the_topic_version_of_the_facts() {
    let first = decide_export(&facts(), &DeliveryState::default(), command()).expect("exports");
    assert_eq!(first, exported(1));

    let second = decide_export(&facts(), &exported_state(1), command()).expect("exports again");
    assert_eq!(second.export, 2);
    assert_eq!(second.topic_version, 9);

    let mut later = facts();
    later.version = 14;
    let third = decide_export(&later, &exported_state(2), command()).expect("exports");
    assert_eq!(third.export, 3);
    assert_eq!(third.topic_version, 14);
    assert_eq!(third.exported_by, EXPORTER);
}

#[test]
fn any_current_member_may_export() {
    let mut command = command();
    command.exported_by = CONFIRMER;
    let event = decide_export(&facts(), &DeliveryState::default(), command).expect("exports");
    assert_eq!(event.exported_by, CONFIRMER);
}

#[test]
fn a_non_member_a_related_viewer_and_another_topic_are_not_members() {
    for who in [OUTSIDER, id(99)] {
        assert_eq!(
            export_with(|command| command.exported_by = who),
            Err(DeliveryError::NotMember)
        );
    }
    assert_eq!(
        export_with(|command| command.topic_id = OTHER_TOPIC),
        Err(DeliveryError::NotMember),
        "a command naming another topic than the facts is refused"
    );
}

#[test]
fn membership_is_checked_before_the_command_shape() {
    assert_eq!(
        export_with(|command| {
            command.exported_by = OUTSIDER;
            command.schema_version = 2;
            command.bundle_sha256 = "x".to_owned();
            command.items.clear();
            command.bundle = command.target.clone();
        }),
        Err(DeliveryError::NotMember)
    );
}

#[test]
fn export_checks_run_schema_digest_items_inputs_references_in_that_order() {
    let bad_inputs = vec![input(5, None), input(5, None)];
    assert_eq!(
        export_with(|command| {
            command.schema_version = 2;
            command.bundle_sha256 = "x".to_owned();
            command.items.clear();
            command.inputs = bad_inputs.clone();
            command.bundle = command.target.clone();
        }),
        Err(DeliveryError::InvalidSchema)
    );
    assert_eq!(
        export_with(|command| {
            command.bundle_sha256 = "x".to_owned();
            command.items.clear();
            command.inputs = bad_inputs.clone();
            command.bundle = command.target.clone();
        }),
        Err(DeliveryError::InvalidDigest)
    );
    assert_eq!(
        export_with(|command| {
            command.items.clear();
            command.inputs = bad_inputs.clone();
            command.bundle = command.target.clone();
        }),
        Err(DeliveryError::InvalidItems)
    );
    assert_eq!(
        export_with(|command| {
            command.inputs = bad_inputs.clone();
            command.bundle = command.target.clone();
        }),
        Err(DeliveryError::TooManyInputs)
    );
    assert_eq!(
        export_with(|command| command.bundle = command.target.clone()),
        Err(DeliveryError::InvalidReference)
    );
}

#[test]
fn only_schema_version_one_is_recorded() {
    assert_eq!(EXPORT_SCHEMA_VERSION, 1);
    for version in [0, 2, u32::MAX] {
        assert_eq!(
            export_with(|command| command.schema_version = version),
            Err(DeliveryError::InvalidSchema),
            "schema {version}"
        );
    }
}

#[test]
fn the_digest_is_exactly_sixty_four_lower_case_hex_characters() {
    assert!(is_sha256_hex(SHA));
    let bad = [
        String::new(),
        SHA[..63].to_owned(),
        format!("{SHA}0"),
        SHA.to_uppercase(),
        format!("{}A", &SHA[..63]),
        format!("{}g", &SHA[..63]),
        format!("{} ", &SHA[..63]),
        format!("0x{}", &SHA[..62]),
    ];
    for sha in bad {
        assert!(!is_sha256_hex(&sha), "{sha:?} is not a digest");
        assert_eq!(
            export_with(|command| command.bundle_sha256 = sha.clone()),
            Err(DeliveryError::InvalidDigest),
            "{sha:?}"
        );
    }
}

#[test]
fn items_are_one_to_thirty_two() {
    assert_eq!(
        export_with(|command| command.items.clear()),
        Err(DeliveryError::InvalidItems)
    );
    let many: Vec<_> = (1..=33).map(|n| concept(n, vec![meaning(1, 1)])).collect();
    assert_eq!(
        export_with(|command| command.items = many.clone()),
        Err(DeliveryError::InvalidItems)
    );
    let event = export_with(|command| command.items = many[..32].to_vec()).expect("32 items");
    assert_eq!(event.items.len(), 32);
    assert_eq!(event.items, many[..32].to_vec());
}

#[test]
fn items_are_strictly_in_the_bundle_order() {
    use GeneratedArtifactKind::{Architecture, Epic, Prd, Story, Ux};
    let full = vec![
        official(1),
        draft(Prd, 1),
        draft(Ux, 1),
        draft(Architecture, 1),
        draft(Epic, 1),
        draft(Story, 1),
        concept(1, vec![meaning(1, 1)]),
        concept(2, vec![meaning(1, 1)]),
        relation(1, 1),
        relation(2, 1),
    ];
    assert_eq!(
        export_with(|command| command.items = full.clone())
            .expect("the full order")
            .items,
        full
    );

    let refused: Vec<(&str, Vec<ExportedItem>)> = vec![
        ("official twice", vec![official(1), official(2)]),
        (
            "the same draft kind twice",
            vec![draft(Prd, 1), draft(Prd, 2)],
        ),
        (
            "drafts out of kind order",
            vec![draft(Ux, 1), draft(Prd, 1)],
        ),
        (
            "draft before the official record",
            vec![draft(Prd, 1), official(1)],
        ),
        (
            "the same concept twice",
            vec![
                concept(1, vec![meaning(1, 1)]),
                concept(1, vec![meaning(2, 1)]),
            ],
        ),
        (
            "concepts out of number order",
            vec![
                concept(2, vec![meaning(1, 1)]),
                concept(1, vec![meaning(1, 1)]),
            ],
        ),
        (
            "a relation before a concept",
            vec![relation(1, 1), concept(1, vec![meaning(1, 1)])],
        ),
        (
            "the same relation twice",
            vec![relation(1, 1), relation(1, 2)],
        ),
        (
            "relations out of number order",
            vec![relation(2, 1), relation(1, 1)],
        ),
        (
            "a concept before a draft",
            vec![concept(1, vec![meaning(1, 1)]), draft(Prd, 1)],
        ),
    ];
    for (why, items) in refused {
        assert_eq!(
            export_with(|command| command.items = items.clone()),
            Err(DeliveryError::InvalidItems),
            "{why}"
        );
    }
}

#[test]
fn an_item_naming_nothing_or_version_zero_is_refused() {
    let refused: Vec<(&str, ExportedItem)> = vec![
        ("official version 0", official(0)),
        ("draft version 0", draft(GeneratedArtifactKind::Story, 0)),
        ("concept 0", concept(0, vec![meaning(1, 1)])),
        ("concept without meanings", concept(1, Vec::new())),
        ("meaning 0", concept(1, vec![meaning(0, 1)])),
        ("meaning version 0", concept(1, vec![meaning(1, 0)])),
        ("relation 0", relation(0, 1)),
        ("relation version 0", relation(1, 0)),
    ];
    for (why, item) in refused {
        assert_eq!(
            export_with(|command| command.items = vec![item.clone()]),
            Err(DeliveryError::InvalidItems),
            "{why}"
        );
    }
}

#[test]
fn concept_meanings_are_strictly_ascending_by_number() {
    let ok = concept(1, vec![meaning(1, 3), meaning(2, 1), meaning(9, 2)]);
    assert!(export_with(|command| command.items = vec![ok.clone()]).is_ok());
    for meanings in [
        vec![meaning(2, 1), meaning(1, 1)],
        vec![meaning(1, 1), meaning(1, 1)],
        vec![meaning(1, 1), meaning(1, 2)],
    ] {
        assert_eq!(
            export_with(|command| command.items = vec![concept(1, meanings.clone())]),
            Err(DeliveryError::InvalidItems),
            "{meanings:?}"
        );
    }
}

#[test]
fn inputs_are_strictly_ascending_and_at_most_2048() {
    assert_eq!(MAX_EXPORT_INPUTS, 2048);
    let many: Vec<_> = (1..=2049).map(|n| input(n, None)).collect();
    let event = export_with(|command| command.inputs = many[..2048].to_vec()).expect("2048 inputs");
    assert_eq!(event.inputs.len(), 2048);
    assert_eq!(
        export_with(|command| command.inputs = many.clone()),
        Err(DeliveryError::TooManyInputs)
    );

    // `None` sorts before any content of the same event; contents by id, then
    // version.
    let ordered = vec![
        input(1, None),
        input(1, Some(r(5))),
        input(
            1,
            Some(ContentRef {
                content_id: id(5),
                version: 2,
            }),
        ),
        input(1, Some(r(6))),
        input(2, None),
    ];
    assert_eq!(
        export_with(|command| command.inputs = ordered.clone())
            .expect("ordered inputs")
            .inputs,
        ordered
    );

    let refused: Vec<(&str, Vec<ExportInput>)> = vec![
        ("events out of order", vec![input(2, None), input(1, None)]),
        ("the same input twice", vec![input(1, None), input(1, None)]),
        (
            "the same content input twice",
            vec![input(1, Some(r(5))), input(1, Some(r(5)))],
        ),
        (
            "content before the bare event",
            vec![input(1, Some(r(5))), input(1, None)],
        ),
        (
            "contents out of order",
            vec![input(1, Some(r(6))), input(1, Some(r(5)))],
        ),
    ];
    for (why, inputs) in refused {
        assert_eq!(
            export_with(|command| command.inputs = inputs.clone()),
            Err(DeliveryError::TooManyInputs),
            "{why}"
        );
    }
}

#[test]
fn bundle_target_and_purpose_are_first_versions_of_three_distinct_texts() {
    let second = |n| ContentRef {
        content_id: id(n),
        version: 2,
    };
    let zeroth = |n| ContentRef {
        content_id: id(n),
        version: 0,
    };
    let refused: Vec<(&str, ExportHandoff)> = vec![
        (
            "bundle v2",
            ExportHandoff {
                bundle: second(20),
                ..command()
            },
        ),
        (
            "target v2",
            ExportHandoff {
                target: second(21),
                ..command()
            },
        ),
        (
            "purpose v2",
            ExportHandoff {
                purpose: second(22),
                ..command()
            },
        ),
        (
            "bundle v0",
            ExportHandoff {
                bundle: zeroth(20),
                ..command()
            },
        ),
        (
            "target v0",
            ExportHandoff {
                target: zeroth(21),
                ..command()
            },
        ),
        (
            "purpose v0",
            ExportHandoff {
                purpose: zeroth(22),
                ..command()
            },
        ),
        (
            "bundle = target",
            ExportHandoff {
                bundle: r(21),
                ..command()
            },
        ),
        (
            "bundle = purpose",
            ExportHandoff {
                bundle: r(22),
                ..command()
            },
        ),
        (
            "target = purpose",
            ExportHandoff {
                target: r(22),
                ..command()
            },
        ),
    ];
    for (why, command) in refused {
        assert_eq!(
            decide_export(&facts(), &DeliveryState::default(), command),
            Err(DeliveryError::InvalidReference),
            "{why}"
        );
    }
}

#[test]
fn check_exported_accepts_exactly_what_decide_export_records() {
    assert_eq!(check_exported(&exported(1)), Ok(()));
    let mut bad = exported(1);
    bad.bundle_sha256 = SHA.to_uppercase();
    assert_eq!(check_exported(&bad), Err(DeliveryError::InvalidDigest));
}

// ---------------------------------------------------------------- delivery

#[test]
fn a_member_confirms_the_delivery_of_an_export_with_its_event_id_and_digest() {
    let state = exported_state(2);
    let event = decide_confirm_delivery(&facts(), &state, confirm(2, D0, EXPORTED_AT + HOUR))
        .expect("confirms");
    assert_eq!(
        event,
        HandoffDeliveryConfirmed {
            delivery: 1,
            export: 2,
            export_event_id: export_event_id(2),
            topic_id: TOPIC,
            bundle_sha256: SHA.to_owned(),
            confirmed_by: CONFIRMER,
            delivered_on_micros: D0,
            topic_version: 9,
        }
    );
}

#[test]
fn the_digest_and_event_id_come_from_the_recorded_export_never_the_command() {
    let mut state = DeliveryState::default();
    let mut other = exported(1);
    other.bundle_sha256 = OTHER_SHA.to_owned();
    evolve(
        &mut state,
        id(777),
        EXPORTED_AT,
        &DeliveryEvent::HandoffExported(other),
    )
    .expect("folds");
    let event =
        decide_confirm_delivery(&facts(), &state, confirm(1, D0, EXPORTED_AT)).expect("confirms");
    assert_eq!(event.bundle_sha256, OTHER_SHA);
    assert_eq!(event.export_event_id, id(777));
}

#[test]
fn the_delivery_number_counts_delivered_exports() {
    let mut state = exported_state(3);
    fold(&mut state, id(301), EXPORTED_AT, &delivery_event(1, 3, D0)).expect("delivers 3");
    let event =
        decide_confirm_delivery(&facts(), &state, confirm(1, D0, EXPORTED_AT)).expect("confirms 1");
    assert_eq!(event.delivery, 2);
    assert_eq!(event.export, 1);
}

#[test]
fn a_non_member_or_another_topic_cannot_confirm_and_membership_is_checked_first() {
    let state = exported_state(1);
    for who in [OUTSIDER, id(99)] {
        let mut command = confirm(1, D0, EXPORTED_AT);
        command.confirmed_by = who;
        assert_eq!(
            decide_confirm_delivery(&facts(), &state, command),
            Err(DeliveryError::NotMember)
        );
    }
    let mut command = confirm(1, D0, EXPORTED_AT);
    command.topic_id = OTHER_TOPIC;
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, command),
        Err(DeliveryError::NotMember)
    );
    // Not a member wins over an unknown export and a date that is not a day.
    let mut command = confirm(9, D0 + 1, EXPORTED_AT);
    command.confirmed_by = OUTSIDER;
    assert_eq!(
        decide_confirm_delivery(&facts(), &DeliveryState::default(), command),
        Err(DeliveryError::NotMember)
    );
}

#[test]
fn an_unknown_export_is_refused_before_the_date() {
    let state = exported_state(1);
    for export in [0, 2, u64::MAX] {
        assert_eq!(
            decide_confirm_delivery(&facts(), &state, confirm(export, D0 + 1, EXPORTED_AT)),
            Err(DeliveryError::UnknownExport),
            "export {export}"
        );
    }
    assert_eq!(
        decide_confirm_delivery(
            &facts(),
            &DeliveryState::default(),
            confirm(1, D0, EXPORTED_AT)
        ),
        Err(DeliveryError::UnknownExport)
    );
}

#[test]
fn an_export_is_delivered_once_and_that_is_checked_before_the_date() {
    let mut state = exported_state(1);
    fold(&mut state, id(301), EXPORTED_AT, &delivery_event(1, 1, D0)).expect("delivers");
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0, EXPORTED_AT)),
        Err(DeliveryError::AlreadyDelivered)
    );
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0 + 1, EXPORTED_AT)),
        Err(DeliveryError::AlreadyDelivered)
    );
}

#[test]
fn the_delivery_date_is_a_utc_midnight() {
    let state = exported_state(1);
    for date in [D0 + 1, D0 - 1, D0 + HOUR, D0 + DAY - 1] {
        assert_eq!(
            decide_confirm_delivery(&facts(), &state, confirm(1, date, EXPORTED_AT + DAY)),
            Err(DeliveryError::InvalidDate),
            "{date}"
        );
    }
    // Not a day wins over a far future date.
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0 + 30 * DAY + 1, EXPORTED_AT)),
        Err(DeliveryError::InvalidDate)
    );
    assert_eq!(day_start(D0 + DAY - 1), D0);
    assert_eq!(day_start(D0), D0);
    assert_eq!(day_start(-1), -DAY);
    assert_eq!(MICROS_PER_DAY, DAY);
}

#[test]
fn the_delivery_day_may_be_up_to_the_leeway_after_the_recording_time() {
    assert_eq!(SOURCE_TIME_LEEWAY_MICROS, DAY);
    let state = exported_state(1);
    // Exactly recording time + 24h is allowed.
    let recorded = D0 + DAY;
    let event = decide_confirm_delivery(&facts(), &state, confirm(1, D0 + 2 * DAY, recorded))
        .expect("the boundary is allowed");
    assert_eq!(event.delivered_on_micros, D0 + 2 * DAY);
    // One microsecond earlier recording puts the same day past the leeway.
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0 + 2 * DAY, recorded - 1)),
        Err(DeliveryError::DeliveredInFuture)
    );
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0 + 3 * DAY, recorded)),
        Err(DeliveryError::DeliveredInFuture)
    );
    // The leeway check runs before the export-day check.
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0 - DAY, D0 - 3 * DAY)),
        Err(DeliveryError::DeliveredInFuture)
    );
}

#[test]
fn the_delivery_day_is_not_before_the_utc_day_of_the_export() {
    let state = exported_state(1);
    // The midnight that starts the export's day, before the export time, is
    // allowed.
    const { assert!(EXPORTED_AT > D0) };
    let event = decide_confirm_delivery(&facts(), &state, confirm(1, D0, EXPORTED_AT))
        .expect("the export's own day");
    assert_eq!(event.delivered_on_micros, D0);
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0 - DAY, EXPORTED_AT)),
        Err(DeliveryError::DeliveredBeforeExport)
    );
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0 - 10 * DAY, EXPORTED_AT)),
        Err(DeliveryError::DeliveredBeforeExport)
    );
}

#[test]
fn an_export_recorded_exactly_at_midnight_counts_from_that_day() {
    let mut state = DeliveryState::default();
    evolve(&mut state, export_event_id(1), D0, &export_event(1)).expect("folds");
    assert!(decide_confirm_delivery(&facts(), &state, confirm(1, D0, D0)).is_ok());
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0 - DAY, D0)),
        Err(DeliveryError::DeliveredBeforeExport)
    );
}

// ---------------------------------------------------------------- evolve

#[test]
fn the_fold_keeps_exports_in_order_with_their_deliveries_and_counts_events() {
    let mut state = DeliveryState::default();
    assert_eq!(state.version, 0);
    assert_eq!(state.topic(), None);
    assert_eq!(state.next_export(), Some(1));
    assert_eq!(state.next_delivery(), Some(1));

    fold(
        &mut state,
        export_event_id(1),
        EXPORTED_AT,
        &export_event(1),
    )
    .expect("export 1");
    fold(
        &mut state,
        export_event_id(2),
        EXPORTED_AT + HOUR,
        &export_event(2),
    )
    .expect("export 2");
    assert_eq!(state.topic(), Some(TOPIC));
    assert_eq!(state.version, 2);
    assert_eq!(state.delivered_count(), 0);

    fold(
        &mut state,
        id(301),
        D0 + DAY,
        &delivery_event(1, 2, D0 + DAY),
    )
    .expect("deliver 2");
    assert_eq!(state.version, 3);
    assert_eq!(state.delivered_count(), 1);
    assert_eq!(state.next_delivery(), Some(2));
    fold(&mut state, id(302), D0 + DAY, &delivery_event(2, 1, D0)).expect("deliver 1");
    assert_eq!(state.version, 4);
    assert_eq!(state.delivered_count(), 2);
    assert_eq!(state.next_export(), Some(3));
    assert_eq!(state.next_delivery(), Some(3));

    let first = state.export(1).expect("export 1");
    assert_eq!(first.event_id, export_event_id(1));
    assert_eq!(first.recorded_at_micros, EXPORTED_AT);
    assert_eq!(first.exported, exported(1));
    let delivery = first.delivery.as_ref().expect("delivered");
    assert_eq!(delivery.event_id, id(302));
    assert_eq!(delivery.recorded_at_micros, D0 + DAY);
    assert_eq!(delivery.confirmed, confirmed(2, 1, D0));

    let second = state.export(2).expect("export 2");
    assert_eq!(second.recorded_at_micros, EXPORTED_AT + HOUR);
    assert_eq!(
        second.delivery.as_ref().map(|d| d.confirmed.delivery),
        Some(1)
    );
    assert!(state.export(0).is_none());
    assert!(state.export(3).is_none());
    assert!(state.export(u64::MAX).is_none());
    assert_eq!(state.exports.len(), 2);
}

#[test]
fn an_export_number_out_of_order_is_rejected() {
    let mut state = DeliveryState::default();
    for export in [0, 2] {
        assert_eq!(
            fold(&mut state, id(1), EXPORTED_AT, &export_event(export)),
            Err(DeliveryError::OutOfOrder)
        );
    }
    fold(
        &mut state,
        export_event_id(1),
        EXPORTED_AT,
        &export_event(1),
    )
    .expect("export 1");
    for export in [1, 3] {
        assert_eq!(
            fold(&mut state, id(1), EXPORTED_AT, &export_event(export)),
            Err(DeliveryError::OutOfOrder),
            "export {export}"
        );
    }
    assert_eq!(state.version, 1);
}

#[test]
fn an_event_of_another_topic_is_rejected() {
    let mut state = exported_state(1);
    let mut other = exported(2);
    other.topic_id = OTHER_TOPIC;
    assert_eq!(
        fold(
            &mut state,
            id(2),
            EXPORTED_AT,
            &DeliveryEvent::HandoffExported(other)
        ),
        Err(DeliveryError::OutOfOrder)
    );
    let mut other = confirmed(1, 1, D0);
    other.topic_id = OTHER_TOPIC;
    assert_eq!(
        fold(
            &mut state,
            id(3),
            EXPORTED_AT,
            &DeliveryEvent::HandoffDeliveryConfirmed(other)
        ),
        Err(DeliveryError::OutOfOrder)
    );
}

#[test]
fn a_stored_export_failing_the_export_checks_is_rejected() {
    let mut state = exported_state(1);
    let cases: Vec<(DeliveryError, HandoffExported)> = vec![
        (
            DeliveryError::InvalidSchema,
            HandoffExported {
                schema_version: 2,
                ..exported(2)
            },
        ),
        (
            DeliveryError::InvalidDigest,
            HandoffExported {
                bundle_sha256: SHA.to_uppercase(),
                ..exported(2)
            },
        ),
        (
            DeliveryError::InvalidItems,
            HandoffExported {
                items: Vec::new(),
                ..exported(2)
            },
        ),
        (
            DeliveryError::TooManyInputs,
            HandoffExported {
                inputs: vec![input(1, None), input(1, None)],
                ..exported(2)
            },
        ),
        (
            DeliveryError::InvalidReference,
            HandoffExported {
                purpose: r(20),
                ..exported(2)
            },
        ),
    ];
    for (error, event) in cases {
        assert_eq!(
            fold(
                &mut state,
                id(2),
                EXPORTED_AT,
                &DeliveryEvent::HandoffExported(event)
            ),
            Err(error)
        );
    }
    assert_eq!(state.version, 1);
}

#[test]
fn a_delivery_before_its_export_or_of_export_zero_is_rejected() {
    let mut empty = DeliveryState::default();
    assert_eq!(
        fold(&mut empty, id(301), D0, &delivery_event(1, 1, D0)),
        Err(DeliveryError::UnknownExport)
    );
    let mut state = exported_state(1);
    assert_eq!(
        fold(&mut state, id(301), EXPORTED_AT, &delivery_event(1, 2, D0)),
        Err(DeliveryError::UnknownExport)
    );
    let mut zero = confirmed(1, 0, D0);
    zero.export_event_id = export_event_id(1);
    assert_eq!(
        fold(
            &mut state,
            id(301),
            EXPORTED_AT,
            &DeliveryEvent::HandoffDeliveryConfirmed(zero)
        ),
        Err(DeliveryError::UnknownExport),
        "export 0 never names the first export"
    );
}

#[test]
fn a_delivery_number_out_of_order_is_rejected() {
    let mut state = exported_state(2);
    for delivery in [0, 2] {
        assert_eq!(
            fold(
                &mut state,
                id(301),
                EXPORTED_AT,
                &delivery_event(delivery, 1, D0)
            ),
            Err(DeliveryError::OutOfOrder),
            "delivery {delivery}"
        );
    }
    fold(&mut state, id(301), EXPORTED_AT, &delivery_event(1, 1, D0)).expect("delivers");
    assert_eq!(
        fold(&mut state, id(302), EXPORTED_AT, &delivery_event(1, 2, D0)),
        Err(DeliveryError::OutOfOrder)
    );
}

#[test]
fn a_second_delivery_of_one_export_is_rejected() {
    let mut state = exported_state(1);
    fold(&mut state, id(301), EXPORTED_AT, &delivery_event(1, 1, D0)).expect("delivers");
    assert_eq!(
        fold(&mut state, id(302), EXPORTED_AT, &delivery_event(2, 1, D0)),
        Err(DeliveryError::AlreadyDelivered)
    );
    assert_eq!(state.delivered_count(), 1);
    assert_eq!(state.version, 2);
}

#[test]
fn a_delivery_not_repeating_the_export_digest_or_event_id_is_rejected() {
    let mut state = exported_state(1);
    let mut wrong_digest = confirmed(1, 1, D0);
    wrong_digest.bundle_sha256 = OTHER_SHA.to_owned();
    assert_eq!(
        fold(
            &mut state,
            id(301),
            EXPORTED_AT,
            &DeliveryEvent::HandoffDeliveryConfirmed(wrong_digest)
        ),
        Err(DeliveryError::OutOfOrder)
    );
    let mut wrong_event = confirmed(1, 1, D0);
    wrong_event.export_event_id = id(999);
    assert_eq!(
        fold(
            &mut state,
            id(301),
            EXPORTED_AT,
            &DeliveryEvent::HandoffDeliveryConfirmed(wrong_event)
        ),
        Err(DeliveryError::OutOfOrder)
    );
}

#[test]
fn a_stored_delivery_follows_the_day_rules_against_its_own_recording_time() {
    let mut state = exported_state(1);
    assert_eq!(
        fold(
            &mut state,
            id(301),
            EXPORTED_AT,
            &delivery_event(1, 1, D0 + 1)
        ),
        Err(DeliveryError::InvalidDate)
    );
    // Recorded at D0 + 1 day - 1us: D0 + 2 days is 24h + 1us later.
    assert_eq!(
        fold(
            &mut state,
            id(301),
            D0 + DAY - 1,
            &delivery_event(1, 1, D0 + 2 * DAY)
        ),
        Err(DeliveryError::DeliveredInFuture)
    );
    assert_eq!(
        fold(
            &mut state,
            id(301),
            EXPORTED_AT,
            &delivery_event(1, 1, D0 - DAY)
        ),
        Err(DeliveryError::DeliveredBeforeExport)
    );
    // Exactly the leeway is accepted.
    fold(
        &mut state,
        id(301),
        D0 + DAY,
        &delivery_event(1, 1, D0 + 2 * DAY),
    )
    .expect("the boundary folds");
    assert_eq!(
        state
            .export(1)
            .and_then(|record| record.delivery.as_ref())
            .map(|d| d.recorded_at_micros),
        Some(D0 + DAY)
    );
}

#[test]
fn what_decide_produces_folds_back_into_the_state() {
    let mut state = DeliveryState::default();
    let exported = decide_export(&facts(), &state, command()).expect("exports");
    fold(
        &mut state,
        export_event_id(1),
        EXPORTED_AT,
        &DeliveryEvent::HandoffExported(exported),
    )
    .expect("folds the export");
    let delivered =
        decide_confirm_delivery(&facts(), &state, confirm(1, D0, EXPORTED_AT)).expect("confirms");
    fold(
        &mut state,
        id(301),
        EXPORTED_AT,
        &DeliveryEvent::HandoffDeliveryConfirmed(delivered),
    )
    .expect("folds the delivery");
    assert_eq!(state.version, 2);
    assert_eq!(state.delivered_count(), 1);
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(1, D0, EXPORTED_AT)),
        Err(DeliveryError::AlreadyDelivered)
    );
}

#[test]
fn errors_never_name_a_person_or_an_id() {
    for error in [
        DeliveryError::NotMember,
        DeliveryError::UnknownExport,
        DeliveryError::AlreadyDelivered,
        DeliveryError::DeliveredInFuture,
        DeliveryError::DeliveredBeforeExport,
        DeliveryError::InvalidDate,
        DeliveryError::InvalidDigest,
        DeliveryError::InvalidItems,
        DeliveryError::TooManyInputs,
        DeliveryError::InvalidReference,
        DeliveryError::InvalidSchema,
        DeliveryError::OutOfOrder,
        DeliveryError::Overflow,
        DeliveryError::MissingField,
    ] {
        let text = error.to_string();
        assert!(!text.is_empty());
        assert!(!text.contains(&EXPORTER.to_string()));
        assert!(!text.contains(&TOPIC.to_string()));
        assert!(!text.contains(SHA), "{text}");
    }
}

// ------------------------------------------- validators at least the app's

#[test]
fn a_stored_export_with_a_missing_field_or_an_impossible_item_is_rejected() {
    let wide: Vec<ExportedMeaning> = (1..=MAX_ITEM_MEANINGS as u64 + 1)
        .map(|n| meaning(n, 1))
        .collect();
    let widest: Vec<ExportedMeaning> = (1..=MAX_ITEM_MEANINGS as u64)
        .map(|n| meaning(n, 1))
        .collect();
    let cases: Vec<(DeliveryError, HandoffExported)> = vec![
        (
            DeliveryError::InvalidItems,
            HandoffExported {
                items: vec![concept(4, wide)],
                ..exported(2)
            },
        ),
        (
            DeliveryError::InvalidItems,
            HandoffExported {
                items: vec![ExportedItem::OfficialRecord {
                    official_version: 2,
                    official_event_id: Uuid::nil(),
                }],
                ..exported(2)
            },
        ),
        (
            DeliveryError::InvalidItems,
            HandoffExported {
                items: vec![ExportedItem::ArtifactDraft {
                    kind: GeneratedArtifactKind::Prd,
                    version: 3,
                    draft_event_id: Uuid::nil(),
                }],
                ..exported(2)
            },
        ),
        (
            DeliveryError::TooManyInputs,
            HandoffExported {
                inputs: vec![input(
                    100,
                    Some(ContentRef {
                        content_id: id(30),
                        version: 0,
                    }),
                )],
                ..exported(2)
            },
        ),
        (
            DeliveryError::TooManyInputs,
            HandoffExported {
                inputs: vec![ExportInput {
                    event_id: Uuid::nil(),
                    content: None,
                }],
                ..exported(2)
            },
        ),
        (
            DeliveryError::TooManyInputs,
            HandoffExported {
                inputs: vec![input(
                    100,
                    Some(ContentRef {
                        content_id: Uuid::nil(),
                        version: 1,
                    }),
                )],
                ..exported(2)
            },
        ),
        (
            DeliveryError::InvalidReference,
            HandoffExported {
                bundle: ContentRef {
                    content_id: Uuid::nil(),
                    version: 1,
                },
                ..exported(2)
            },
        ),
        (
            DeliveryError::MissingField,
            HandoffExported {
                topic_version: 0,
                ..exported(2)
            },
        ),
        (
            DeliveryError::MissingField,
            HandoffExported {
                exported_by: Uuid::nil(),
                ..exported(2)
            },
        ),
    ];
    let mut state = exported_state(1);
    for (error, event) in cases {
        assert_eq!(check_exported(&event), Err(error), "{event:?}");
        assert_eq!(
            fold(
                &mut state,
                id(2),
                EXPORTED_AT,
                &DeliveryEvent::HandoffExported(event)
            ),
            Err(error)
        );
    }
    assert_eq!(state.version, 1);
    // The widest concept the application can send is recorded.
    let fits = HandoffExported {
        items: vec![concept(4, widest)],
        ..exported(2)
    };
    assert_eq!(check_exported(&fits), Ok(()));
    fold(
        &mut state,
        id(2),
        EXPORTED_AT,
        &DeliveryEvent::HandoffExported(fits),
    )
    .expect("the widest concept folds");
    // The decision refuses the same shapes before anything is recorded.
    assert_eq!(
        export_with(|command| command.exported_by = Uuid::nil()),
        Err(DeliveryError::NotMember)
    );
    assert_eq!(
        export_with(|command| command.items = vec![concept(
            4,
            (1..=MAX_ITEM_MEANINGS as u64 + 1)
                .map(|n| meaning(n, 1))
                .collect()
        )]),
        Err(DeliveryError::InvalidItems)
    );
    let mut zero = facts();
    zero.version = 0;
    assert_eq!(
        decide_export(&zero, &DeliveryState::default(), command()),
        Err(DeliveryError::MissingField)
    );
}

#[test]
fn a_stored_delivery_with_a_day_at_or_before_the_epoch_or_a_missing_field_is_rejected() {
    let mut state = DeliveryState::default();
    // An export recorded at the epoch, so only the new checks can refuse.
    evolve(&mut state, export_event_id(1), 0, &export_event(1)).expect("folds");
    let cases: Vec<(DeliveryError, HandoffDeliveryConfirmed)> = vec![
        (DeliveryError::InvalidDate, confirmed(1, 1, 0)),
        (DeliveryError::InvalidDate, confirmed(1, 1, -DAY)),
        (
            DeliveryError::MissingField,
            HandoffDeliveryConfirmed {
                confirmed_by: Uuid::nil(),
                ..confirmed(1, 1, DAY)
            },
        ),
        (
            DeliveryError::MissingField,
            HandoffDeliveryConfirmed {
                topic_version: 0,
                ..confirmed(1, 1, DAY)
            },
        ),
    ];
    for (error, event) in cases {
        assert_eq!(check_confirmed(&event), Err(error), "{event:?}");
        assert_eq!(
            fold(
                &mut state,
                id(301),
                DAY,
                &DeliveryEvent::HandoffDeliveryConfirmed(event)
            ),
            Err(error)
        );
    }
    assert_eq!(state.version, 1);
    fold(&mut state, id(301), DAY, &delivery_event(1, 1, DAY))
        .expect("a day after the epoch folds");
    // The decision refuses a day at or before the epoch the same way.
    let mut fresh = DeliveryState::default();
    evolve(&mut fresh, export_event_id(1), 0, &export_event(1)).expect("folds");
    for day in [0, -DAY] {
        assert_eq!(
            decide_confirm_delivery(&facts(), &fresh, confirm(1, day, DAY)),
            Err(DeliveryError::InvalidDate)
        );
    }
}

#[test]
fn a_command_for_a_stream_of_another_topic_is_refused() {
    // A stream that already belongs to TOPIC, judged with facts of another
    // topic the person is a member of.
    let state = exported_state(1);
    let other_facts = TopicAccessFacts {
        topic_id: OTHER_TOPIC,
        ..facts()
    };
    let mut other = command();
    other.topic_id = OTHER_TOPIC;
    assert_eq!(
        decide_export(&other_facts, &state, other),
        Err(DeliveryError::OutOfOrder)
    );
    let mut other = confirm(1, D0, EXPORTED_AT);
    other.topic_id = OTHER_TOPIC;
    assert_eq!(
        decide_confirm_delivery(&other_facts, &state, other),
        Err(DeliveryError::OutOfOrder)
    );
    // An empty stream belongs to nobody yet.
    let mut other = command();
    other.topic_id = OTHER_TOPIC;
    assert!(decide_export(&other_facts, &DeliveryState::default(), other).is_ok());
}
