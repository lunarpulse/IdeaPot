// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Re-delivery links: the decision table of `decide_redelivery_link`, the
//! linear chain, the checks of a stored link, and that a link changes nothing
//! the earlier export or its delivery recorded.
use ideapot_domain::{
    access::TopicAccessFacts, artifact::generated::GeneratedArtifactKind, delivery::*,
    topic::ContentRef,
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
const HOUR: i64 = 3_600_000_000;
/// 2024-06-26T00:00:00Z.
const D0: i64 = 1_719_360_000_000_000;
const EXPORTED_AT: i64 = D0 + 10 * HOUR;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn facts() -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: TOPIC,
        members: BTreeSet::from([EXPORTER, CONFIRMER]),
        related: BTreeSet::from([OUTSIDER]),
        version: 9,
    }
}

fn r(n: u128) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version: 1,
    }
}

/// Export `export`, each with its own three texts and digest `sha`.
fn exported_with(export: u64, sha: &str) -> HandoffExported {
    let base = 1000 + u128::from(export) * 10;
    HandoffExported {
        export,
        topic_id: TOPIC,
        exported_by: EXPORTER,
        topic_version: 9,
        schema_version: EXPORT_SCHEMA_VERSION,
        bundle_sha256: sha.to_owned(),
        bundle: r(base),
        target: r(base + 1),
        purpose: r(base + 2),
        items: vec![ExportedItem::ArtifactDraft {
            kind: GeneratedArtifactKind::Prd,
            version: 1,
            draft_event_id: id(101),
        }],
        inputs: vec![ExportInput {
            event_id: id(101),
            content: Some(r(30)),
        }],
    }
}

fn exported(export: u64) -> HandoffExported {
    exported_with(export, SHA)
}

fn export_event_id(export: u64) -> Uuid {
    id(200 + u128::from(export))
}

fn confirmed(delivery: u64, export: u64) -> HandoffDeliveryConfirmed {
    HandoffDeliveryConfirmed {
        delivery,
        export,
        export_event_id: export_event_id(export),
        topic_id: TOPIC,
        bundle_sha256: SHA.to_owned(),
        confirmed_by: CONFIRMER,
        delivered_on_micros: D0,
        topic_version: 9,
    }
}

fn linked(export: u64, previous: u64) -> HandoffRedeliveryLinked {
    HandoffRedeliveryLinked {
        topic_id: TOPIC,
        topic_version: 9,
        export,
        previous_export: previous,
        previous_bundle_sha256: SHA.to_owned(),
        linked_by: EXPORTER,
    }
}

fn apply(state: &mut DeliveryState, event_id: Uuid, event: DeliveryEvent) {
    evolve(state, event_id, EXPORTED_AT, &event).expect("a valid event folds");
}

fn export(state: &mut DeliveryState, export: u64) {
    apply(
        state,
        export_event_id(export),
        DeliveryEvent::HandoffExported(exported(export)),
    );
}

fn deliver(state: &mut DeliveryState, export: u64) {
    let delivery = state.next_delivery().expect("a delivery number");
    apply(
        state,
        id(300 + u128::from(delivery)),
        DeliveryEvent::HandoffDeliveryConfirmed(confirmed(delivery, export)),
    );
}

/// Export 1 delivered.
fn delivered_once() -> DeliveryState {
    let mut state = DeliveryState::default();
    export(&mut state, 1);
    deliver(&mut state, 1);
    state
}

fn command(export: u64, previous: u64) -> LinkRedelivery {
    LinkRedelivery {
        topic_id: TOPIC,
        linked_by: EXPORTER,
        previous_export: previous,
        export,
        target_matches: true,
    }
}

fn link(
    state: &DeliveryState,
    change: impl FnOnce(&mut LinkRedelivery),
) -> Result<HandoffRedeliveryLinked, DeliveryError> {
    let mut command = command(state.next_export().unwrap(), 1);
    change(&mut command);
    decide_redelivery_link(&facts(), state, command)
}

fn refused(error: RedeliveryError) -> DeliveryError {
    DeliveryError::Redelivery(error)
}

/// Folds an export and its link (the one batch the application writes).
fn export_and_link(state: &mut DeliveryState, export_number: u64, previous: u64) {
    export(state, export_number);
    apply(
        state,
        id(400 + u128::from(export_number)),
        DeliveryEvent::HandoffRedeliveryLinked(linked(export_number, previous)),
    );
}

// -------------------------------------------------------- the decision

#[test]
fn a_delivered_export_is_re_delivered_by_the_next_export_with_the_earlier_digest() {
    let state = delivered_once();
    let linked = link(&state, |_| {}).expect("links");
    assert_eq!(
        linked,
        HandoffRedeliveryLinked {
            topic_id: TOPIC,
            topic_version: 9,
            export: 2,
            previous_export: 1,
            previous_bundle_sha256: SHA.to_owned(),
            linked_by: EXPORTER,
        }
    );
    assert_eq!(check_linked(&linked), Ok(()));
}

#[test]
fn the_digest_comes_from_the_recorded_export_never_the_command() {
    let mut state = DeliveryState::default();
    apply(
        &mut state,
        export_event_id(1),
        DeliveryEvent::HandoffExported(exported_with(1, OTHER_SHA)),
    );
    let mut confirm = confirmed(1, 1);
    confirm.bundle_sha256 = OTHER_SHA.to_owned();
    apply(
        &mut state,
        id(301),
        DeliveryEvent::HandoffDeliveryConfirmed(confirm),
    );
    let linked = link(&state, |_| {}).expect("links");
    assert_eq!(linked.previous_bundle_sha256, OTHER_SHA);
}

#[test]
fn the_topic_version_is_the_one_of_the_facts() {
    let linked = link(&delivered_once(), |_| {}).unwrap();
    assert_eq!(linked.topic_version, facts().version);
}

#[test]
fn the_decision_refuses_in_its_order() {
    let state = delivered_once();
    // Membership first, whatever else is wrong.
    assert_eq!(
        link(&state, |c| {
            c.linked_by = OUTSIDER;
            c.previous_export = 9;
            c.target_matches = false;
        }),
        Err(DeliveryError::NotMember)
    );
    assert_eq!(
        link(&state, |c| c.linked_by = id(99)),
        Err(DeliveryError::NotMember),
        "a person who is not a member"
    );
    assert_eq!(
        link(&state, |c| c.topic_id = OTHER_TOPIC),
        Err(DeliveryError::NotMember),
        "a command of another topic"
    );
    // Then the number the export will get.
    assert_eq!(
        link(&state, |c| {
            c.export = 3;
            c.previous_export = 9;
        }),
        Err(DeliveryError::OutOfOrder)
    );
    // Then the earlier export.
    for missing in [0, 2, 9] {
        assert_eq!(
            link(&state, |c| {
                c.previous_export = missing;
                c.target_matches = false;
            }),
            Err(refused(RedeliveryError::Missing)),
            "export {missing}"
        );
    }
    // Then its delivery, before the target.
    let mut undelivered = DeliveryState::default();
    export(&mut undelivered, 1);
    assert_eq!(
        link(&undelivered, |c| c.target_matches = false),
        Err(refused(RedeliveryError::NotDelivered))
    );
    // Then the chain, before the target.
    let mut head = delivered_once();
    export_and_link(&mut head, 2, 1);
    deliver(&mut head, 2);
    assert_eq!(
        link(&head, |c| c.target_matches = false),
        Err(refused(RedeliveryError::NotLatest { by: 2 }))
    );
    // Then the target.
    assert_eq!(
        link(&state, |c| c.target_matches = false),
        Err(refused(RedeliveryError::TargetDiffers))
    );
}

#[test]
fn a_stream_of_another_topic_refuses_the_link() {
    let state = delivered_once();
    let mut command = command(2, 1);
    command.topic_id = TOPIC;
    let mut foreign = facts();
    foreign.topic_id = OTHER_TOPIC;
    assert_eq!(
        decide_redelivery_link(&foreign, &state, command),
        Err(DeliveryError::NotMember)
    );
}

#[test]
fn only_the_latest_delivered_export_can_be_re_delivered() {
    let mut state = delivered_once();
    export_and_link(&mut state, 2, 1);
    // Export 2 is not delivered yet: neither it nor export 1 blocks, a branch
    // that was never delivered does not.
    assert_eq!(link(&state, |_| {}).map(|l| l.export), Ok(3));
    assert_eq!(
        link(&state, |c| c.previous_export = 2),
        Err(refused(RedeliveryError::NotDelivered))
    );
    deliver(&mut state, 2);
    assert_eq!(
        link(&state, |_| {}),
        Err(refused(RedeliveryError::NotLatest { by: 2 })),
        "export 1 was already re-delivered as export 2"
    );
    assert_eq!(
        link(&state, |c| c.previous_export = 2).map(|l| l.previous_export),
        Ok(2),
        "the latest delivered export can be re-delivered"
    );
}

// ---------------------------------------------------------------- the fold

#[test]
fn a_link_adds_the_chain_and_changes_nothing_the_earlier_export_recorded() {
    let before = delivered_once();
    let mut state = before.clone();
    export_and_link(&mut state, 2, 1);
    assert_eq!(state.version, before.version + 2);
    assert_eq!(state.exports.len(), 2);
    // Export 1: bytes, delivery and header unchanged; only the successor is
    // added.
    let (old, new) = (&before.exports[0], &state.exports[0]);
    assert_eq!(new.event_id, old.event_id);
    assert_eq!(new.recorded_at_micros, old.recorded_at_micros);
    assert_eq!(new.exported, old.exported);
    assert_eq!(new.delivery, old.delivery);
    assert_eq!(new.previous_export, None);
    assert_eq!(new.successors, vec![2]);
    // Export 2 names the earlier export and has no delivery yet.
    assert_eq!(state.exports[1].previous_export, Some(1));
    assert!(state.exports[1].successors.is_empty());
    assert!(state.exports[1].delivery.is_none());
    assert_eq!(state.delivered_count(), 1);
    assert_eq!(state.delivered_successor(1, None), None);
    deliver(&mut state, 2);
    assert_eq!(state.delivered_successor(1, None), Some(2));
    assert_eq!(state.delivered_successor(1, Some(2)), None);
    assert_eq!(state.next_delivery(), Some(3));
}

#[test]
fn two_exports_may_link_the_same_export_but_only_the_first_delivery_stands() {
    let mut state = delivered_once();
    export_and_link(&mut state, 2, 1);
    export_and_link(&mut state, 3, 1);
    assert_eq!(state.exports[0].successors, vec![2, 3]);
    deliver(&mut state, 2);
    // Export 3's delivery would branch the chain.
    let before = state.clone();
    let delivery = state.next_delivery().unwrap();
    assert_eq!(
        evolve(
            &mut state,
            id(399),
            EXPORTED_AT,
            &DeliveryEvent::HandoffDeliveryConfirmed(confirmed(delivery, 3)),
        ),
        Err(refused(RedeliveryError::AlreadyRedelivered))
    );
    assert_eq!(state, before, "a rejected event changed the state");
}

#[test]
fn the_decision_of_a_delivery_refuses_a_branch_and_leaves_a_plain_export_alone() {
    let mut state = delivered_once();
    export_and_link(&mut state, 2, 1);
    export_and_link(&mut state, 3, 1);
    export(&mut state, 4);
    deliver(&mut state, 2);
    let confirm = |export| ConfirmDelivery {
        topic_id: TOPIC,
        confirmed_by: CONFIRMER,
        export,
        delivered_on_micros: D0,
        recorded_at_micros: EXPORTED_AT,
    };
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(3)),
        Err(refused(RedeliveryError::AlreadyRedelivered))
    );
    // Already delivered is still the first refusal for the delivered one.
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(2)),
        Err(DeliveryError::AlreadyDelivered)
    );
    // An export that links nothing is a new cycle whatever the chain holds.
    assert_eq!(
        decide_confirm_delivery(&facts(), &state, confirm(4)).map(|d| d.delivery),
        Ok(3)
    );
}

// ------------------------------------------------------- a stored link

fn rejected(state: &DeliveryState, event: DeliveryEvent) -> DeliveryError {
    let mut copy = state.clone();
    let error = evolve(&mut copy, id(500), EXPORTED_AT, &event).expect_err("rejected");
    assert_eq!(copy, *state, "a rejected event changed the state");
    error
}

fn after_export_two() -> DeliveryState {
    let mut state = delivered_once();
    export(&mut state, 2);
    state
}

#[test]
fn a_link_must_directly_follow_the_export_it_names() {
    let state = after_export_two();
    // No export at all, an export that is not the last one, a link that does
    // not follow an export (a delivery came between).
    assert_eq!(
        rejected(
            &DeliveryState::default(),
            DeliveryEvent::HandoffRedeliveryLinked(linked(2, 1))
        ),
        DeliveryError::InvalidLink
    );
    let mut later = state.clone();
    export(&mut later, 3);
    assert_eq!(
        rejected(&later, DeliveryEvent::HandoffRedeliveryLinked(linked(2, 1))),
        DeliveryError::InvalidLink
    );
    let mut between = state.clone();
    deliver(&mut between, 2);
    assert_eq!(
        rejected(
            &between,
            DeliveryEvent::HandoffRedeliveryLinked(linked(2, 1))
        ),
        DeliveryError::InvalidLink
    );
    // A second link of the same export.
    let mut twice = state.clone();
    apply(
        &mut twice,
        id(401),
        DeliveryEvent::HandoffRedeliveryLinked(linked(2, 1)),
    );
    assert_eq!(
        rejected(&twice, DeliveryEvent::HandoffRedeliveryLinked(linked(2, 1))),
        DeliveryError::InvalidLink
    );
    // The right link folds.
    let mut ok = state;
    apply(
        &mut ok,
        id(401),
        DeliveryEvent::HandoffRedeliveryLinked(linked(2, 1)),
    );
}

#[test]
fn a_stored_link_repeats_the_exporter_the_topic_version_and_the_earlier_digest() {
    let state = after_export_two();
    let with = |change: &dyn Fn(&mut HandoffRedeliveryLinked)| {
        let mut link = linked(2, 1);
        change(&mut link);
        DeliveryEvent::HandoffRedeliveryLinked(link)
    };
    assert_eq!(
        rejected(&state, with(&|l| l.linked_by = CONFIRMER)),
        DeliveryError::InvalidLink,
        "linked by someone other than the exporter"
    );
    assert_eq!(
        rejected(&state, with(&|l| l.topic_version = 8)),
        DeliveryError::InvalidLink,
        "another topic version than the export's"
    );
    assert_eq!(
        rejected(
            &state,
            with(&|l| l.previous_bundle_sha256 = OTHER_SHA.to_owned())
        ),
        DeliveryError::InvalidLink,
        "a digest that is not the earlier export's"
    );
}

#[test]
fn a_stored_link_satisfies_the_checks_the_decision_makes() {
    let state = after_export_two();
    let with = |change: &dyn Fn(&mut HandoffRedeliveryLinked)| {
        let mut link = linked(2, 1);
        change(&mut link);
        DeliveryEvent::HandoffRedeliveryLinked(link)
    };
    for (event, expected) in [
        (with(&|l| l.previous_export = 0), DeliveryError::InvalidLink),
        (with(&|l| l.previous_export = 2), DeliveryError::InvalidLink),
        (with(&|l| l.previous_export = 3), DeliveryError::InvalidLink),
        (
            with(&|l| l.previous_bundle_sha256 = "ABC".into()),
            DeliveryError::InvalidDigest,
        ),
        (
            with(&|l| l.previous_bundle_sha256 = SHA.to_uppercase()),
            DeliveryError::InvalidDigest,
        ),
        (
            with(&|l| l.topic_id = Uuid::nil()),
            DeliveryError::OutOfOrder,
        ),
        (
            with(&|l| l.linked_by = Uuid::nil()),
            DeliveryError::MissingField,
        ),
        (with(&|l| l.topic_version = 0), DeliveryError::MissingField),
        (
            with(&|l| l.topic_id = OTHER_TOPIC),
            DeliveryError::OutOfOrder,
        ),
    ] {
        assert_eq!(rejected(&state, event.clone()), expected, "{event:?}");
    }
}

#[test]
fn a_stored_link_to_an_undelivered_or_unknown_or_already_re_delivered_export_is_rejected() {
    // Export 1 never delivered.
    let mut undelivered = DeliveryState::default();
    export(&mut undelivered, 1);
    export(&mut undelivered, 2);
    assert_eq!(
        rejected(
            &undelivered,
            DeliveryEvent::HandoffRedeliveryLinked(linked(2, 1))
        ),
        refused(RedeliveryError::NotDelivered)
    );
    // A link of export 3 to an export that exists, to export 2 of a stream
    // where only export 1 is delivered, is not delivered.
    let mut state = delivered_once();
    export_and_link(&mut state, 2, 1);
    export(&mut state, 3);
    assert_eq!(
        rejected(&state, DeliveryEvent::HandoffRedeliveryLinked(linked(3, 2))),
        refused(RedeliveryError::NotDelivered)
    );
    // An export 1 that export 2 re-delivered with a recorded delivery.
    let mut branched = delivered_once();
    export_and_link(&mut branched, 2, 1);
    deliver(&mut branched, 2);
    export(&mut branched, 3);
    assert_eq!(
        rejected(
            &branched,
            DeliveryEvent::HandoffRedeliveryLinked(linked(3, 1))
        ),
        refused(RedeliveryError::NotLatest { by: 2 })
    );
}

#[test]
fn an_unrelated_event_after_an_export_ends_the_window_for_its_link() {
    // Delivery of export 1 does not follow an export; the link of an export
    // that precedes it is out of window.
    let mut state = DeliveryState::default();
    export(&mut state, 1);
    export(&mut state, 2);
    deliver(&mut state, 1);
    assert_eq!(
        rejected(&state, DeliveryEvent::HandoffRedeliveryLinked(linked(2, 1))),
        DeliveryError::InvalidLink
    );
}
