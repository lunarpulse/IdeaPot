// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Helpers the unit tests of this crate share.

/// Whether `text` holds anything shaped like a UUID: 36 bytes of hex digits
/// and hyphens at the 8-4-4-4-12 positions, whatever precedes or follows.
pub(crate) fn has_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}
