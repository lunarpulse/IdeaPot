//! `connectors check`: the operator's diagnosis of the connection secrets.
//!
//! Reads `IDEAPOT_CONNECTORS_CONFIG` and `IDEAPOT_CONNECTOR_SECRETS_DIR` and
//! prints one fixed line per connection: whether it needs no credential, has
//! a usable one, or why not. It reads each secret file through the same
//! [`FileCredentialStore`] the server uses and never prints a value, a
//! length, a hash, a prefix or a path.
//!
//! Exit status: 0 every credentialed connection is ready, 1 at least one is
//! not (or the secrets directory is unusable), 2 usage or configuration
//! error.

use ideapot_adapters::connector::credential::SecretsDirProblem;
use ideapot_adapters::connector::FileCredentialStore;
use ideapot_application::connectors_config::{ConnectorAuth, ConnectorsConfig};
use ideapot_application::ConnectorCredentialPort;

/// What the command writes and the status it ends with.
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
    pub code: i32,
}

impl Report {
    fn usage(message: &str) -> Self {
        Self {
            stdout: Vec::new(),
            stderr: vec![message.to_owned()],
            code: 2,
        }
    }
}

/// Runs the check for `args` (what follows `connectors`) against the given
/// config file path and secrets directory.
pub async fn run(args: &[String], config_path: Option<&str>, secrets_dir: Option<&str>) -> Report {
    if !matches!(args, [command] if command == "check") {
        return Report::usage("expected: connectors check");
    }
    let Some(path) = config_path.filter(|path| !path.trim().is_empty()) else {
        return Report::usage("IDEAPOT_CONNECTORS_CONFIG is not set");
    };
    let Ok(text) = tokio::fs::read_to_string(path).await else {
        return Report::usage("connectors config: the file could not be read");
    };
    let config = match ConnectorsConfig::parse(&text) {
        Ok(config) => config,
        Err(error) => return Report::usage(&error),
    };
    let store = match FileCredentialStore::open(&config, secrets_dir).await {
        Ok(store) => store,
        Err(problem) => {
            let line = match problem {
                SecretsDirProblem::NotSet => {
                    "connector secrets directory is not set (IDEAPOT_CONNECTOR_SECRETS_DIR)"
                        .to_owned()
                }
                SecretsDirProblem::NotUsable | SecretsDirProblem::Writable => problem.to_string(),
            };
            return Report {
                stdout: Vec::new(),
                stderr: vec![line],
                code: 1,
            };
        }
    };
    let mut stdout = Vec::new();
    let mut code = 0;
    for connection in config.connections() {
        let id = connection.id();
        match connection.auth() {
            ConnectorAuth::None => stdout.push(format!("{id}: no credential needed")),
            ConnectorAuth::Bearer { secret_file } => match store.read(secret_file).await {
                Ok(_) => stdout.push(format!("{id}: credential ready")),
                Err(problem) => {
                    code = 1;
                    stdout.push(format!(
                        "{id}: no credential \u{2014} {}",
                        problem.describe()
                    ));
                }
            },
        }
    }
    Report {
        stdout,
        stderr: Vec::new(),
        code,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use ideapot_application::CredentialProblem;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    const PLANTED: &str = "ideapot-planted-0123456789abcdef0123456789abcdef";

    const CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
      { "id": "fake-docs", "kind": "web", "label": "Docs", "boundary": "connection_internal",
        "network": "private", "origins": ["http://connector-fake:8090"], "auth": {"scheme": "none"} },
      { "id": "fake-auth-docs", "kind": "web", "label": "Auth docs",
        "boundary": "connection_internal", "network": "private",
        "origins": ["http://auth-docs.connector-fake.test:8090"],
        "auth": {"scheme": "bearer", "secret_file": "fake-auth-docs-token"},
        "allow_http_credentials": true } ] }"#;

    struct Lab(PathBuf);

    impl Lab {
        async fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "ideapot-cli-connectors-{}",
                ideapot_kernel::Uuid::new_v4()
            ));
            tokio::fs::create_dir_all(&dir).await.unwrap();
            tokio::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
                .await
                .unwrap();
            tokio::fs::write(dir.join("connectors.json"), CONFIG)
                .await
                .unwrap();
            Self(dir)
        }

        async fn secret(&self, bytes: &[u8], mode: u32) {
            let path = self.0.join("fake-auth-docs-token");
            tokio::fs::write(&path, bytes).await.unwrap();
            tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
                .await
                .unwrap();
        }

        fn config(&self) -> PathBuf {
            self.0.join("connectors.json")
        }

        async fn check(&self, dir: Option<&Path>) -> Report {
            run(
                &["check".to_owned()],
                self.config().to_str(),
                dir.and_then(Path::to_str),
            )
            .await
        }
    }

    fn lines(report: &Report) -> Vec<&str> {
        report.stdout.iter().map(String::as_str).collect()
    }

    #[tokio::test]
    async fn a_ready_credential_exits_zero_without_printing_the_value() {
        let lab = Lab::new().await;
        lab.secret(format!("{PLANTED}\n").as_bytes(), 0o600).await;
        let report = lab.check(Some(&lab.0)).await;
        assert_eq!(
            lines(&report),
            [
                "fake-docs: no credential needed",
                "fake-auth-docs: credential ready"
            ]
        );
        assert_eq!(report.code, 0);
        assert!(report.stderr.is_empty());
        let everything = format!("{:?}", report);
        assert!(!everything.contains(PLANTED));
        assert!(!everything.contains(&PLANTED[..8]));
        assert!(!everything.contains(&PLANTED.len().to_string()));
        let _ = tokio::fs::remove_dir_all(&lab.0).await;
    }

    #[tokio::test]
    async fn every_unusable_file_has_one_fixed_line_and_exits_one() {
        let lab = Lab::new().await;
        let expected = |reason: &str| {
            vec![
                "fake-docs: no credential needed".to_owned(),
                format!("fake-auth-docs: no credential \u{2014} {reason}"),
            ]
        };
        // Missing.
        let report = lab.check(Some(&lab.0)).await;
        assert_eq!(report.stdout, expected("file not found"));
        assert_eq!(report.code, 1);
        for (bytes, mode, reason) in [
            (
                &b"tokA"[..],
                0o644,
                "permissions too open (allow owner and group read only)",
            ),
            (&b""[..], 0o600, "empty"),
            (&[b'a'; 8193][..], 0o600, "larger than 8192 bytes"),
            (
                &b"tok A"[..],
                0o600,
                "contains characters other than visible ASCII",
            ),
        ] {
            lab.secret(bytes, mode).await;
            let report = lab.check(Some(&lab.0)).await;
            assert_eq!(report.stdout, expected(reason), "{reason}");
            assert_eq!(report.code, 1);
        }
        // The sentences come from the adapter's closed vocabulary.
        assert_eq!(CredentialProblem::NotFound.describe(), "file not found");
        // A directory and a link out of the directory.
        tokio::fs::remove_file(lab.0.join("fake-auth-docs-token"))
            .await
            .unwrap();
        tokio::fs::create_dir(lab.0.join("fake-auth-docs-token"))
            .await
            .unwrap();
        assert_eq!(
            lab.check(Some(&lab.0)).await.stdout,
            expected("not a regular file")
        );
        tokio::fs::remove_dir(lab.0.join("fake-auth-docs-token"))
            .await
            .unwrap();
        let outside = Lab::new().await;
        outside.secret(PLANTED.as_bytes(), 0o600).await;
        tokio::fs::symlink(
            outside.0.join("fake-auth-docs-token"),
            lab.0.join("fake-auth-docs-token"),
        )
        .await
        .unwrap();
        let report = lab.check(Some(&lab.0)).await;
        assert_eq!(report.stdout, expected("outside the secrets directory"));
        assert!(!format!("{report:?}").contains(PLANTED));
        let _ = tokio::fs::remove_dir_all(&lab.0).await;
        let _ = tokio::fs::remove_dir_all(&outside.0).await;
    }

    #[tokio::test]
    async fn the_secrets_directory_must_be_set_and_usable() {
        let lab = Lab::new().await;
        let report = lab.check(None).await;
        assert_eq!(
            report.stderr,
            ["connector secrets directory is not set (IDEAPOT_CONNECTOR_SECRETS_DIR)"]
        );
        assert!(report.stdout.is_empty());
        assert_eq!(report.code, 1);
        let report = lab.check(Some(&lab.0.join("absent"))).await;
        assert_eq!(
            report.stderr,
            ["IDEAPOT_CONNECTOR_SECRETS_DIR must name a directory when a connector needs credentials"]
        );
        assert_eq!(report.code, 1);
        let _ = tokio::fs::remove_dir_all(&lab.0).await;
    }

    #[tokio::test]
    async fn usage_and_configuration_errors_exit_two() {
        let lab = Lab::new().await;
        let config = lab.config();
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        for bad in [
            args(&[]),
            args(&["check", "extra"]),
            args(&["check", "--unknown"]),
            args(&["--unknown"]),
            args(&["verify"]),
            args(&["check", "--json"]),
        ] {
            let report = run(&bad, config.to_str(), lab.0.to_str()).await;
            assert_eq!(report.code, 2, "{bad:?}");
            assert_eq!(report.stderr, ["expected: connectors check"]);
            assert!(report.stdout.is_empty());
        }
        for path in [None, Some(""), Some("  ")] {
            let report = run(&args(&["check"]), path, lab.0.to_str()).await;
            assert_eq!(report.code, 2);
            assert_eq!(report.stderr, ["IDEAPOT_CONNECTORS_CONFIG is not set"]);
        }
        let missing = lab.0.join("absent.json");
        let report = run(&args(&["check"]), missing.to_str(), lab.0.to_str()).await;
        assert_eq!(report.code, 2);
        // A config that carries a value-looking key is refused without echo.
        tokio::fs::write(
            lab.config(),
            format!(r#"{{"version":4,"basis":"b","connections":[],"token":"{PLANTED}"}}"#),
        )
        .await
        .unwrap();
        let report = run(&args(&["check"]), config.to_str(), lab.0.to_str()).await;
        assert_eq!(report.code, 2);
        assert!(!format!("{report:?}").contains(PLANTED));
        let _ = tokio::fs::remove_dir_all(&lab.0).await;
    }
    const GIT_CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
      { "id": "fake-git", "kind": "git", "label": "Git", "network": "private",
        "api_base": "http://git.connector-fake.test:8092/api/v3",
        "repositories": ["team/handbook"],
        "auth": {"scheme": "bearer", "secret_file": "fake-auth-docs-token"},
        "allow_http_credentials": true },
      { "id": "open-git", "kind": "git", "label": "Open Git", "network": "public",
        "api_base": "https://git.example.test", "repositories": ["team/open"],
        "auth": {"scheme": "none"} } ] }"#;

    #[tokio::test]
    async fn a_git_connection_is_checked_like_a_web_one() {
        let lab = Lab::new().await;
        tokio::fs::write(lab.config(), GIT_CONFIG).await.unwrap();
        let report = lab.check(Some(&lab.0)).await;
        assert_eq!(
            report.stdout,
            [
                "fake-git: no credential \u{2014} file not found",
                "open-git: no credential needed"
            ]
        );
        assert_eq!(report.code, 1);
        lab.secret(format!("{PLANTED}\n").as_bytes(), 0o600).await;
        let report = lab.check(Some(&lab.0)).await;
        assert_eq!(
            report.stdout,
            [
                "fake-git: credential ready",
                "open-git: no credential needed"
            ]
        );
        assert_eq!(report.code, 0);
        assert!(!format!("{report:?}").contains(PLANTED));
        let _ = tokio::fs::remove_dir_all(&lab.0).await;
    }

    #[tokio::test]
    async fn a_bad_git_connection_is_reported_without_echoing_its_values() {
        let lab = Lab::new().await;
        let args = ["check".to_owned()];
        for (from, to, line) in [
            (
                "http://git.connector-fake.test:8092/api/v3",
                &format!("https://user:{PLANTED}@git.example.test"),
                "connectors config: connector fake-git: invalid api_base",
            ),
            (
                r#"["team/handbook"]"#,
                &format!(r#"["{PLANTED}"]"#),
                "connectors config: connector fake-git: invalid repository",
            ),
        ] {
            tokio::fs::write(lab.config(), GIT_CONFIG.replace(from, to))
                .await
                .unwrap();
            let report = run(&args, lab.config().to_str(), lab.0.to_str()).await;
            assert_eq!(report.code, 2);
            assert_eq!(report.stderr, [line]);
            assert!(!format!("{report:?}").contains(PLANTED));
        }
        let _ = tokio::fs::remove_dir_all(&lab.0).await;
    }

    const SLACK_CONFIG: &str = r#"{ "version": 4, "basis": "fixture", "connections": [
      { "id": "fake-slack", "kind": "slack", "label": "Slack", "network": "private",
        "api_origin": "http://slack.connector-fake.test:8093",
        "workspace_url": "https://fake-workspace.slack.test",
        "auth": {"scheme": "bearer", "secret_file": "fake-auth-docs-token"},
        "allow_http_credentials": true } ] }"#;

    #[tokio::test]
    async fn a_slack_connection_is_checked_like_the_others_and_needs_a_credential() {
        let lab = Lab::new().await;
        tokio::fs::write(lab.config(), SLACK_CONFIG).await.unwrap();
        let report = lab.check(Some(&lab.0)).await;
        assert_eq!(
            report.stdout,
            ["fake-slack: no credential \u{2014} file not found"]
        );
        assert_eq!(report.code, 1);
        lab.secret(format!("{PLANTED}\n").as_bytes(), 0o600).await;
        let report = lab.check(Some(&lab.0)).await;
        assert_eq!(report.stdout, ["fake-slack: credential ready"]);
        assert_eq!(report.code, 0);
        assert!(!format!("{report:?}").contains(PLANTED));
        // A Slack connection without a credential is a configuration error.
        tokio::fs::write(
            lab.config(),
            SLACK_CONFIG.replace(
                r#"{"scheme": "bearer", "secret_file": "fake-auth-docs-token"}"#,
                r#"{"scheme": "none"}"#,
            ),
        )
        .await
        .unwrap();
        let report = lab.check(Some(&lab.0)).await;
        assert_eq!(report.code, 2);
        assert_eq!(
            report.stderr,
            ["connectors config: connector fake-slack: a Slack connection needs a bearer credential"]
        );
        let _ = tokio::fs::remove_dir_all(&lab.0).await;
    }
}
