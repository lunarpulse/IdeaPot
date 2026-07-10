use std::collections::BTreeSet;

use ideapot_application::ports::authorization_filter::AuthorizationFilterPort;
use ideapot_application::ports::realtime::EventScope;
use ideapot_application::services::authorization_filter::AllowAllAuthorizationFilter;
use ideapot_application::testkit::authorization_filter_stub::ScriptedAuthorizationFilter;
use ideapot_application::testkit::identity_stub::DevStubIdentity;
use ideapot_application::IdentityPort;
use ideapot_kernel::Uuid;

#[tokio::test]
async fn v1_authorization_filter_resolves_allow_all_from_stub_principal() {
    let identity = DevStubIdentity::new("member-1");
    let principal = identity.current_principal().await.expect("stub principal");
    let filter = AllowAllAuthorizationFilter;

    assert_eq!(
        filter
            .resolve_scope(&principal)
            .await
            .expect("allow-all scope"),
        EventScope::All
    );
}

#[tokio::test]
async fn scripted_filter_proves_scope_is_resolved_per_subscription() {
    let stream = Uuid::from_u128(7);
    let filter = ScriptedAuthorizationFilter::allow(EventScope::Streams(BTreeSet::from([stream])));
    let principal = DevStubIdentity::new("member-2")
        .current_principal()
        .await
        .expect("stub principal");

    assert_eq!(
        filter.resolve_scope(&principal).await.expect("scope"),
        EventScope::Streams(BTreeSet::from([stream]))
    );
    assert_eq!(filter.calls(), 1);
}
