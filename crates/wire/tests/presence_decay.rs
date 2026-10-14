// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use core::time::Duration;

use ideapot_wire::{presence_state, PresenceStateWire};

#[test]
fn age_maps_to_honest_presence_state_at_every_boundary() {
    let cases = [
        (0, PresenceStateWire::Viewing),
        (1, PresenceStateWire::Active),
        (10, PresenceStateWire::Active),
        (29, PresenceStateWire::Active),
        (30, PresenceStateWire::Away),
        (60, PresenceStateWire::Away),
        (120, PresenceStateWire::Away),
        (121, PresenceStateWire::StaleGone),
        (u64::MAX, PresenceStateWire::StaleGone),
    ];

    for (seconds, expected) in cases {
        assert_eq!(
            presence_state(Duration::from_secs(seconds)),
            expected,
            "unexpected state at age {seconds}s"
        );
    }
}

#[test]
fn stale_presence_never_becomes_fresh_again_as_age_increases() {
    for seconds in [121, 180, 3_600, u64::MAX] {
        assert_eq!(
            presence_state(Duration::from_secs(seconds)),
            PresenceStateWire::StaleGone
        );
    }
}
