//! Integration test: Ping tracer round-trip.
//!
//! Proves the layering composes: kernel → wire → domain → application → stub-adapter.
//! Pattern template — new developers copy this AAA structure for future integration tests.
//!
// TRACER — replaced by real reference aggregate in Story 1.2

use ideapot_adapters::ping_stub::StubPingAdapter;
use ideapot_application::ports::PingPort;
use ideapot_application::{DomainEvent, PingService};
use ideapot_wire::PingWire;

/// Round-trip through the full layer stack via the stub adapter.
#[test]
fn ping_round_trip_via_stub_adapter() {
    // Arrange
    let adapter = StubPingAdapter;
    let tag = "hello-ideapot";

    // Act
    let events = adapter.execute_ping(tag).expect("ping should succeed");

    // Assert
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        DomainEvent::PingPonged {
            tag: "hello-ideapot".into()
        }
    );
}

/// Round-trip through the PingService directly (no adapter).
#[test]
fn ping_service_round_trip() {
    // Arrange
    let wire = PingWire {
        tag: "service-test".into(),
    };

    // Act
    let (events, state) = PingService::ping(&wire).expect("ping should succeed");

    // Assert
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        DomainEvent::PingPonged {
            tag: "service-test".into()
        }
    );
    assert_eq!(state.pong_count, 1);
}

/// Empty tag is rejected by domain logic.
#[test]
fn ping_rejects_empty_tag() {
    // Arrange
    let adapter = StubPingAdapter;

    // Act
    let result = adapter.execute_ping("");

    // Assert
    assert!(result.is_err());
}
