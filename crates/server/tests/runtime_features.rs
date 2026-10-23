use std::time::Duration;

#[test]
fn server_runtime_supports_sse_coordination_primitives() {
    let (sender, mut receiver) = tokio::sync::broadcast::channel(1);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime should build");

    runtime.block_on(async move {
        sender.send(7_u64).expect("receiver should be active");
        let value = tokio::time::timeout(Duration::from_secs(1), receiver.recv())
            .await
            .expect("broadcast receive should not time out")
            .expect("broadcast receive should succeed");
        assert_eq!(value, 7);
    });
}

// The router needs a real temporary public directory in this integration test.
#[allow(clippy::disallowed_methods)]
#[test]
fn server_owns_the_extensible_axum_router() {
    use std::sync::Arc;

    use ideapot_application::testkit::fakes::make_in_memory_ledger;

    let public_path =
        std::env::temp_dir().join(format!("ideapot-server-router-{}", std::process::id()));
    std::fs::create_dir_all(&public_path).expect("temporary public directory should exist");
    std::env::set_var("DIOXUS_PUBLIC_PATH", &public_path);

    // The production router is built only over an explicitly injected state.
    // Tests supply a fake ledger reader directly — there is no zero-argument
    // `app_router()` helper that would silently fabricate one.
    let (_, reader) = make_in_memory_ledger();
    let state = Arc::new(ideapot_server::sse::SseState::new(
        Arc::new(ideapot_server::sse::SseHub::default()),
        Arc::new(reader),
        Arc::new(
            ideapot_application::testkit::identity_stub::DevStubIdentity::new(
                "00000000-0000-0000-0000-000000000001",
            ),
        ),
        Arc::new(ideapot_application::testkit::notification_reads::NotificationReads::default()),
        Arc::new(ideapot_adapters::pg::cursor::ChaChaCursorToken::new(
            [1; 32],
        )),
    ));
    let _: axum::Router = ideapot_server::app_router_with_state(state);

    std::env::remove_var("DIOXUS_PUBLIC_PATH");
    std::fs::remove_dir(public_path).expect("temporary public directory should be removable");
}
