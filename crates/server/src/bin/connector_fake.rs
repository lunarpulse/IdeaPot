// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The fake online source of the e2e profiles: documents on 0.0.0.0:8090,
//! the control API on 0.0.0.0:8091, documents loaded from the fixture file
//! named by `CONNECTOR_FAKE_FIXTURE`. When `CONNECTOR_FAKE_GIT_FIXTURE` names
//! a fixture file too, a fake Git host answers on 0.0.0.0:8092 and its control
//! routes join the control API. Test-kit only.
use ideapot_adapters::connector::fake::FakeSource;
use ideapot_adapters::connector::fake_git::FakeGitHost;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let path = std::env::var("CONNECTOR_FAKE_FIXTURE")
        .expect("CONNECTOR_FAKE_FIXTURE must name the fixture file");
    let text = tokio::fs::read_to_string(&path)
        .await
        .expect("the fixture file must be readable");
    let source = FakeSource::from_fixture(&text).unwrap_or_else(|error| panic!("{error}"));
    let documents = tokio::net::TcpListener::bind("0.0.0.0:8090")
        .await
        .expect("documents port 8090");
    let control = tokio::net::TcpListener::bind("0.0.0.0:8091")
        .await
        .expect("control port 8091");
    let Ok(git_path) = std::env::var("CONNECTOR_FAKE_GIT_FIXTURE") else {
        source
            .serve(documents, control)
            .await
            .expect("the fake source stopped");
        return;
    };
    let git_text = tokio::fs::read_to_string(&git_path)
        .await
        .expect("the Git fixture file must be readable");
    let host = FakeGitHost::from_fixture(&git_text).unwrap_or_else(|error| panic!("{error}"));
    let git = tokio::net::TcpListener::bind("0.0.0.0:8092")
        .await
        .expect("Git port 8092");
    host.serve_with(&source, documents, control, git)
        .await
        .expect("the fake source stopped");
}
