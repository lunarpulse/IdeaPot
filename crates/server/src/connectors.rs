// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Composition of the online-source fetcher (epic 11).
use ideapot_adapters::connector::WebFetcher;
use ideapot_application::connectors_config::ConnectorsConfig;
use ideapot_application::ConnectorFetchPort;
use std::sync::Arc;

/// The fetcher for `IDEAPOT_CONNECTORS_CONFIG`: unset or empty means no
/// online sources. A file that cannot be read or is invalid is an error
/// whose text never includes the file's content.
pub async fn connector_from_env() -> Result<Arc<dyn ConnectorFetchPort>, String> {
    let path = std::env::var("IDEAPOT_CONNECTORS_CONFIG").ok();
    connector_from_path(path.as_deref()).await
}

/// [`connector_from_env`] for an explicit path (`None` or blank: no sources).
pub async fn connector_from_path(
    path: Option<&str>,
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
    Ok(Arc::new(WebFetcher::new(config)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{ "version": 1, "basis": "fixture", "connections": [
      { "id": "fake-docs", "kind": "web", "label": "Fake team docs",
        "boundary": "connection_internal", "network": "private",
        "origins": ["http://connector-fake:8090"] } ] }"#;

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
            let fetcher = connector_from_path(path).await.expect("empty config");
            assert!(fetcher.config().connections().is_empty(), "{path:?}");
        }
    }

    #[tokio::test]
    async fn a_valid_file_configures_its_connections() {
        let path = temp_file("valid", VALID).await;
        let fetcher = connector_from_path(path.to_str()).await.expect("config");
        let ids: Vec<_> = fetcher
            .config()
            .connections()
            .iter()
            .map(|connection| connection.id.as_str())
            .collect();
        assert_eq!(ids, ["fake-docs"]);
        let _ = tokio::fs::remove_file(path).await;
    }

    #[tokio::test]
    async fn an_unreadable_or_invalid_file_stops_startup_without_echoing_its_content() {
        let secret = "SECRET-CONNECTOR-VALUE";
        let invalid = temp_file(
            "invalid",
            &format!(r#"{{"version":1,"basis":"b","connections":[],"token":"{secret}"}}"#),
        )
        .await;
        let garbage = temp_file("garbage", &format!("not json {secret}")).await;
        let missing = invalid.with_extension("absent");
        for path in [&invalid, &garbage, &missing] {
            let error = connector_from_path(path.to_str())
                .await
                .err()
                .expect("a startup error");
            assert!(error.starts_with("connectors config: "), "{error}");
            assert!(!error.contains(secret), "{error}");
        }
        let _ = tokio::fs::remove_file(invalid).await;
        let _ = tokio::fs::remove_file(garbage).await;
    }
}
