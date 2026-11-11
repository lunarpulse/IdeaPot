// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Helpers the wire integration tests share.

/// Whether `text` holds a canonical UUID spelling (8-4-4-4-12 hex digits).
pub fn has_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    let groups = [8usize, 4, 4, 4, 12];
    'start: for start in 0..bytes.len() {
        let mut at = start;
        for (index, length) in groups.iter().enumerate() {
            if index > 0 {
                if bytes.get(at) != Some(&b'-') {
                    continue 'start;
                }
                at += 1;
            }
            for _ in 0..*length {
                if !bytes.get(at).is_some_and(u8::is_ascii_hexdigit) {
                    continue 'start;
                }
                at += 1;
            }
        }
        return true;
    }
    false
}
