// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The fixture person of the deletion test crates.

use ideapot_application::{Actor, ActorKind, Principal};

use super::ids::id;

pub fn person(who: u128) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id(who).to_string(),
        },
    }
}
