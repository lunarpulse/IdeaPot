// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Fixture ids shared by the deletion test crates.

use ideapot_application::Uuid;

pub fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
