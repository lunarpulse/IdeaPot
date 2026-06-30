// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! IdentityPort dev-stub tests — Story 1.5a Task 5b.
//!
//! Proves the dev-stub returns a fixed principal, that `Principal.actor`
//! is the kernel `Actor` type, and that the unauthenticated path returns `None`.

#![allow(clippy::unwrap_used)]

use ideapot_application::ports::identity::IdentityPort;
use ideapot_application::testkit::identity_stub::DevStubIdentity;
use ideapot_application::{Actor, ActorKind};

#[tokio::test]
async fn dev_stub_returns_fixed_principal() {
    let stub = DevStubIdentity::new("alice");
    let principal = stub
        .current_principal()
        .await
        .expect("dev-stub always returns its fixed principal");
    assert_eq!(principal.actor.kind, ActorKind::Human);
    assert_eq!(principal.actor.id, "alice");
}

#[tokio::test]
async fn principal_uses_existing_kernel_actor() {
    // Principal.actor MUST be kernel::hashchain::Actor — never a parallel
    // wire-only type. Structural equality against a kernel-constructed Actor
    // proves they are the same type (comparable), not just same-named.
    let principal = DevStubIdentity::new("bob")
        .current_principal()
        .await
        .unwrap();
    let kernel_actor = Actor {
        kind: ActorKind::Human,
        id: "bob".to_string(),
    };
    assert_eq!(
        principal.actor, kernel_actor,
        "Principal.actor is not the kernel Actor type"
    );
}

#[tokio::test]
async fn unauthenticated_stub_returns_none() {
    let stub = DevStubIdentity::unauthenticated();
    assert!(
        stub.current_principal().await.is_none(),
        "unauthenticated stub must return None"
    );
}
