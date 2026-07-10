use std::collections::BTreeSet;

use ideapot_application::ports::delivery_fault::{DeliveryFault, DeliveryFaultPort};
use ideapot_application::testkit::delivery_fault_stub::ScriptedDeliveryFaultPort;
use ideapot_server::realtime_truth::{run_realtime_truth_harness, run_realtime_truth_harness_with};

/// Mild loss budget for the golden/NFR sample: rare drops, periodic delays and
/// reorders — enough to exercise recovery without breaching the 0.1% drop rate.
fn fault_script() -> impl DeliveryFaultPort {
    let mut script = vec![DeliveryFault::Pass; 2_000];
    for index in (19..script.len()).step_by(20) {
        script[index] = DeliveryFault::Delay { millis: 350 };
    }
    for index in (36..script.len()).step_by(37) {
        script[index] = DeliveryFault::Reorder;
    }
    script[1_999] = DeliveryFault::Drop;
    ScriptedDeliveryFaultPort::new(script)
}

#[test]
fn realtime_truth_harness_meets_nfr7_and_converges_state() {
    let report = run_realtime_truth_harness(&fault_script());

    assert!(report.sample_n >= 10_000, "{report:?}");
    assert_eq!(report.sessions, 3);
    assert_eq!(report.active_editors_per_session, 50);
    assert_eq!(report.observers_per_session, 100);
    assert_eq!(report.events_per_session, 100);
    assert!(report.connections_per_server <= 500);
    assert!(report.propagation_p95_ms <= 500, "{report:?}");
    assert!(report.propagation_p99_ms <= 1_000, "{report:?}");
    assert!(report.reconnect_catchup_p95_ms <= 2_000, "{report:?}");
    assert!(
        report.dropped_attempts * 1_000 < report.sample_n,
        "{report:?}"
    );
    assert!(report.last_event_id_gap_free, "{report:?}");
    assert!(report.state_converged, "{report:?}");
    assert_eq!(report.recovery_gaps, 0, "{report:?}");
    assert_eq!(
        report.to_golden_json(),
        include_str!("golden/realtime_truth.json").trim_end()
    );
}

#[test]
fn fault_recovery_reconverges_state_from_post_delivery_replay() {
    // Every frame is dropped on the live path; replay must recover the full
    // projection. Convergence is computed from post-delivery state, so this
    // only passes if reconnect replay actually re-delivered every cursor.
    let all_dropped = ScriptedDeliveryFaultPort::new(vec![DeliveryFault::Drop]);
    let report = run_realtime_truth_harness(&all_dropped);

    assert_eq!(report.dropped_attempts, report.sample_n, "{report:?}");
    assert_eq!(report.replayed_events, report.sample_n, "{report:?}");
    assert!(report.last_event_id_gap_free, "{report:?}");
    assert!(report.state_converged, "{report:?}");
    assert_eq!(report.recovery_gaps, 0, "{report:?}");
}

#[test]
fn omitted_replay_event_surfaces_as_gap_not_silent_convergence() {
    // A committed event omitted from replay must be detected as a gap, never
    // silently converged. This fails if the harness force-copies the
    // authoritative cursor set instead of recovering through a replay batch.
    let all_dropped = ScriptedDeliveryFaultPort::new(vec![DeliveryFault::Drop]);
    let omissions: BTreeSet<u64> = [50_u64].into_iter().collect();
    let report = run_realtime_truth_harness_with(&all_dropped, &omissions);

    assert!(!report.last_event_id_gap_free, "{report:?}");
    assert!(!report.state_converged, "{report:?}");
    assert!(report.recovery_gaps > 0, "{report:?}");
}
