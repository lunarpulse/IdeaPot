// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Stored-text references of the deletion test crates.

use ideapot_application::ContentRef;

use super::ids::id;

pub fn reference(content: u128) -> ContentRef {
    ContentRef {
        content_id: id(content),
        version: 1,
    }
}
