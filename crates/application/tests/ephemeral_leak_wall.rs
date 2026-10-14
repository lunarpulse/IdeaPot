// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

#[test]
fn ephemeral_leak_canary_rejects_presence_to_domain_event_conversion() {
    trybuild::TestCases::new()
        .compile_fail("tests/ephemeral_leak_wall/presence_into_domain_event.rs");
}
