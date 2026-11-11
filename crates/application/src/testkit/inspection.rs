// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Inspection helpers for serialized reads in integration tests: identifier
//! leaks and top-level JSON keys.

use std::collections::{BTreeMap, BTreeSet};

use ideapot_kernel::Uuid;
use serde::de::IgnoredAny;

/// Any hyphenated UUID, whatever its version.
pub fn contains_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

/// Every hyphenated UUID in a serialized response.
pub fn uuids(text: &str) -> BTreeSet<Uuid> {
    (0..text.len().saturating_sub(35))
        .filter_map(|start| text.get(start..start + 36))
        .filter_map(|window| Uuid::parse_str(window).ok())
        .collect()
}

/// The sorted top-level keys of one serialized JSON object.
pub fn json_keys(json: &str) -> Vec<String> {
    serde_json::from_str::<BTreeMap<String, IgnoredAny>>(json)
        .expect("JSON object")
        .into_keys()
        .collect()
}

std::thread_local! {
    static COMMON_IMPACT_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts one derivation of the impacts every member can see (a `derive` pass
/// per current member). A test seam: the count is per thread, so a test that
/// runs one read on its own thread reads an exact delta.
pub(crate) fn count_common_impact_pass() {
    COMMON_IMPACT_PASSES.with(|passes| passes.set(passes.get() + 1));
}

/// How many times this thread derived the impacts every member can see.
pub fn common_impact_passes() -> usize {
    COMMON_IMPACT_PASSES.with(std::cell::Cell::get)
}
