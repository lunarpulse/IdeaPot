// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The fake online source of the e2e profiles: documents on 0.0.0.0:8090,
//! the control API on 0.0.0.0:8091, documents loaded from the fixture file
//! named by `CONNECTOR_FAKE_FIXTURE`. When `CONNECTOR_FAKE_GIT_FIXTURE` names
//! a fixture file too, a fake Git host answers on 0.0.0.0:8092; when
//! `CONNECTOR_FAKE_SLACK_FIXTURE` does, a fake Slack workspace answers on
//! 0.0.0.0:8093. Their control routes join the control API. Test-kit only.
use ideapot_adapters::connector::fake::FakeSource;
use ideapot_adapters::connector::fake_git::FakeGitHost;
use ideapot_adapters::connector::fake_slack::FakeSlackHost;

async fn fixture(variable: &str) -> Option<String> {
    let path = std::env::var(variable).ok()?;
    Some(
        tokio::fs::read_to_string(&path)
            .await
            .expect("the fixture file must be readable"),
    )
}

async fn listener(address: &str) -> tokio::net::TcpListener {
    tokio::net::TcpListener::bind(address)
        .await
        .unwrap_or_else(|_| panic!("port {address}"))
}

fn serve(
    running: &mut tokio::task::JoinSet<std::io::Result<()>>,
    listener: tokio::net::TcpListener,
    router: axum::Router,
) {
    running.spawn(async move { axum::serve(listener, router).await });
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let path = std::env::var("CONNECTOR_FAKE_FIXTURE")
        .expect("CONNECTOR_FAKE_FIXTURE must name the fixture file");
    let text = tokio::fs::read_to_string(&path)
        .await
        .expect("the fixture file must be readable");
    let source = FakeSource::from_fixture(&text).unwrap_or_else(|error| panic!("{error}"));
    let mut control = source.control_router();
    let mut running = tokio::task::JoinSet::new();
    serve(
        &mut running,
        listener("0.0.0.0:8090").await,
        source.documents_router(),
    );
    if let Some(text) = fixture("CONNECTOR_FAKE_GIT_FIXTURE").await {
        let host = FakeGitHost::from_fixture(&text).unwrap_or_else(|error| panic!("{error}"));
        control = control.merge(host.control_router());
        serve(
            &mut running,
            listener("0.0.0.0:8092").await,
            host.api_router(),
        );
    }
    if let Some(text) = fixture("CONNECTOR_FAKE_SLACK_FIXTURE").await {
        let host = FakeSlackHost::from_fixture(&text).unwrap_or_else(|error| panic!("{error}"));
        control = control.merge(host.control_router());
        serve(
            &mut running,
            listener("0.0.0.0:8093").await,
            host.api_router(),
        );
    }
    serve(&mut running, listener("0.0.0.0:8091").await, control);
    while let Some(stopped) = running.join_next().await {
        stopped
            .expect("a fake source task failed")
            .expect("the fake source stopped");
    }
}
