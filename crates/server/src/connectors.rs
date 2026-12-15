// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Composition of the online-source fetcher (epic 11).
use ideapot_adapters::connector::{
    ConnectorFetcher, FileCredentialStore, GitFetcher, SlackFetcher, WebFetcher,
};
use ideapot_application::connectors_config::ConnectorsConfig;
use ideapot_application::ConnectorFetchPort;
use std::sync::Arc;

/// The fetcher for `IDEAPOT_CONNECTORS_CONFIG` (secrets under
/// `IDEAPOT_CONNECTOR_SECRETS_DIR`): unset or empty means no online sources.
/// A file that cannot be read or is invalid, or a credentialed connection
/// without a secrets directory, is an error whose text never includes the
/// file's content.
pub async fn connector_from_env() -> Result<Arc<dyn ConnectorFetchPort>, String> {
    let path = std::env::var("IDEAPOT_CONNECTORS_CONFIG").ok();
    let secrets = std::env::var(ideapot_adapters::connector::credential::SECRETS_DIR_ENV).ok();
    connector_from_path(path.as_deref(), secrets.as_deref()).await
}

/// [`connector_from_env`] for explicit values (`None` or blank path: no
/// sources).
pub async fn connector_from_path(
    path: Option<&str>,
    secrets_dir: Option<&str>,
) -> Result<Arc<dyn ConnectorFetchPort>, String> {
    let config = match path.filter(|path| !path.trim().is_empty()) {
        Some(path) => {
            let text = tokio::fs::read_to_string(path)
                .await
                .map_err(|_| "connectors config: the file could not be read".to_owned())?;
            ConnectorsConfig::parse(&text)?
        }
        None => ConnectorsConfig::empty(),
    };
    let credentials = FileCredentialStore::open(&config, secrets_dir)
        .await
        .map_err(|problem| problem.to_string())?;
    let git = GitFetcher::new(config.clone())?;
    let slack = config
        .slack_connections()
        .next()
        .map(|_| SlackFetcher::new(config.clone()))
        .transpose()?;
    let web = WebFetcher::new(config, credentials)?;
    let fetcher = ConnectorFetcher::new(web, git);
    Ok(Arc::new(match slack {
        Some(slack) => fetcher.with_slack(slack),
        None => fetcher,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
      { "id": "fake-docs", "kind": "web", "label": "Fake team docs",
        "boundary": "connection_internal", "network": "private",
        "origins": ["http://connector-fake:8090"], "auth": {"scheme": "none"} } ] }"#;

    const CREDENTIALED: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
      { "id": "fake-auth-docs", "kind": "web", "label": "Fake authenticated docs",
        "boundary": "connection_internal", "network": "private",
        "origins": ["http://auth-docs.connector-fake.test:8090"],
        "auth": {"scheme": "bearer", "secret_file": "fake-auth-docs-token"},
        "allow_http_credentials": true } ] }"#;

    async fn temp_file(name: &str, text: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "ideapot-connectors-{name}-{}.json",
            ideapot_kernel::Uuid::new_v4()
        ));
        tokio::fs::write(&path, text).await.expect("temp config");
        path
    }

    #[tokio::test]
    async fn no_path_or_a_blank_one_means_no_online_sources() {
        for path in [None, Some(""), Some("   ")] {
            let fetcher = connector_from_path(path, None).await.expect("empty config");
            assert!(fetcher.config().connections().is_empty(), "{path:?}");
        }
    }

    #[tokio::test]
    async fn a_valid_file_configures_its_connections() {
        let path = temp_file("valid", VALID).await;
        let fetcher = connector_from_path(path.to_str(), None)
            .await
            .expect("config");
        let ids: Vec<_> = fetcher
            .config()
            .connections()
            .iter()
            .map(|connection| connection.id())
            .collect();
        assert_eq!(ids, ["fake-docs"]);
        let _ = tokio::fs::remove_file(path).await;
    }

    #[tokio::test]
    async fn a_git_connection_is_composed_beside_the_web_ones() {
        let path = temp_file(
            "git",
            r#"{ "version": 4, "basis": "fixture", "connections": [
              { "id": "fake-docs", "kind": "web", "label": "Fake team docs",
                "boundary": "connection_internal", "network": "private",
                "origins": ["http://connector-fake:8090"], "auth": {"scheme": "none"} },
              { "id": "fake-git", "kind": "git", "label": "Fake Git host", "network": "private",
                "api_base": "http://git.connector-fake.test:8092/api/v3",
                "repositories": ["team/handbook"], "auth": {"scheme": "none"} } ] }"#,
        )
        .await;
        let fetcher = connector_from_path(path.to_str(), None)
            .await
            .expect("config");
        assert!(fetcher.config().web("fake-docs").is_some());
        assert!(fetcher.config().git("fake-git").is_some());
        let _ = tokio::fs::remove_file(path).await;
    }

    #[tokio::test]
    async fn a_slack_connection_needs_a_secrets_directory_and_a_version_three_file_is_refused() {
        let slack = temp_file(
            "slack",
            r#"{ "version": 4, "basis": "fixture", "connections": [
              { "id": "fake-slack", "kind": "slack", "label": "Fake Slack", "network": "private",
                "api_origin": "http://slack.connector-fake.test:8093",
                "workspace_url": "https://fake-workspace.slack.test",
                "auth": {"scheme": "bearer", "secret_file": "fake-slack-token"},
                "allow_http_credentials": true } ] }"#,
        )
        .await;
        // Its bearer credential makes the secrets directory a startup need.
        let error = connector_from_path(slack.to_str(), None)
            .await
            .err()
            .expect("a startup error");
        assert_eq!(
            error,
            "IDEAPOT_CONNECTOR_SECRETS_DIR must name a directory when a connector needs credentials"
        );
        let old = temp_file(
            "version-three",
            r#"{ "version": 3, "basis": "fixture", "connections": [] }"#,
        )
        .await;
        let error = connector_from_path(old.to_str(), None)
            .await
            .err()
            .expect("a startup error");
        assert_eq!(
            error,
            "connectors config: unsupported version 3 (expected 4)"
        );
        let _ = tokio::fs::remove_file(slack).await;
        let _ = tokio::fs::remove_file(old).await;
    }

    #[tokio::test]
    async fn an_unreadable_or_invalid_file_stops_startup_without_echoing_its_content() {
        let secret = "SECRET-CONNECTOR-VALUE";
        let invalid = temp_file(
            "invalid",
            &format!(r#"{{"version":4,"basis":"b","connections":[],"token":"{secret}"}}"#),
        )
        .await;
        let garbage = temp_file("garbage", &format!("not json {secret}")).await;
        let missing = invalid.with_extension("absent");
        for path in [&invalid, &garbage, &missing] {
            let error = connector_from_path(path.to_str(), None)
                .await
                .err()
                .expect("a startup error");
            assert!(error.starts_with("connectors config: "), "{error}");
            assert!(!error.contains(secret), "{error}");
        }
        let _ = tokio::fs::remove_file(invalid).await;
        let _ = tokio::fs::remove_file(garbage).await;
    }

    #[tokio::test]
    async fn a_credentialed_connection_needs_a_secrets_directory_at_startup() {
        let path = temp_file("credentialed", CREDENTIALED).await;
        let sentence =
            "IDEAPOT_CONNECTOR_SECRETS_DIR must name a directory when a connector needs credentials";
        let file = temp_file("not-a-directory", "x").await;
        for dir in [
            None,
            Some(""),
            file.to_str(),
            Some("/nonexistent-secrets-dir"),
        ] {
            let error = connector_from_path(path.to_str(), dir)
                .await
                .err()
                .expect("a startup error");
            assert_eq!(error, sentence, "{dir:?}");
        }
        // A directory is enough: a missing secret FILE is not a startup error.
        let dir = std::env::temp_dir().join(format!(
            "ideapot-connectors-dir-{}",
            ideapot_kernel::Uuid::new_v4()
        ));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
                .await
                .unwrap();
        }
        let fetcher = connector_from_path(path.to_str(), dir.to_str())
            .await
            .expect("directory configured");
        assert_eq!(fetcher.config().connections().len(), 1);
        // A directory that others can write is refused with its own sentence.
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777))
                .await
                .unwrap();
        }
        let error = connector_from_path(path.to_str(), dir.to_str())
            .await
            .err()
            .expect("a startup error");
        assert_eq!(
            error,
            "IDEAPOT_CONNECTOR_SECRETS_DIR must not be writable by its group or by others"
        );
        let _ = tokio::fs::remove_dir_all(dir).await;
        let _ = tokio::fs::remove_file(path).await;
        let _ = tokio::fs::remove_file(file).await;
    }
}
