// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The retention tracker's contract (8.8), the same on every backend: the
//! first registration of a (request, kind, label) wins and is returned again,
//! the first gone confirmation wins, an attestation keeps its latest time,
//! rows are listed in `(kind, label)` byte order, and one request's rows are
//! never read for another.

use super::*;
use crate::ports::retention::{CopyKind, Gone, GoneEvidence, RetainedCopy, RetentionRecords};
use std::fmt::Write as _;

const REQUEST_A: Uuid = Uuid::from_u128(0x88a);
const REQUEST_B: Uuid = Uuid::from_u128(0x88b);
const REQUEST_C: Uuid = Uuid::from_u128(0x88c);
const STORE_A: Uuid = Uuid::from_u128(0x30a);
const STORE_B: Uuid = Uuid::from_u128(0x30b);

fn copy(
    request: Uuid,
    kind: CopyKind,
    label: &str,
    registered_at_micros: i64,
    retain_until_micros: Option<i64>,
) -> RetainedCopy {
    RetainedCopy {
        request_event_id: request,
        kind,
        label: label.to_owned(),
        registered_at_micros,
        retain_until_micros,
        gone: None,
    }
}

fn show(copy: &RetainedCopy) -> String {
    let until = copy
        .retain_until_micros
        .map_or_else(|| "unknown".to_owned(), |at| at.to_string());
    let gone = match copy.gone {
        None => "none".to_owned(),
        Some(Gone {
            at_micros,
            evidence,
        }) => format!("{at_micros}/{}", evidence.as_str()),
    };
    format!(
        "{} {} reg={} until={until} gone={gone}",
        copy.kind.as_str(),
        copy.label,
        copy.registered_at_micros
    )
}

fn show_records(name: &str, records: &RetentionRecords, transcript: &mut String) {
    writeln!(
        transcript,
        "retention {name} copies={} attestations={}",
        records.copies.len(),
        records.attestations.len()
    )
    .expect("write transcript");
    for copy in &records.copies {
        writeln!(transcript, "retention {name} copy {}", show(copy)).expect("write transcript");
    }
    for attestation in &records.attestations {
        writeln!(
            transcript,
            "retention {name} attested {} at={}",
            attestation.kind.as_str(),
            attestation.attested_at_micros
        )
        .expect("write transcript");
    }
}

pub(super) async fn retention_tracking(h: &impl PersistenceHarness, transcript: &mut String) {
    let scenario = "retention_tracking";
    let _fresh = h.fresh().await;
    let tracker = h.retention_tracker().await;

    let first = tracker
        .register(&copy(
            REQUEST_A,
            CopyKind::Backup,
            "nightly-1",
            100,
            Some(500),
        ))
        .await
        .expect(scenario);
    writeln!(transcript, "retention register {}", show(&first)).expect("write transcript");
    assert_eq!(first.gone, None, "{scenario}");

    // The same (request, kind, label) again keeps the first row, even with
    // other values, and a `gone` on a new registration is not stored.
    let again = tracker
        .register(&RetainedCopy {
            gone: Some(Gone {
                at_micros: 150,
                evidence: GoneEvidence::RemovedByOperator,
            }),
            ..copy(REQUEST_A, CopyKind::Backup, "nightly-1", 200, None)
        })
        .await
        .expect(scenario);
    writeln!(transcript, "retention register_again {}", show(&again)).expect("write transcript");
    assert_eq!(again, first, "{scenario}: first registration wins");

    // Labels sort by bytes: upper case before lower case, kind first.
    for candidate in [
        copy(REQUEST_A, CopyKind::Provider, "log-1", 120, Some(900)),
        copy(REQUEST_A, CopyKind::Backup, "a-early", 110, None),
        copy(REQUEST_A, CopyKind::Backup, "Z-upper", 115, Some(50)),
    ] {
        tracker.register(&candidate).await.expect(scenario);
    }
    // Another kind with a label of an existing copy is its own row.
    tracker
        .register(&copy(REQUEST_A, CopyKind::Provider, "nightly-1", 125, None))
        .await
        .expect(scenario);

    let gone = tracker
        .mark_gone(
            REQUEST_A,
            CopyKind::Backup,
            "nightly-1",
            600,
            GoneEvidence::RetentionElapsed,
        )
        .await
        .expect(scenario)
        .expect("registered copy");
    writeln!(transcript, "retention gone {}", show(&gone)).expect("write transcript");
    let gone_again = tracker
        .mark_gone(
            REQUEST_A,
            CopyKind::Backup,
            "nightly-1",
            700,
            GoneEvidence::RemovedByOperator,
        )
        .await
        .expect(scenario)
        .expect("registered copy");
    writeln!(transcript, "retention gone_again {}", show(&gone_again)).expect("write transcript");
    assert_eq!(gone_again, gone, "{scenario}: first confirmation wins");

    // A copy that is not registered, or registered for another request, is
    // `None` and nothing is created.
    let missing_label = tracker
        .mark_gone(
            REQUEST_A,
            CopyKind::Backup,
            "never-registered",
            600,
            GoneEvidence::RemovedByOperator,
        )
        .await
        .expect(scenario);
    let other_request = tracker
        .mark_gone(
            REQUEST_B,
            CopyKind::Backup,
            "nightly-1",
            600,
            GoneEvidence::RemovedByOperator,
        )
        .await
        .expect(scenario);
    writeln!(
        transcript,
        "retention gone_missing label={} request={}",
        missing_label.is_some(),
        other_request.is_some()
    )
    .expect("write transcript");
    assert!(
        missing_label.is_none() && other_request.is_none(),
        "{scenario}"
    );

    // An attestation keeps its latest time, whatever order they arrive in.
    tracker
        .attest(REQUEST_A, CopyKind::Backup, 300)
        .await
        .expect(scenario);
    tracker
        .attest(REQUEST_A, CopyKind::Backup, 200)
        .await
        .expect(scenario);
    let after_earlier = tracker.load(REQUEST_A).await.expect(scenario);
    assert_eq!(
        after_earlier
            .attestations
            .first()
            .map(|a| a.attested_at_micros),
        Some(300),
        "{scenario}: an earlier attestation does not replace a later one"
    );
    tracker
        .attest(REQUEST_A, CopyKind::Backup, 400)
        .await
        .expect(scenario);
    tracker
        .attest(REQUEST_A, CopyKind::Provider, 50)
        .await
        .expect(scenario);

    // Another request's rows are separate.
    tracker
        .register(&copy(REQUEST_B, CopyKind::Backup, "other", 130, None))
        .await
        .expect(scenario);
    tracker
        .attest(REQUEST_B, CopyKind::Provider, 10)
        .await
        .expect(scenario);

    let loaded_a = tracker.load(REQUEST_A).await.expect(scenario);
    let loaded_a_again = tracker.load(REQUEST_A).await.expect(scenario);
    assert_eq!(loaded_a, loaded_a_again, "{scenario}: load is repeatable");
    show_records("a", &loaded_a, transcript);
    let loaded_b = tracker.load(REQUEST_B).await.expect(scenario);
    show_records("b", &loaded_b, transcript);
    let loaded_c = tracker.load(REQUEST_C).await.expect(scenario);
    show_records("c", &loaded_c, transcript);
    assert!(
        loaded_c.copies.is_empty() && loaded_c.attestations.is_empty(),
        "{scenario}"
    );

    let labels: Vec<_> = loaded_a
        .copies
        .iter()
        .map(|c| (c.kind, c.label.as_str()))
        .collect();
    assert_eq!(
        labels,
        vec![
            (CopyKind::Backup, "Z-upper"),
            (CopyKind::Backup, "a-early"),
            (CopyKind::Backup, "nightly-1"),
            (CopyKind::Provider, "log-1"),
            (CopyKind::Provider, "nightly-1"),
        ],
        "{scenario}: (kind, label) byte order"
    );
    assert!(
        loaded_b
            .copies
            .iter()
            .all(|c| c.request_event_id == REQUEST_B),
        "{scenario}"
    );

    // A label outside `[A-Za-z0-9._:-]` / 1-80 characters fails the same way
    // on every backend, for a registration and for a gone confirmation, and
    // leaves what `load` returns untouched.
    let too_long = "x".repeat(81);
    for label in ["", too_long.as_str(), "has space", "a/b", "한글"] {
        assert!(
            tracker
                .register(&copy(REQUEST_A, CopyKind::Backup, label, 900, None))
                .await
                .is_err(),
            "{scenario}: register refuses label {label:?}"
        );
        assert!(
            tracker
                .mark_gone(
                    REQUEST_A,
                    CopyKind::Backup,
                    label,
                    900,
                    GoneEvidence::RemovedByOperator,
                )
                .await
                .is_err(),
            "{scenario}: mark_gone refuses label {label:?}"
        );
    }
    assert_eq!(
        tracker.load(REQUEST_A).await.expect(scenario),
        loaded_a,
        "{scenario}: a refused label changes nothing"
    );

    // The ledger's binding to one blob store (8.30): unbound at first, the
    // first id wins and is returned again, a different id keeps the first,
    // and the binding reads back the same.
    let unbound = tracker.blob_store_binding().await.expect(scenario);
    writeln!(
        transcript,
        "retention binding unbound={}",
        unbound.is_none()
    )
    .expect("write transcript");
    assert_eq!(unbound, None, "{scenario}: a fresh ledger is unbound");
    let bound = tracker.bind_blob_store(STORE_A).await.expect(scenario);
    let bound_again = tracker.bind_blob_store(STORE_A).await.expect(scenario);
    let bound_other = tracker.bind_blob_store(STORE_B).await.expect(scenario);
    let read_back = tracker.blob_store_binding().await.expect(scenario);
    writeln!(
        transcript,
        "retention binding first={bound} again={bound_again} other={bound_other} read={}",
        read_back.map_or_else(|| "none".to_owned(), |id| id.to_string())
    )
    .expect("write transcript");
    assert_eq!(bound, STORE_A, "{scenario}: the first binding is returned");
    assert_eq!(
        bound_again, STORE_A,
        "{scenario}: binding again is idempotent"
    );
    assert_eq!(
        bound_other, STORE_A,
        "{scenario}: a different id never replaces the first"
    );
    assert_eq!(
        read_back,
        Some(STORE_A),
        "{scenario}: the binding reads back"
    );
}
