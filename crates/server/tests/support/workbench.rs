// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The signed-in caller and the workbench command every deletion access test
//! sends through `submit_workbench`.

use ideapot_application::{ports::identity::with_request_principal, Principal};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::workbench::submit_workbench;
use ideapot_wire::workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire};

/// The human `id` signs in as.
pub fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// `action` as `who`'s workbench command `command_id` on `topic_id`.
pub async fn submit(
    who: Uuid,
    command_id: Uuid,
    topic_id: Uuid,
    action: WorkbenchActionWire,
) -> Result<WorkbenchResultWire, dioxus::prelude::ServerFnError> {
    with_request_principal(
        Some(actor(who)),
        submit_workbench(WorkbenchCommandWire {
            command_id,
            topic_id,
            action,
        }),
    )
    .await
}

/// A one-line markdown memo registered for `audience`.
pub fn memo(title: &str, audience: &str) -> WorkbenchActionWire {
    WorkbenchActionWire::RegisterMaterial {
        filename: "memo.md".into(),
        title: title.into(),
        body: format!("# {title} body"),
        audience: audience.into(),
        original_location: None,
        source_revision: None,
        authored_at_micros: None,
        attachment: None,
        interpretation: None,
        position: None,
        offline: None,
    }
}
