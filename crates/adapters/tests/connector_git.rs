// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The guarded Git fetcher against the in-process fake Git host: ref → commit
//! pinning, every validation of a contents answer, redirect refusal, time and
//! size budgets, the bearer header and its rotation, the echo defence and the
//! address guard. Each refusal and failure is asserted next to the fake
//! host's own request counters, so a refusal that still reached the host
//! cannot pass; every outcome is a closed value with no text to leak.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use ideapot_adapters::connector::fake_git::{CommitSpec, FakeGitHost, FaultSpec, FileSpec, Tamper};
use ideapot_adapters::connector::{ConnectorFetcher, FileCredentialStore, GitFetcher, WebFetcher};
use ideapot_application::connectors_config::{ConnectorsConfig, GitRepository};
use ideapot_application::input_budget::GitBudget;
use ideapot_application::{
    ConnectorFetchPort, ConnectorIssue, ConnectorSecret, GitAt, GitFetchOutcome, GitFetchRequest,
    GitObjectId, GitScope, PermittedGitScopes, SecretFileName, Uuid,
};

const FIXTURE: &str = include_str!("../../../e2e/fixtures/connector-git.json");
const HANDBOOK: &str = "team/handbook";
const LOCKED: &str = "team/locked";
const SECRET_FILE: &str = "fake-git-token";
const LOCKED_TOKEN: &str = "fixture-locked-token";
/// The first commit of every fixture repository is dated 2026-11-01T09:00:00Z.
const FIRST_COMMIT_MICROS: i64 = 1_793_523_600_000_000;
/// What `git hash-object` says of `hello\n`.
const HELLO_BLOB: &str = "ce013625030ba8dba906f756967f9e9ca394464a";

fn budget() -> GitBudget {
    GitBudget {
        max_bytes: 1_048_576,
        max_chars: 200_000,
        timeout_ms: 3_000,
    }
}

fn loopback(_: &str) -> Option<Vec<IpAddr>> {
    Some(vec![IpAddr::from([127, 0, 0, 1])])
}

struct Lab {
    host: FakeGitHost,
    port: u16,
    config: ConnectorsConfig,
}

fn config_for(api_base: &str, network: &str) -> ConnectorsConfig {
    ConnectorsConfig::parse(&format!(
        r#"{{ "version": 3, "basis": "fixture", "connections": [
          {{ "id": "plain-git", "kind": "git", "label": "Plain Git host",
             "network": "{network}", "api_base": "{api_base}",
             "repositories": ["team/handbook", "team/locked", "team/forbidden", "team/ungranted", "team/sha256"],
             "auth": {{"scheme": "none"}} }},
          {{ "id": "fake-git", "kind": "git", "label": "Fake Git host",
             "network": "{network}", "api_base": "{api_base}",
             "repositories": ["team/handbook", "team/locked", "team/forbidden", "team/ungranted", "team/sha256"],
             "auth": {{"scheme": "bearer", "secret_file": "{SECRET_FILE}"}},
             "allow_http_credentials": true }} ] }}"#
    ))
    .expect("config")
}

/// The fixture host behind a loopback listener; both connections reach it by
/// the name `git.connector-fake.test`.
async fn lab() -> Lab {
    let host = FakeGitHost::from_fixture(FIXTURE).expect("fixture");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = host.api_router();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let config = config_for(
        &format!("http://git.connector-fake.test:{port}/api/v3"),
        "private",
    );
    Lab { host, port, config }
}

/// One read; the defaults are the plain connection, `team/handbook`, branch
/// `main`, the standard budget and no credential.
struct Read<'a> {
    connection: &'a str,
    repository: &'a str,
    path: &'a str,
    at: GitAt<'a>,
    budget: GitBudget,
    credential: Option<&'a ConnectorSecret>,
    /// Every credential the fetch has read: judged in every response.
    forbidden: &'a [&'a ConnectorSecret],
}

fn read(path: &str) -> Read<'_> {
    Read {
        connection: "plain-git",
        repository: HANDBOOK,
        path,
        at: GitAt::Branch("main"),
        budget: budget(),
        credential: None,
        forbidden: &[],
    }
}

impl Lab {
    fn fetcher(&self) -> GitFetcher {
        GitFetcher::with_fixture_resolver(self.config.clone(), loopback).unwrap()
    }

    async fn run(&self, fetcher: &GitFetcher, request: Read<'_>) -> GitFetchOutcome {
        let connection = self.config.git(request.connection).unwrap();
        let permitted = PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1));
        self.run_within(fetcher, request, &permitted).await
    }

    async fn run_within(
        &self,
        fetcher: &GitFetcher,
        request: Read<'_>,
        permitted: &PermittedGitScopes,
    ) -> GitFetchOutcome {
        let connection = self.config.git(request.connection).unwrap();
        let repository = GitRepository::parse(request.repository).unwrap();
        fetcher
            .fetch(GitFetchRequest {
                connection,
                repository: &repository,
                path: request.path,
                at: request.at,
                budget: &request.budget,
                credential: request.credential,
                forbidden: request.forbidden,
                permitted,
            })
            .await
    }

    /// Requests of every kind the host has received for the repositories.
    fn total_hits(&self) -> u64 {
        [
            HANDBOOK,
            LOCKED,
            "team/forbidden",
            "team/ungranted",
            "outside/repo",
        ]
        .iter()
        .map(|name| self.host.commit_hits(name) + self.host.contents_hits(name, None))
        .sum()
    }
}

fn fetched(outcome: GitFetchOutcome) -> ideapot_application::GitDocument {
    match outcome {
        GitFetchOutcome::Fetched(document) => document,
        other => panic!("expected a fetched document, got {other:?}"),
    }
}

fn failed(issue: ConnectorIssue) -> GitFetchOutcome {
    GitFetchOutcome::Failed(issue)
}

fn text(path: &str, content: &str) -> (String, FileSpec) {
    (
        path.to_owned(),
        FileSpec {
            content: Some(content.to_owned()),
            ..FileSpec::default()
        },
    )
}

fn commit_on(branch: &str, from: Option<&str>, files: Vec<(String, FileSpec)>) -> CommitSpec {
    CommitSpec {
        branch: branch.to_owned(),
        from: from.map(str::to_owned),
        files: files.into_iter().collect(),
        ..CommitSpec::default()
    }
}

fn header(host: &FakeGitHost, repository: &str, endpoint: &str, name: &str) -> Option<String> {
    host.last_request_headers(repository, endpoint)
        .into_iter()
        .find(|(header, _)| header == name)
        .map(|(_, value)| value)
}

fn fault(status: u16) -> FaultSpec {
    FaultSpec {
        status: Some(status),
        ..FaultSpec::default()
    }
}

fn tamper(tamper: Tamper) -> FaultSpec {
    FaultSpec {
        tamper: Some(tamper),
        ..FaultSpec::default()
    }
}

/// A read of the locked repository through the credentialed connection.
fn locked(credential: Option<&ConnectorSecret>) -> Read<'_> {
    Read {
        connection: "fake-git",
        repository: LOCKED,
        credential,
        ..read("docs/plan.md")
    }
}

fn secret(value: &str) -> ConnectorSecret {
    ConnectorSecret::new(value.to_owned()).unwrap()
}

fn planted() -> String {
    format!("ideapot-planted-{}", Uuid::new_v4().simple())
}

// ── Pinning ────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_branch_a_tag_and_a_commit_all_pin_the_same_reviewed_commit() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let head = lab.host.branch(HANDBOOK, "main").unwrap();
    let id = GitObjectId::parse(&head).unwrap();
    assert_eq!(head.len(), 40);

    for (at, hits) in [
        (GitAt::Branch("main"), 1),
        (GitAt::Tag("v1"), 2),
        (GitAt::Commit(&id), 3),
    ] {
        let document = fetched(
            lab.run(
                &fetcher,
                Read {
                    at,
                    ..read("docs/guide.md")
                },
            )
            .await,
        );
        assert_eq!(document.commit.as_str(), head);
        assert_eq!(document.committed_at_micros, FIRST_COMMIT_MICROS);
        assert!(document.bytes.starts_with(b"# Team handbook guide\n"));
        // Two requests per read, and the file is read at the pinned commit.
        assert_eq!(lab.host.commit_hits(HANDBOOK), hits);
        assert_eq!(
            lab.host.contents_hits(HANDBOOK, Some("docs/guide.md")),
            hits
        );
        assert_eq!(
            lab.host.last_contents_ref(HANDBOOK, "docs/guide.md"),
            Some(head.clone())
        );
    }
    // The format is the application's decision, not the fetcher's.
    assert!(matches!(
        lab.run(&fetcher, read("docs/guide.rst")).await,
        GitFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn the_blob_id_is_the_git_id_of_the_bytes_and_a_moved_branch_gives_a_new_commit() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let first = lab
        .host
        .commit(
            HANDBOOK,
            &commit_on(
                "e2e-1",
                Some("main"),
                vec![text("docs/hello.md", "hello\n")],
            ),
        )
        .unwrap();
    fn request(at: GitAt<'_>) -> Read<'_> {
        Read {
            at,
            ..read("docs/hello.md")
        }
    }
    let document = fetched(lab.run(&fetcher, request(GitAt::Branch("e2e-1"))).await);
    assert_eq!(document.commit.as_str(), first);
    assert_eq!(document.blob.as_str(), HELLO_BLOB);
    assert_eq!(document.bytes, b"hello\n");

    let second = lab
        .host
        .commit(
            HANDBOOK,
            &commit_on("e2e-1", None, vec![text("docs/hello.md", "hello again\n")]),
        )
        .unwrap();
    assert_ne!(first, second);
    let moved = fetched(lab.run(&fetcher, request(GitAt::Branch("e2e-1"))).await);
    assert_eq!(moved.commit.as_str(), second);
    assert_ne!(moved.blob.as_str(), HELLO_BLOB);
    // The first commit still reads as it was: a commit pins the content.
    let old = GitObjectId::parse(&first).unwrap();
    let pinned = fetched(lab.run(&fetcher, request(GitAt::Commit(&old))).await);
    assert_eq!(pinned.bytes, b"hello\n");
    assert_eq!(pinned.commit.as_str(), first);
}

#[tokio::test]
async fn a_slash_in_a_branch_name_and_hangul_with_a_plus_in_a_path_reach_the_host_intact() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let sha = lab
        .host
        .commit(
            HANDBOOK,
            &commit_on(
                "feature/e2e-2",
                Some("main"),
                vec![text("docs/on-branch.md", "# On branch\n")],
            ),
        )
        .unwrap();
    let document = fetched(
        lab.run(
            &fetcher,
            Read {
                at: GitAt::Branch("feature/e2e-2"),
                ..read("docs/한글+plus.md")
            },
        )
        .await,
    );
    assert_eq!(document.commit.as_str(), sha);
    assert_eq!(
        lab.host.contents_hits(HANDBOOK, Some("docs/한글+plus.md")),
        1
    );
    assert!(document.bytes.starts_with(b"# Encoded path"));
    let on_branch = fetched(
        lab.run(
            &fetcher,
            Read {
                at: GitAt::Branch("feature/e2e-2"),
                ..read("docs/on-branch.md")
            },
        )
        .await,
    );
    assert_eq!(on_branch.commit.as_str(), sha);
}

#[tokio::test]
async fn an_unknown_ref_or_commit_is_not_found_and_reads_no_file() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let unknown_40 = GitObjectId::parse(&"ab".repeat(20)).unwrap();
    let unknown_64 = GitObjectId::parse(&"cd".repeat(32)).unwrap();
    for at in [
        GitAt::Branch("nope"),
        GitAt::Tag("nope"),
        GitAt::Commit(&unknown_40),
        GitAt::Commit(&unknown_64),
    ] {
        assert_eq!(
            lab.run(
                &fetcher,
                Read {
                    at,
                    ..read("docs/guide.md")
                }
            )
            .await,
            failed(ConnectorIssue::NotFound),
            "{at:?}"
        );
    }
    assert_eq!(lab.host.commit_hits(HANDBOOK), 4);
    assert_eq!(lab.host.contents_hits(HANDBOOK, None), 0);
    assert_eq!(
        lab.run(&fetcher, read("docs/missing.md")).await,
        failed(ConnectorIssue::NotFound)
    );
}

#[tokio::test]
async fn a_commit_read_must_resolve_to_the_requested_commit_and_every_commit_field_is_checked() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let head = lab.host.branch(HANDBOOK, "main").unwrap();
    let id = GitObjectId::parse(&head).unwrap();
    let commit_read = || Read {
        at: GitAt::Commit(&id),
        ..read("docs/guide.md")
    };
    assert!(matches!(
        lab.run(&fetcher, commit_read()).await,
        GitFetchOutcome::Fetched(_)
    ));
    let hits = lab.host.contents_hits(HANDBOOK, None);
    // Another well-formed id answers a commit read: not what was asked for.
    lab.host
        .set_commit_fault(HANDBOOK, &head, tamper(Tamper::OtherCommit));
    assert_eq!(
        lab.run(&fetcher, commit_read()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    // Malformed ids and dates fail a branch read the same way.
    for broken in [Tamper::CommitShaShort, Tamper::CommitShaUpper, Tamper::Date] {
        lab.host
            .set_commit_fault(HANDBOOK, "heads/main", tamper(broken));
        assert_eq!(
            lab.run(&fetcher, read("docs/guide.md")).await,
            failed(ConnectorIssue::InvalidResponse),
            "{broken:?}"
        );
    }
    // No file was read after any of them.
    assert_eq!(lab.host.contents_hits(HANDBOOK, None), hits);
}

// ── What a contents answer must be ─────────────────────────────────────────

#[tokio::test]
async fn only_the_requested_regular_file_is_a_document() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    for path in [
        // The host follows the link and answers with the target file.
        "docs/link.md",
        // A link to nothing, a submodule, a directory.
        "docs/dangling.md",
        "docs/vendor",
        "docs/sub",
    ] {
        assert_eq!(
            lab.run(&fetcher, read(path)).await,
            failed(ConnectorIssue::NotAFile),
            "{path}"
        );
    }
    // The link's target was never requested on its own.
    assert_eq!(lab.host.contents_hits(HANDBOOK, Some("secret/keys.md")), 0);
    // A directory above the grant's own path is not special.
    assert_eq!(
        lab.run(&fetcher, read("docs")).await,
        failed(ConnectorIssue::NotAFile)
    );
}

#[tokio::test]
async fn lfs_pointers_and_oversized_files_are_closed_issues() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    assert_eq!(
        lab.run(&fetcher, read("docs/big.md")).await,
        failed(ConnectorIssue::LfsPointer)
    );
    // 2 MiB: announced as `encoding: none` and over the budget.
    assert_eq!(
        lab.run(&fetcher, read("docs/huge.md")).await,
        failed(ConnectorIssue::TooLarge)
    );
    // The budget, not the host, sets the limit; the file is not decoded.
    let small = GitBudget {
        max_bytes: 10,
        ..budget()
    };
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                budget: small.clone(),
                ..read("docs/guide.md")
            }
        )
        .await,
        failed(ConnectorIssue::TooLarge)
    );
    // An answer bigger than the budget allows is not buffered either.
    lab.host
        .commit(
            HANDBOOK,
            &CommitSpec {
                branch: "e2e-big".to_owned(),
                from: Some("main".to_owned()),
                files: [(
                    "docs/long.md".to_owned(),
                    FileSpec {
                        size_bytes: Some(300_000),
                        ..FileSpec::default()
                    },
                )]
                .into(),
                ..CommitSpec::default()
            },
        )
        .unwrap();
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                at: GitAt::Branch("e2e-big"),
                budget: small,
                ..read("docs/long.md")
            }
        )
        .await,
        failed(ConnectorIssue::TooLarge)
    );
    // A declared size far beyond memory is reported, never materialised.
    lab.host
        .commit(
            HANDBOOK,
            &CommitSpec {
                branch: "e2e-huge".to_owned(),
                from: Some("main".to_owned()),
                files: [(
                    "docs/vast.md".to_owned(),
                    FileSpec {
                        size_bytes: Some(1 << 42),
                        ..FileSpec::default()
                    },
                )]
                .into(),
                ..CommitSpec::default()
            },
        )
        .unwrap();
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                at: GitAt::Branch("e2e-huge"),
                ..read("docs/vast.md")
            }
        )
        .await,
        failed(ConnectorIssue::TooLarge)
    );
}

#[tokio::test]
async fn a_corrupt_contents_answer_is_an_invalid_response() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    for broken in [
        Tamper::BlobSha,
        Tamper::Base64,
        Tamper::Size,
        Tamper::EncodingNone,
    ] {
        lab.host
            .set_fault(HANDBOOK, "docs/notes.txt", tamper(broken));
        assert_eq!(
            lab.run(&fetcher, read("docs/notes.txt")).await,
            failed(ConnectorIssue::InvalidResponse),
            "{broken:?}"
        );
    }
    // The control: the same file without the fault is a document.
    lab.host
        .set_fault(HANDBOOK, "docs/notes.txt", FaultSpec::default());
    let document = fetched(lab.run(&fetcher, read("docs/notes.txt")).await);
    assert_eq!(document.bytes, b"Handbook notes\nKeep the notes short.\n");
}

// ── Statuses, redirects, time ──────────────────────────────────────────────

#[tokio::test]
async fn statuses_map_to_the_closed_vocabulary_on_both_requests() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let rate_limited = FaultSpec {
        rate_limited: true,
        ..FaultSpec::default()
    };
    for (status, commits, contents) in [
        (
            fault(401),
            ConnectorIssue::AccessDenied,
            ConnectorIssue::AccessDenied,
        ),
        (
            fault(403),
            ConnectorIssue::AccessDenied,
            ConnectorIssue::AccessDenied,
        ),
        (
            fault(404),
            ConnectorIssue::NotFound,
            ConnectorIssue::NotFound,
        ),
        (
            fault(410),
            ConnectorIssue::NotFound,
            ConnectorIssue::NotFound,
        ),
        // 422 is a ref that does not exist for the commits read only.
        (
            fault(422),
            ConnectorIssue::NotFound,
            ConnectorIssue::ProviderError,
        ),
        (
            fault(429),
            ConnectorIssue::RateLimited,
            ConnectorIssue::RateLimited,
        ),
        (
            rate_limited,
            ConnectorIssue::RateLimited,
            ConnectorIssue::RateLimited,
        ),
        (
            fault(500),
            ConnectorIssue::ProviderError,
            ConnectorIssue::ProviderError,
        ),
        (
            fault(503),
            ConnectorIssue::ProviderError,
            ConnectorIssue::ProviderError,
        ),
        (
            fault(204),
            ConnectorIssue::InvalidResponse,
            ConnectorIssue::InvalidResponse,
        ),
    ] {
        lab.host
            .set_commit_fault(HANDBOOK, "heads/main", status.clone());
        assert_eq!(
            lab.run(&fetcher, read("docs/guide.md")).await,
            failed(commits),
            "commits {status:?}"
        );
        lab.host
            .set_commit_fault(HANDBOOK, "heads/main", FaultSpec::default());
        lab.host
            .set_fault(HANDBOOK, "docs/guide.md", status.clone());
        assert_eq!(
            lab.run(&fetcher, read("docs/guide.md")).await,
            failed(contents),
            "contents {status:?}"
        );
        lab.host
            .set_fault(HANDBOOK, "docs/guide.md", FaultSpec::default());
    }
    // The fixture's own faults: a spent quota and a failing path.
    assert_eq!(
        lab.run(&fetcher, read("docs/limited.md")).await,
        failed(ConnectorIssue::RateLimited)
    );
    assert_eq!(
        lab.run(&fetcher, read("docs/failing.md")).await,
        failed(ConnectorIssue::ProviderError)
    );
}

#[tokio::test]
async fn a_redirect_is_never_followed_on_either_request() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let target = format!(
        "http://git.connector-fake.test:{}/api/v3/repos/team/ungranted/commits/heads/main",
        lab.port
    );
    let redirect = |status| FaultSpec {
        status: Some(status),
        location: Some(target.clone()),
        ..FaultSpec::default()
    };
    for status in [301, 302, 303, 307, 308] {
        lab.host
            .set_commit_fault(HANDBOOK, "heads/main", redirect(status));
        assert_eq!(
            lab.run(&fetcher, read("docs/guide.md")).await,
            failed(ConnectorIssue::InvalidResponse),
            "commits {status}"
        );
    }
    lab.host
        .set_commit_fault(HANDBOOK, "heads/main", FaultSpec::default());
    lab.host.set_fault(HANDBOOK, "docs/guide.md", redirect(302));
    assert_eq!(
        lab.run(&fetcher, read("docs/guide.md")).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    // Without a status the location alone is a redirect.
    lab.host.set_fault(
        HANDBOOK,
        "docs/guide.md",
        FaultSpec {
            location: Some(target.clone()),
            ..FaultSpec::default()
        },
    );
    assert_eq!(
        lab.run(&fetcher, read("docs/guide.md")).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    // The location was never requested.
    assert_eq!(lab.host.commit_hits("team/ungranted"), 0);
}

#[tokio::test]
async fn one_deadline_covers_both_requests_and_either_delay() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let quick = GitBudget {
        timeout_ms: 400,
        ..budget()
    };
    let slow = |delay_ms| FaultSpec {
        delay_ms,
        ..FaultSpec::default()
    };
    lab.host
        .set_commit_fault(HANDBOOK, "heads/main", slow(1_500));
    let started = tokio::time::Instant::now();
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                budget: quick.clone(),
                ..read("docs/guide.md")
            }
        )
        .await,
        failed(ConnectorIssue::TimedOut)
    );
    assert!(started.elapsed() < std::time::Duration::from_millis(1_400));
    lab.host
        .set_commit_fault(HANDBOOK, "heads/main", FaultSpec::default());
    lab.host.set_fault(HANDBOOK, "docs/guide.md", slow(1_500));
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                budget: quick.clone(),
                ..read("docs/guide.md")
            }
        )
        .await,
        failed(ConnectorIssue::TimedOut)
    );
    // Two delays that each fit but together do not: the deadline is shared.
    lab.host.set_commit_fault(HANDBOOK, "heads/main", slow(250));
    lab.host.set_fault(HANDBOOK, "docs/guide.md", slow(250));
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                budget: quick,
                ..read("docs/guide.md")
            }
        )
        .await,
        failed(ConnectorIssue::TimedOut)
    );
    // The same delays inside a generous deadline are fine.
    assert!(matches!(
        lab.run(&fetcher, read("docs/guide.md")).await,
        GitFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn an_unreachable_host_is_a_provider_error_without_its_address() {
    let lab = lab().await;
    let free = {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let config = config_for(
        &format!("http://git.connector-fake.test:{free}/api/v3"),
        "private",
    );
    let fetcher = GitFetcher::with_fixture_resolver(config.clone(), loopback).unwrap();
    let connection = config.git("plain-git").unwrap();
    let repository = GitRepository::parse(HANDBOOK).unwrap();
    let outcome = fetcher
        .fetch(GitFetchRequest {
            connection,
            repository: &repository,
            path: "docs/guide.md",
            at: GitAt::Branch("main"),
            budget: &budget(),
            credential: None,
            forbidden: &[],
            permitted: &PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1)),
        })
        .await;
    assert_eq!(outcome, failed(ConnectorIssue::ProviderError));
    let shown = format!("{outcome:?}");
    assert!(!shown.contains(&free.to_string()) && !shown.contains("connector-fake"));
    assert_eq!(lab.total_hits(), 0);
}

// ── Headers and credentials ────────────────────────────────────────────────

#[tokio::test]
async fn the_request_names_the_connector_and_a_plain_connection_sends_no_credential() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    fetched(lab.run(&fetcher, read("docs/guide.md")).await);
    for endpoint in ["commits", "contents/docs/guide.md"] {
        let value = |name: &str| header(&lab.host, HANDBOOK, endpoint, name);
        assert_eq!(
            value("accept").as_deref(),
            Some("application/vnd.github+json")
        );
        assert_eq!(value("user-agent").as_deref(), Some("IdeaPot-connector/1"));
        assert_eq!(value("accept-encoding").as_deref(), Some("identity"));
        for forbidden in ["authorization", "cookie", "referer", "proxy-authorization"] {
            assert_eq!(value(forbidden), None, "{endpoint} {forbidden}");
        }
        assert_eq!(
            value("host").as_deref(),
            Some(format!("git.connector-fake.test:{}", lab.port).as_str())
        );
    }
}

#[tokio::test]
async fn the_bearer_value_is_sent_on_both_requests_and_the_host_decides() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let token = secret(LOCKED_TOKEN);
    fetched(lab.run(&fetcher, locked(Some(&token))).await);
    for endpoint in ["commits", "contents/docs/plan.md"] {
        assert_eq!(
            header(&lab.host, LOCKED, endpoint, "authorization").as_deref(),
            Some("Bearer fixture-locked-token"),
            "{endpoint}"
        );
    }
    assert_eq!(lab.host.auth_stats(LOCKED), (2, 0, 0));
    // The value is not in the request's Debug text.
    let debug = format!("{:?}", locked(Some(&token)).credential);
    assert!(!debug.contains(LOCKED_TOKEN), "{debug}");

    // A private repository without the right value looks absent; a forbidden
    // one says so. Neither is a document.
    assert_eq!(
        lab.run(&fetcher, locked(None)).await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(
        lab.run(&fetcher, locked(Some(&secret("some-other-token"))))
            .await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(lab.host.auth_stats(LOCKED), (2, 1, 1));
    assert_eq!(lab.host.contents_hits(LOCKED, None), 1);
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                connection: "fake-git",
                repository: "team/forbidden",
                credential: Some(&token),
                ..read("docs/plan.md")
            }
        )
        .await,
        failed(ConnectorIssue::AccessDenied)
    );
}

struct SecretsDir(PathBuf);

impl SecretsDir {
    async fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("ideapot-git-it-{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&path).await.unwrap();
        tokio::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .await
            .unwrap();
        Self(path)
    }

    /// Installs `value` the way an operator rotates: a new file in the same
    /// directory, then an atomic rename over the old one.
    async fn install(&self, value: &str) {
        use std::os::unix::fs::PermissionsExt;
        let staged = self.0.join(format!(".staged-{}", Uuid::new_v4().simple()));
        tokio::fs::write(&staged, format!("{value}\n"))
            .await
            .unwrap();
        tokio::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600))
            .await
            .unwrap();
        tokio::fs::rename(&staged, self.0.join(SECRET_FILE))
            .await
            .unwrap();
    }

    fn path(&self) -> &Path {
        &self.0
    }

    async fn remove(self) {
        let _ = tokio::fs::remove_dir_all(&self.0).await;
    }
}

#[tokio::test]
async fn a_rotated_secret_file_reaches_the_next_git_read_through_the_composite() {
    let lab = lab().await;
    let secrets = SecretsDir::new().await;
    let store = FileCredentialStore::open(&lab.config, secrets.path().to_str())
        .await
        .unwrap();
    let web = WebFetcher::with_fixture_resolver(lab.config.clone(), loopback)
        .unwrap()
        .with_credentials(store);
    let composite = ConnectorFetcher::new(web, lab.fetcher());
    let name = SecretFileName::new(SECRET_FILE).unwrap();
    let connection = lab.config.git("fake-git").unwrap();
    let repository = GitRepository::parse(LOCKED).unwrap();
    let permitted = PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1));
    let attempt = || async {
        // The application's order: read the file once per fetch, then fetch.
        let credential = composite.credentials().read(&name).await.ok();
        composite
            .fetch_git(GitFetchRequest {
                connection,
                repository: &repository,
                path: "docs/plan.md",
                at: GitAt::Branch("main"),
                budget: &budget(),
                credential: credential.as_ref(),
                forbidden: &[],
                permitted: &permitted,
            })
            .await
    };

    // No file yet: no credential, so the private repository looks absent.
    assert_eq!(attempt().await, failed(ConnectorIssue::NotFound));
    secrets.install(LOCKED_TOKEN).await;
    assert!(matches!(attempt().await, GitFetchOutcome::Fetched(_)));
    // The operator rotates to a value the host does not know yet.
    let rotated = planted();
    secrets.install(&rotated).await;
    assert_eq!(attempt().await, failed(ConnectorIssue::NotFound));
    assert_eq!(
        header(&lab.host, LOCKED, "commits", "authorization"),
        Some(format!("Bearer {rotated}"))
    );
    // Once the host accepts it, the same file works without a restart.
    lab.host
        .put_repository(LOCKED, std::slice::from_ref(&rotated), None);
    assert!(matches!(attempt().await, GitFetchOutcome::Fetched(_)));
    secrets.remove().await;
}

#[tokio::test]
async fn a_host_that_reflects_the_value_never_hands_it_back() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let token = secret(LOCKED_TOKEN);
    // The commits answer reflects it: nothing further is requested.
    lab.host
        .set_commit_fault(LOCKED, "heads/main", tamper(Tamper::EchoAuthorization));
    let outcome = lab.run(&fetcher, locked(Some(&token))).await;
    assert_eq!(outcome, failed(ConnectorIssue::InvalidResponse));
    assert!(!format!("{outcome:?}").contains(LOCKED_TOKEN));
    assert_eq!(lab.host.contents_hits(LOCKED, None), 0);
    // The contents answer reflects it.
    lab.host
        .set_commit_fault(LOCKED, "heads/main", FaultSpec::default());
    lab.host
        .set_fault(LOCKED, "docs/plan.md", tamper(Tamper::EchoAuthorization));
    assert_eq!(
        lab.run(&fetcher, locked(Some(&token))).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    // The control: without the reflection the document is read.
    lab.host
        .set_fault(LOCKED, "docs/plan.md", FaultSpec::default());
    assert!(matches!(
        lab.run(&fetcher, locked(Some(&token))).await,
        GitFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn a_document_that_contains_the_value_is_not_kept() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let token = planted();
    lab.host
        .put_repository(LOCKED, std::slice::from_ref(&token), None);
    lab.host
        .commit(
            LOCKED,
            &commit_on(
                "main",
                None,
                vec![text("docs/leak.md", &format!("# Leak\n\n{token}\n"))],
            ),
        )
        .unwrap();
    let credential = secret(&token);
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                connection: "fake-git",
                repository: LOCKED,
                credential: Some(&credential),
                ..read("docs/leak.md")
            }
        )
        .await,
        failed(ConnectorIssue::InvalidResponse)
    );
}

#[tokio::test]
async fn an_earlier_value_reflected_in_a_header_of_either_answer_is_never_handed_back() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let old = secret(&planted());
    let new = secret(LOCKED_TOKEN);
    let forbidden = [&old, &new];
    let request = || Read {
        forbidden: &forbidden,
        ..locked(Some(&new))
    };
    let old_value = old.expose().to_owned();
    let reflected = |value: &str| FaultSpec {
        reflect: Some(value.to_owned()),
        ..FaultSpec::default()
    };
    // The commits answer carries it: the contents are never requested.
    lab.host
        .set_commit_fault(LOCKED, "heads/main", reflected(&old_value));
    assert_eq!(
        lab.run(&fetcher, request()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    assert_eq!(lab.host.contents_hits(LOCKED, None), 0);
    // The contents answer carries it: no document.
    lab.host
        .set_commit_fault(LOCKED, "heads/main", FaultSpec::default());
    lab.host
        .set_fault(LOCKED, "docs/plan.md", reflected(&old_value));
    assert_eq!(
        lab.run(&fetcher, request()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    // The control: the same answers without the reflection are read.
    lab.host
        .set_fault(LOCKED, "docs/plan.md", reflected("unrelated"));
    assert!(matches!(
        lab.run(&fetcher, request()).await,
        GitFetchOutcome::Fetched(_)
    ));
}

/// A secret whose hex spelling is the first eight characters of `sha`, if
/// those spell four visible ASCII bytes.
fn secret_spelled_by(sha: &str) -> Option<ConnectorSecret> {
    let bytes: Option<Vec<u8>> = (0..4)
        .map(|index| u8::from_str_radix(&sha[index * 2..index * 2 + 2], 16).ok())
        .collect();
    ConnectorSecret::new(String::from_utf8(bytes?).ok()?).ok()
}

#[tokio::test]
async fn a_commit_id_that_spells_a_credential_is_never_put_in_the_contents_address() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let mut found = None;
    for index in 0..86_400u32 {
        let sha = lab
            .host
            .commit(
                HANDBOOK,
                &CommitSpec {
                    branch: "e2e-spelled".to_owned(),
                    from: Some("main".to_owned()),
                    committed_at: Some(format!(
                        "2026-11-02T{:02}:{:02}:{:02}Z",
                        index / 3600,
                        index / 60 % 60,
                        index % 60
                    )),
                    ..CommitSpec::default()
                },
            )
            .unwrap();
        if let Some(credential) = secret_spelled_by(&sha) {
            found = Some((sha, credential));
            break;
        }
    }
    let (sha, credential) = found.expect("a commit id that spells four visible bytes");
    assert!(!credential.appears_in(sha.as_bytes()));
    assert!(credential.appears_in_field(&sha));
    let before = lab.host.contents_hits(HANDBOOK, None);
    let forbidden = [&credential];
    assert_eq!(
        lab.run(
            &fetcher,
            Read {
                at: GitAt::Branch("e2e-spelled"),
                forbidden: &forbidden,
                ..read("docs/guide.md")
            }
        )
        .await,
        failed(ConnectorIssue::InvalidResponse)
    );
    assert_eq!(lab.host.contents_hits(HANDBOOK, None), before);
    // Without the credential in play the same commit is read.
    assert!(matches!(
        lab.run(
            &fetcher,
            Read {
                at: GitAt::Branch("e2e-spelled"),
                ..read("docs/guide.md")
            }
        )
        .await,
        GitFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn a_sha256_repository_reads_and_one_object_format_is_required_per_pin() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    lab.host.put_repository("team/sha256", &[], None);
    lab.host.use_sha256("team/sha256").unwrap();
    lab.host
        .commit(
            "team/sha256",
            &commit_on("main", None, vec![text("docs/hello.md", "hello\n")]),
        )
        .unwrap();
    let at = |path| Read {
        repository: "team/sha256",
        ..read(path)
    };
    let document = fetched(lab.run(&fetcher, at("docs/hello.md")).await);
    assert_eq!(document.commit.as_str().len(), 64);
    assert_eq!(document.blob.as_str().len(), 64);
    assert_eq!(document.bytes, b"hello\n");
    // A blob id of the other format, even a correct one for the bytes, is
    // not accepted next to a commit id of this one.
    lab.host.set_fault(
        "team/sha256",
        "docs/hello.md",
        tamper(Tamper::BlobShaOtherFormat),
    );
    assert_eq!(
        lab.run(&fetcher, at("docs/hello.md")).await,
        failed(ConnectorIssue::InvalidResponse)
    );
    lab.host.set_fault(
        HANDBOOK,
        "docs/guide.md",
        tamper(Tamper::BlobShaOtherFormat),
    );
    assert_eq!(
        lab.run(&fetcher, read("docs/guide.md")).await,
        failed(ConnectorIssue::InvalidResponse)
    );
}

// ── Refusals before any request ────────────────────────────────────────────

#[tokio::test]
async fn nothing_outside_the_configuration_or_the_grants_reaches_the_host() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let connection = lab.config.git("plain-git").unwrap();
    let docs_only = {
        let mut permitted = PermittedGitScopes::none();
        permitted.insert(
            "plain-git",
            Uuid::from_u128(7),
            GitScope::new(HANDBOOK, Some("/docs/")).unwrap(),
        );
        permitted
    };

    // Outside the grant, in another repository, or not granted at all.
    for (repository, path) in [
        (HANDBOOK, "secret/keys.md"),
        (HANDBOOK, "docsX/a.md"),
        ("team/ungranted", "docs/guide.md"),
        ("outside/repo", "docs/guide.md"),
    ] {
        assert_eq!(
            lab.run_within(
                &fetcher,
                Read {
                    repository,
                    ..read(path)
                },
                &docs_only
            )
            .await,
            GitFetchOutcome::Refused,
            "{repository} {path}"
        );
    }
    // A path that is not a path: every bypass spelling, whatever the grants.
    for path in [
        "",
        "/docs/guide.md",
        "docs/guide.md/",
        "docs//guide.md",
        "docs/../secret/keys.md",
        "docs/./guide.md",
        "docs/%2e%2e/secret/keys.md",
        "docs\\guide.md",
        "docs/guide.md?ref=x",
        "docs/guide.md#x",
        "docs:guide.md",
        "docs/a b.md",
    ] {
        assert_eq!(
            lab.run(&fetcher, read(path)).await,
            GitFetchOutcome::Refused,
            "{path:?}"
        );
    }
    // A branch or tag name the URL builder would drop or merge.
    for name in [
        "",
        "a//b",
        "a/../b",
        "a/./b",
        "/a",
        "a/",
        "feature/.hidden/x",
        "a.lock/b",
    ] {
        for at in [GitAt::Branch(name), GitAt::Tag(name)] {
            assert_eq!(
                lab.run(
                    &fetcher,
                    Read {
                        at,
                        ..read("docs/guide.md")
                    }
                )
                .await,
                GitFetchOutcome::Refused,
                "{at:?}"
            );
        }
    }
    // A connection value that is not the configured one is not trusted.
    let mut lookalike = connection.clone();
    lookalike.label = "Another label".to_owned();
    let repository = GitRepository::parse(HANDBOOK).unwrap();
    assert_eq!(
        fetcher
            .fetch(GitFetchRequest {
                connection: &lookalike,
                repository: &repository,
                path: "docs/guide.md",
                at: GitAt::Branch("main"),
                budget: &budget(),
                credential: None,
                forbidden: &[],
                permitted: &PermittedGitScopes::whole_repositories(&lookalike, Uuid::from_u128(1)),
            })
            .await,
        GitFetchOutcome::Refused
    );
    // No grant at all permits nothing.
    assert_eq!(
        lab.run_within(&fetcher, read("docs/guide.md"), &PermittedGitScopes::none())
            .await,
        GitFetchOutcome::Refused
    );
    assert_eq!(lab.total_hits(), 0);
    // The control: inside the grant the same fetcher reads.
    assert!(matches!(
        lab.run_within(&fetcher, read("docs/guide.md"), &docs_only)
            .await,
        GitFetchOutcome::Fetched(_)
    ));
}

#[tokio::test]
async fn a_web_fetcher_alone_serves_no_git_connection() {
    let lab = lab().await;
    let web = WebFetcher::with_fixture_resolver(lab.config.clone(), loopback).unwrap();
    let connection = lab.config.git("plain-git").unwrap();
    let repository = GitRepository::parse(HANDBOOK).unwrap();
    let outcome = web
        .fetch_git(GitFetchRequest {
            connection,
            repository: &repository,
            path: "docs/guide.md",
            at: GitAt::Branch("main"),
            budget: &budget(),
            credential: None,
            forbidden: &[],
            permitted: &PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1)),
        })
        .await;
    assert_eq!(outcome, GitFetchOutcome::Refused);
    assert_eq!(lab.total_hits(), 0);
}

// ── The address guard ──────────────────────────────────────────────────────

#[tokio::test]
async fn a_name_that_resolves_to_a_blocked_address_is_refused_before_any_connection() {
    let lab = lab().await;
    let api_base = format!("http://git.connector-fake.test:{}/api/v3", lab.port);
    let blocked = |network: &str, answer: Vec<IpAddr>| {
        let config = config_for(&api_base, network);
        (
            GitFetcher::with_fixture_resolver(config.clone(), move |_| Some(answer.clone()))
                .unwrap(),
            config,
        )
    };
    let cases = [
        // Internal ranges under the public policy.
        ("public", vec![IpAddr::from([10, 0, 0, 5])]),
        ("public", vec![IpAddr::from([192, 168, 1, 1])]),
        // Metadata under either policy.
        ("private", vec![IpAddr::from([169, 254, 169, 254])]),
        // One blocked address among allowed ones refuses the whole name.
        (
            "public",
            vec![IpAddr::from([127, 0, 0, 1]), IpAddr::from([10, 0, 0, 5])],
        ),
    ];
    for (network, answer) in cases {
        let (fetcher, config) = blocked(network, answer.clone());
        let connection = config.git("plain-git").unwrap();
        let repository = GitRepository::parse(HANDBOOK).unwrap();
        let outcome = fetcher
            .fetch(GitFetchRequest {
                connection,
                repository: &repository,
                path: "docs/guide.md",
                at: GitAt::Branch("main"),
                budget: &budget(),
                credential: None,
                forbidden: &[],
                permitted: &PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1)),
            })
            .await;
        assert_eq!(outcome, GitFetchOutcome::Refused, "{network} {answer:?}");
    }
    assert_eq!(lab.total_hits(), 0);

    // A name that does not resolve is an unreachable host, not a refusal.
    let config = config_for(&api_base, "private");
    let fetcher = GitFetcher::with_fixture_resolver(config.clone(), |_| None).unwrap();
    let connection = config.git("plain-git").unwrap();
    let repository = GitRepository::parse(HANDBOOK).unwrap();
    let outcome = fetcher
        .fetch(GitFetchRequest {
            connection,
            repository: &repository,
            path: "docs/guide.md",
            at: GitAt::Branch("main"),
            budget: &budget(),
            credential: None,
            forbidden: &[],
            permitted: &PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1)),
        })
        .await;
    assert_eq!(outcome, failed(ConnectorIssue::ProviderError));
}

#[tokio::test]
async fn the_operational_guard_refuses_loopback_where_the_fixture_permits_it() {
    let lab = lab().await;
    // `localhost` resolves through the system resolver to loopback, which the
    // operational guard never allows.
    let config = config_for(&format!("http://localhost:{}/api/v3", lab.port), "private");
    let fetcher = GitFetcher::new(config.clone()).unwrap();
    let connection = config.git("plain-git").unwrap();
    let repository = GitRepository::parse(HANDBOOK).unwrap();
    let outcome = fetcher
        .fetch(GitFetchRequest {
            connection,
            repository: &repository,
            path: "docs/guide.md",
            at: GitAt::Branch("main"),
            budget: &budget(),
            credential: None,
            forbidden: &[],
            permitted: &PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1)),
        })
        .await;
    assert_eq!(outcome, GitFetchOutcome::Refused);
    assert_eq!(lab.total_hits(), 0);
}

// ── The fake host itself ───────────────────────────────────────────────────

#[tokio::test]
async fn the_fake_host_computes_real_ids_and_counts_every_request() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    // Ids are deterministic descriptions' hashes: another host with the same
    // fixture and the same operations has the same ids, and an operation that
    // differs does not.
    let twin = FakeGitHost::from_fixture(FIXTURE).unwrap();
    let spec = commit_on("main", None, vec![text("docs/hello.md", "hello\n")]);
    let sha = lab.host.commit(HANDBOOK, &spec).unwrap();
    assert_eq!(twin.commit(HANDBOOK, &spec).unwrap(), sha);
    let other = commit_on("main", None, vec![text("docs/hello.md", "hello!\n")]);
    assert_ne!(twin.commit(HANDBOOK, &other).unwrap(), sha);
    // Deleting a file in a new commit removes it from that commit only.
    let before = lab.host.branch(HANDBOOK, "main").unwrap();
    let after = lab
        .host
        .commit(
            HANDBOOK,
            &CommitSpec {
                branch: "main".to_owned(),
                deletes: vec!["docs/hello.md".to_owned()],
                ..CommitSpec::default()
            },
        )
        .unwrap();
    assert_ne!(before, after);
    assert_eq!(
        lab.run(&fetcher, read("docs/hello.md")).await,
        failed(ConnectorIssue::NotFound)
    );
    let old = GitObjectId::parse(&before).unwrap();
    assert!(matches!(
        lab.run(
            &fetcher,
            Read {
                at: GitAt::Commit(&old),
                ..read("docs/hello.md")
            }
        )
        .await,
        GitFetchOutcome::Fetched(_)
    ));
    // A branch moved back to the old commit reads the old file again.
    lab.host.set_branch(HANDBOOK, "main", &before).unwrap();
    assert!(matches!(
        lab.run(&fetcher, read("docs/hello.md")).await,
        GitFetchOutcome::Fetched(_)
    ));
}
