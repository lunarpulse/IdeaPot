// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use ideapot_adapters::determinism::SystemClock;
use ideapot_application::ports::ClockPort;

#[test]
fn system_clock_reports_epoch_millis_and_honors_freeze_semantics() {
    let clock = SystemClock::default();
    let now = clock.now_millis();
    assert!(now > 0, "production time must not be the zero-valued fake");
    assert!(clock.has_window_elapsed(now.saturating_sub(1), 0));

    clock.freeze();
    assert!(clock.is_frozen());
    assert!(!clock.has_window_elapsed(i64::MIN, 0));

    clock.unfreeze();
    assert!(!clock.is_frozen());
}
