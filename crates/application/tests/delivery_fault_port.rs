use ideapot_application::ports::delivery_fault::{
    DeliveryAttempt, DeliveryFault, DeliveryFaultPort,
};
use ideapot_application::testkit::delivery_fault_stub::ScriptedDeliveryFaultPort;

#[test]
fn scripted_delivery_faults_drive_drop_delay_and_reorder() {
    let faults = ScriptedDeliveryFaultPort::new(vec![
        DeliveryFault::Pass,
        DeliveryFault::Drop,
        DeliveryFault::Delay { millis: 350 },
        DeliveryFault::Reorder,
    ]);

    let expected = [
        DeliveryFault::Pass,
        DeliveryFault::Drop,
        DeliveryFault::Delay { millis: 350 },
        DeliveryFault::Reorder,
        DeliveryFault::Pass,
    ];
    for (ordinal, expected_fault) in expected.into_iter().enumerate() {
        let attempt = DeliveryAttempt {
            ordinal: ordinal as u64,
            cursor: 10 + ordinal as u64,
            connection_id: 3,
        };
        assert_eq!(faults.fault_for(&attempt), expected_fault);
    }
}

#[test]
fn empty_script_is_fail_safe_pass_through() {
    let faults = ScriptedDeliveryFaultPort::new(Vec::new());
    assert_eq!(
        faults.fault_for(&DeliveryAttempt {
            ordinal: 99,
            cursor: 7,
            connection_id: 4,
        }),
        DeliveryFault::Pass
    );
}
