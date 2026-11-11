// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The fake online source of the e2e profiles: documents on 0.0.0.0:8090,
//! the control API on 0.0.0.0:8091, documents loaded from the fixture file
//! named by `CONNECTOR_FAKE_FIXTURE`. Test-kit only.
use ideapot_adapters::connector::fake::FakeSource;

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
    source
        .serve(documents, control)
        .await
        .expect("the fake source stopped");
}
