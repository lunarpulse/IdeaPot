// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Branch tracking against the in-process fake Git host: the four pinned
//! reads (head, path history, contents, compare), the path-scoped meaning of
//! "latest", reviewed-commit reachability from the real commit graph, every
//! 11.7 validation applied to the new reads, and the one shared deadline.
//! Each outcome is asserted next to the host's own per-endpoint counters, so
//! a read that should not have happened cannot pass.

use std::net::IpAddr;
use std::time::Duration;

use ideapot_adapters::connector::fake_git::{CommitSpec, FakeGitHost, FaultSpec, FileSpec, Tamper};
use ideapot_adapters::connector::{ConnectorFetcher, GitFetcher, WebFetcher};
use ideapot_application::connectors_config::{ConnectorsConfig, GitRepository};
use ideapot_application::input_budget::GitBudget;
use ideapot_application::{
    ConnectorFetchPort, ConnectorIssue, ConnectorSecret, GitObjectId, GitScope, GitTrackOutcome,
    GitTrackRequest, GitTracked, PermittedGitScopes, ReviewedAtSource, Uuid,
};

const FIXTURE: &str = include_str!("../../../e2e/fixtures/connector-git.json");
const HANDBOOK: &str = "team/handbook";
const LOCKED: &str = "team/locked";
const GUIDE: &str = "docs/guide.md";
const PLAN: &str = "docs/plan.md";
/// The first commit of every fixture repository is dated 2026-11-01T09:00:00Z,
/// the next created one a minute later.
const FIRST_COMMIT_MICROS: i64 = 1_793_523_600_000_000;
const LOCKED_TOKEN: &str = "fixture-locked-token";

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
    config: ConnectorsConfig,
}

async fn lab() -> Lab {
    let host = FakeGitHost::from_fixture(FIXTURE).expect("fixture");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = host.api_router();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let api_base = format!("http://git.connector-fake.test:{port}/api/v3");
    let repositories = r#"["team/handbook", "team/locked", "team/ungranted", "team/sha256"]"#;
    let config = ConnectorsConfig::parse(&format!(
        r#"{{ "version": 3, "basis": "fixture", "connections": [
          {{ "id": "plain-git", "kind": "git", "label": "Plain Git host",
             "network": "private", "api_base": "{api_base}",
             "repositories": {repositories}, "auth": {{"scheme": "none"}} }},
          {{ "id": "fake-git", "kind": "git", "label": "Fake Git host",
             "network": "private", "api_base": "{api_base}",
             "repositories": {repositories},
             "auth": {{"scheme": "bearer", "secret_file": "fake-git-token"}},
             "allow_http_credentials": true }} ] }}"#
    ))
    .expect("config");
    Lab { host, config }
}

/// One tracking read; the defaults are the plain connection, `team/handbook`
/// and the standard budget.
struct Track<'a> {
    connection: &'a str,
    repository: &'a str,
    path: &'a str,
    branch: &'a str,
    reviewed: &'a GitObjectId,
    budget: GitBudget,
    credential: Option<&'a ConnectorSecret>,
    forbidden: &'a [&'a ConnectorSecret],
}

fn track<'a>(branch: &'a str, path: &'a str, reviewed: &'a GitObjectId) -> Track<'a> {
    Track {
        connection: "plain-git",
        repository: HANDBOOK,
        path,
        branch,
        reviewed,
        budget: budget(),
        credential: None,
        forbidden: &[],
    }
}

impl Lab {
    fn fetcher(&self) -> GitFetcher {
        GitFetcher::with_fixture_resolver(self.config.clone(), loopback).unwrap()
    }

    async fn track(&self, fetcher: &GitFetcher, request: Track<'_>) -> GitTrackOutcome {
        let connection = self.config.git(request.connection).unwrap();
        let permitted = PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1));
        self.track_within(fetcher, request, &permitted).await
    }

    async fn track_within(
        &self,
        fetcher: &GitFetcher,
        request: Track<'_>,
        permitted: &PermittedGitScopes,
    ) -> GitTrackOutcome {
        let connection = self.config.git(request.connection).unwrap();
        let repository = GitRepository::parse(request.repository).unwrap();
        fetcher
            .track(GitTrackRequest {
                connection,
                repository: &repository,
                path: request.path,
                branch: request.branch,
                reviewed: request.reviewed,
                budget: &request.budget,
                credential: request.credential,
                permitted,
                forbidden: request.forbidden,
            })
            .await
    }

    /// Hits per endpoint for a repository: head, history, contents, compare.
    fn hits(&self, repository: &str) -> (u64, u64, u64, u64) {
        (
            self.host.commit_hits(repository),
            self.host.history_hits(repository),
            self.host.contents_hits(repository, None),
            self.host.compare_hits(repository),
        )
    }

    /// A new branch off `main` that changes one file; returns the commit it
    /// started from and the new commit.
    fn edited_branch(
        &self,
        repository: &str,
        branch: &str,
        path: &str,
        content: &str,
    ) -> (GitObjectId, GitObjectId) {
        let reviewed = id(&self.host.branch(repository, "main").unwrap());
        let changed = self
            .host
            .commit(
                repository,
                &commit_on(branch, Some("main"), vec![text(path, content)]),
            )
            .unwrap();
        (reviewed, id(&changed))
    }
}

fn id(sha: &str) -> GitObjectId {
    GitObjectId::parse(sha).unwrap()
}

fn tracked(outcome: GitTrackOutcome) -> GitTracked {
    match outcome {
        GitTrackOutcome::Tracked(found) => found,
        other => panic!("expected a tracked branch, got {other:?}"),
    }
}

fn failed(issue: ConnectorIssue) -> GitTrackOutcome {
    GitTrackOutcome::Failed(issue)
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

fn status(status: u16) -> FaultSpec {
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

fn slow(delay_ms: u64) -> FaultSpec {
    FaultSpec {
        delay_ms,
        ..FaultSpec::default()
    }
}

fn reflected(value: &str) -> FaultSpec {
    FaultSpec {
        reflect: Some(value.to_owned()),
        ..FaultSpec::default()
    }
}

fn rate_limited() -> FaultSpec {
    FaultSpec {
        rate_limited: true,
        ..FaultSpec::default()
    }
}

fn redirect() -> FaultSpec {
    FaultSpec {
        status: Some(302),
        location: Some("http://elsewhere.example/x".to_owned()),
        ..FaultSpec::default()
    }
}

fn secret(value: &str) -> ConnectorSecret {
    ConnectorSecret::new(value.to_owned()).unwrap()
}

fn header(host: &FakeGitHost, repository: &str, endpoint: &str, name: &str) -> Option<String> {
    host.last_request_headers(repository, endpoint)
        .into_iter()
        .find(|(header, _)| header == name)
        .map(|(_, value)| value)
}

// ── The four reads ─────────────────────────────────────────────────────────

#[tokio::test]
async fn a_track_is_head_history_contents_and_compare_all_pinned_to_real_ids() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (reviewed, changed) = lab.edited_branch(HANDBOOK, "t-order", GUIDE, "# Edited\n");

    let found = tracked(
        lab.track(&fetcher, track("t-order", GUIDE, &reviewed))
            .await,
    );
    assert_eq!(found.head, changed);
    assert_eq!(found.latest.commit, changed);
    assert_eq!(found.latest.bytes, b"# Edited\n");
    assert_eq!(
        found.latest.committed_at_micros,
        FIRST_COMMIT_MICROS + 60_000_000
    );
    assert_eq!(found.reviewed, ReviewedAtSource::Reachable);
    assert_eq!(lab.hits(HANDBOOK), (1, 1, 1, 1));
    // The document is read at the path-history commit, not at a name.
    assert_eq!(
        lab.host.last_contents_ref(HANDBOOK, GUIDE),
        Some(changed.as_str().to_owned())
    );

    // The reviewed commit is the head: nothing to compare, still reachable.
    let found = tracked(lab.track(&fetcher, track("t-order", GUIDE, &changed)).await);
    assert_eq!(found.reviewed, ReviewedAtSource::Reachable);
    assert_eq!(lab.hits(HANDBOOK), (2, 2, 2, 1));
}

#[tokio::test]
async fn a_commit_of_another_file_does_not_move_the_latest_version_of_the_path() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (reviewed, other) = lab.edited_branch(HANDBOOK, "t-other", "docs/other.md", "other\n");

    let found = tracked(
        lab.track(&fetcher, track("t-other", GUIDE, &reviewed))
            .await,
    );
    assert_eq!(found.head, other);
    assert_eq!(found.latest.commit, reviewed);
    assert!(found.latest.bytes.starts_with(b"# Team handbook guide\n"));
    assert_eq!(found.latest.committed_at_micros, FIRST_COMMIT_MICROS);
    assert_eq!(found.reviewed, ReviewedAtSource::Reachable);
    // The requests did go out even though nothing is newer.
    assert_eq!(lab.hits(HANDBOOK), (1, 1, 1, 1));

    // A commit of the path itself moves it, and the older one stays reviewed.
    let edit = id(&lab
        .host
        .commit(
            HANDBOOK,
            &commit_on("t-other", None, vec![text(GUIDE, "# Moved\n")]),
        )
        .unwrap());
    let found = tracked(
        lab.track(&fetcher, track("t-other", GUIDE, &reviewed))
            .await,
    );
    assert_eq!(found.latest.commit, edit);
    assert_eq!(found.latest.bytes, b"# Moved\n");
}

#[tokio::test]
async fn history_follows_the_parents_a_merge_took_its_entries_from() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (root, edit) = lab.edited_branch(HANDBOOK, "t-merge", GUIDE, "# Merged guide\n");
    let side = id(&lab
        .host
        .commit(
            HANDBOOK,
            &commit_on(
                "t-side",
                Some("main"),
                vec![text("docs/notes.txt", "Side notes\n")],
            ),
        )
        .unwrap());
    let merge = id(&lab
        .host
        .commit(
            HANDBOOK,
            &CommitSpec {
                merge_with: vec![side.as_str().to_owned()],
                ..commit_on(
                    "t-merge",
                    None,
                    vec![text("docs/notes.txt", "Side notes\n")],
                )
            },
        )
        .unwrap());

    // The merge takes the side's notes: the side commit is the change.
    let notes = tracked(
        lab.track(&fetcher, track("t-merge", "docs/notes.txt", &root))
            .await,
    );
    assert_eq!(notes.head, merge);
    assert_eq!(notes.latest.commit, side);
    // And the guide is last changed on the first parent's side.
    let guide = tracked(lab.track(&fetcher, track("t-merge", GUIDE, &root)).await);
    assert_eq!(guide.latest.commit, edit);
    // A commit that only the second parent reaches is still an ancestor.
    let from_side = tracked(lab.track(&fetcher, track("t-merge", GUIDE, &side)).await);
    assert_eq!(from_side.reviewed, ReviewedAtSource::Reachable);
}

#[tokio::test]
async fn history_follows_only_the_parent_a_merge_retained() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (root, first) = lab.edited_branch(HANDBOOK, "t-keep", GUIDE, "# First side\n");
    // The other side edits the same file later in time; the merge keeps the
    // first parent's text and so discards it.
    let side = id(&lab
        .host
        .commit(
            HANDBOOK,
            &CommitSpec {
                committed_at: Some("2027-06-01T00:00:00Z".to_owned()),
                ..commit_on(
                    "t-keep-side",
                    Some("main"),
                    vec![text(GUIDE, "# Other side\n")],
                )
            },
        )
        .unwrap());
    let merge = id(&lab
        .host
        .commit(
            HANDBOOK,
            &CommitSpec {
                merge_with: vec![side.as_str().to_owned()],
                ..commit_on("t-keep", None, vec![])
            },
        )
        .unwrap());

    let found = tracked(lab.track(&fetcher, track("t-keep", GUIDE, &root)).await);
    assert_eq!(found.head, merge);
    assert_eq!(found.latest.commit, first);
    assert_eq!(found.latest.bytes, b"# First side\n");
    // The discarded edit is still part of the branch.
    let kept = tracked(lab.track(&fetcher, track("t-keep", GUIDE, &side)).await);
    assert_eq!(kept.reviewed, ReviewedAtSource::Reachable);
}

// ── Reachability ───────────────────────────────────────────────────────────

#[tokio::test]
async fn a_force_push_a_rewind_and_a_dropped_commit_make_the_reviewed_commit_unavailable() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (root, one) = lab.edited_branch(HANDBOOK, "t-force", GUIDE, "# One\n");
    let reachable = |outcome| tracked(outcome).reviewed;

    assert_eq!(
        reachable(lab.track(&fetcher, track("t-force", GUIDE, &one)).await),
        ReviewedAtSource::Reachable
    );
    // Another commit off the same parent replaces it: `one` is on no branch
    // history any more (the two diverged).
    let two = id(&lab
        .host
        .commit(
            HANDBOOK,
            &commit_on("t-force", Some("main"), vec![text(GUIDE, "# Two\n")]),
        )
        .unwrap());
    let found = tracked(lab.track(&fetcher, track("t-force", GUIDE, &one)).await);
    assert_eq!(found.reviewed, ReviewedAtSource::Unavailable);
    // The stored copy's source still reads: the latest is the new commit.
    assert_eq!(found.latest.commit, two);

    // Moving the branch back makes it reachable again.
    lab.host
        .set_branch(HANDBOOK, "t-force", one.as_str())
        .unwrap();
    assert_eq!(
        reachable(lab.track(&fetcher, track("t-force", GUIDE, &one)).await),
        ReviewedAtSource::Reachable
    );
    // A branch rewound below the reviewed commit does not contain it either.
    lab.host
        .set_branch(HANDBOOK, "t-force", root.as_str())
        .unwrap();
    assert_eq!(
        reachable(lab.track(&fetcher, track("t-force", GUIDE, &one)).await),
        ReviewedAtSource::Unavailable
    );

    // Garbage collection: a commit a branch still reaches cannot be dropped;
    // an orphaned one can, and the host then does not know it at all.
    lab.host
        .set_branch(HANDBOOK, "t-force", two.as_str())
        .unwrap();
    assert_eq!(
        lab.host.remove_commit(HANDBOOK, two.as_str()),
        Err("reachable")
    );
    lab.host.remove_commit(HANDBOOK, one.as_str()).unwrap();
    let compares = lab.host.compare_hits(HANDBOOK);
    assert_eq!(
        reachable(lab.track(&fetcher, track("t-force", GUIDE, &one)).await),
        ReviewedAtSource::Unavailable
    );
    assert_eq!(lab.host.compare_hits(HANDBOOK), compares + 1);
}

#[tokio::test]
async fn a_reviewed_commit_of_another_object_format_is_left_to_the_compare() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (_, changed) = lab.edited_branch(HANDBOOK, "t-format", GUIDE, "# Edited\n");
    let wide = id(&"a".repeat(64));
    assert_ne!(wide, changed);

    let found = tracked(lab.track(&fetcher, track("t-format", GUIDE, &wide)).await);
    assert_eq!(found.reviewed, ReviewedAtSource::Unavailable);
    assert_eq!(lab.host.compare_hits(HANDBOOK), 1);

    // The host's own word counts: a compare that fails is no answer.
    lab.host.set_commit_fault(HANDBOOK, "compare", status(500));
    assert_eq!(
        lab.track(&fetcher, track("t-format", GUIDE, &wide)).await,
        failed(ConnectorIssue::ProviderError)
    );
}

// ── The path is gone ───────────────────────────────────────────────────────

#[tokio::test]
async fn a_missing_branch_path_or_file_is_not_found_and_stops_the_reads() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let reviewed = id(&lab.host.branch(HANDBOOK, "main").unwrap());

    // No such branch: the head read already fails.
    assert_eq!(
        lab.track(&fetcher, track("t-none", GUIDE, &reviewed)).await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(lab.hits(HANDBOOK), (1, 0, 0, 0));
    // A path nobody ever had: an empty history.
    assert_eq!(
        lab.track(&fetcher, track("main", "docs/never.md", &reviewed))
            .await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(lab.hits(HANDBOOK), (2, 1, 0, 0));

    // Deleted: the latest commit of the path is its deletion and has no file.
    let deleted = CommitSpec {
        deletes: vec![GUIDE.to_owned()],
        ..commit_on("t-gone", Some("main"), vec![])
    };
    lab.host.commit(HANDBOOK, &deleted).unwrap();
    assert_eq!(
        lab.track(&fetcher, track("t-gone", GUIDE, &reviewed)).await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(lab.hits(HANDBOOK), (3, 2, 1, 0));

    // Renamed is deleted: the new name is neither looked up nor offered.
    let renamed = CommitSpec {
        deletes: vec!["docs/notes.txt".to_owned()],
        ..commit_on(
            "t-gone",
            None,
            vec![text("docs/notes-renamed.txt", "Handbook notes\n")],
        )
    };
    lab.host.commit(HANDBOOK, &renamed).unwrap();
    assert_eq!(
        lab.track(&fetcher, track("t-gone", "docs/notes.txt", &reviewed))
            .await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(
        lab.host
            .contents_hits(HANDBOOK, Some("docs/notes-renamed.txt")),
        0
    );

    // Restored: the same read succeeds again.
    lab.host
        .commit(
            HANDBOOK,
            &commit_on("t-gone", None, vec![text(GUIDE, "# Back\n")]),
        )
        .unwrap();
    assert_eq!(
        tracked(lab.track(&fetcher, track("t-gone", GUIDE, &reviewed)).await)
            .latest
            .bytes,
        b"# Back\n"
    );
}

// ── Every 11.7 check on the new reads ──────────────────────────────────────

/// Which answer of a track a fault is put on.
#[derive(Clone, Copy, Debug)]
enum Read {
    Head,
    History,
    Contents,
}

fn put_fault(lab: &Lab, read: Read, branch: &str, path: &str, fault: FaultSpec) {
    match read {
        Read::Head => lab
            .host
            .set_commit_fault(HANDBOOK, &format!("heads/{branch}"), fault),
        Read::History => lab.host.set_commit_fault(HANDBOOK, "history", fault),
        Read::Contents => lab.host.set_fault(HANDBOOK, path, fault),
    };
}

#[tokio::test]
async fn statuses_and_tampering_of_each_read_map_to_the_closed_vocabulary() {
    let cases: Vec<(Read, FaultSpec, ConnectorIssue)> = vec![
        (Read::Head, status(404), ConnectorIssue::NotFound),
        (Read::Head, status(422), ConnectorIssue::NotFound),
        (Read::Head, status(401), ConnectorIssue::AccessDenied),
        (Read::Head, rate_limited(), ConnectorIssue::RateLimited),
        (Read::Head, redirect(), ConnectorIssue::InvalidResponse),
        (
            Read::Head,
            tamper(Tamper::NotJson),
            ConnectorIssue::InvalidResponse,
        ),
        (Read::History, status(404), ConnectorIssue::NotFound),
        (Read::History, status(422), ConnectorIssue::NotFound),
        (Read::History, status(403), ConnectorIssue::AccessDenied),
        (Read::History, rate_limited(), ConnectorIssue::RateLimited),
        (Read::History, status(429), ConnectorIssue::RateLimited),
        (Read::History, status(500), ConnectorIssue::ProviderError),
        (Read::History, redirect(), ConnectorIssue::InvalidResponse),
        (
            Read::History,
            tamper(Tamper::NotJson),
            ConnectorIssue::InvalidResponse,
        ),
        (
            Read::History,
            tamper(Tamper::CommitShaShort),
            ConnectorIssue::InvalidResponse,
        ),
        (
            Read::History,
            tamper(Tamper::CommitShaUpper),
            ConnectorIssue::InvalidResponse,
        ),
        (
            Read::History,
            tamper(Tamper::Date),
            ConnectorIssue::InvalidResponse,
        ),
        (Read::Contents, status(404), ConnectorIssue::NotFound),
        (Read::Contents, status(403), ConnectorIssue::AccessDenied),
        (Read::Contents, status(502), ConnectorIssue::ProviderError),
        (Read::Contents, redirect(), ConnectorIssue::InvalidResponse),
        (
            Read::Contents,
            tamper(Tamper::BlobSha),
            ConnectorIssue::InvalidResponse,
        ),
        (
            Read::Contents,
            tamper(Tamper::Base64),
            ConnectorIssue::InvalidResponse,
        ),
        (
            Read::Contents,
            tamper(Tamper::Size),
            ConnectorIssue::InvalidResponse,
        ),
        (
            Read::Contents,
            tamper(Tamper::EncodingNone),
            ConnectorIssue::InvalidResponse,
        ),
    ];
    for (read, fault, expected) in cases {
        let lab = lab().await;
        let fetcher = lab.fetcher();
        let (reviewed, _) = lab.edited_branch(HANDBOOK, "t-faults", GUIDE, "# Edited\n");
        put_fault(&lab, read, "t-faults", GUIDE, fault.clone());
        assert_eq!(
            lab.track(&fetcher, track("t-faults", GUIDE, &reviewed))
                .await,
            failed(expected),
            "{read:?} {fault:?}"
        );
        // A failed read ends the track: later reads are never made.
        let (_, history, contents, compare) = lab.hits(HANDBOOK);
        let reached = match read {
            Read::Head => (0, 0, 0),
            Read::History => (1, 0, 0),
            Read::Contents => (1, 1, 0),
        };
        assert_eq!((history, contents, compare), reached, "{read:?} {fault:?}");
    }
}

#[tokio::test]
async fn what_the_file_is_is_judged_at_the_path_history_commit() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let reviewed = id(&lab.host.branch(HANDBOOK, "main").unwrap());
    // A symbolic link answers with its target's path, a submodule is no
    // file, a pointer is LFS, and the host's own rate limit and failure
    // answers of those paths are the same closed values.
    for (path, expected) in [
        ("docs/link.md", ConnectorIssue::NotAFile),
        ("docs/vendor", ConnectorIssue::NotAFile),
        ("docs/big.md", ConnectorIssue::LfsPointer),
        ("docs/huge.md", ConnectorIssue::TooLarge),
        ("docs/limited.md", ConnectorIssue::RateLimited),
        ("docs/failing.md", ConnectorIssue::ProviderError),
    ] {
        assert_eq!(
            lab.track(&fetcher, track("main", path, &reviewed)).await,
            failed(expected),
            "{path}"
        );
    }
    // The head is the reviewed commit and no read failed past the contents:
    // no compare was ever needed.
    assert_eq!(lab.host.compare_hits(HANDBOOK), 0);
}

// ── The compare read ───────────────────────────────────────────────────────

#[tokio::test]
async fn a_compare_that_does_not_settle_the_reviewed_commit_fails_the_whole_read() {
    let cases: Vec<(FaultSpec, ConnectorIssue)> = vec![
        (status(500), ConnectorIssue::ProviderError),
        (status(503), ConnectorIssue::ProviderError),
        (status(410), ConnectorIssue::ProviderError),
        (status(403), ConnectorIssue::AccessDenied),
        (status(401), ConnectorIssue::AccessDenied),
        (rate_limited(), ConnectorIssue::RateLimited),
        (status(429), ConnectorIssue::RateLimited),
        (tamper(Tamper::NotJson), ConnectorIssue::InvalidResponse),
        (
            tamper(Tamper::UnknownStatus),
            ConnectorIssue::InvalidResponse,
        ),
    ];
    for (fault, expected) in cases {
        let lab = lab().await;
        let fetcher = lab.fetcher();
        let (reviewed, _) = lab.edited_branch(HANDBOOK, "t-compare", GUIDE, "# Edited\n");
        lab.host
            .set_commit_fault(HANDBOOK, "compare", fault.clone());
        assert_eq!(
            lab.track(&fetcher, track("t-compare", GUIDE, &reviewed))
                .await,
            failed(expected),
            "{fault:?}"
        );
        assert_eq!(lab.hits(HANDBOOK), (1, 1, 1, 1), "{fault:?}");
    }
}

#[tokio::test]
async fn only_a_compare_that_names_the_commit_gone_or_reachable_settles_the_state() {
    let cases: Vec<(FaultSpec, ReviewedAtSource)> = vec![
        (status(404), ReviewedAtSource::Unavailable),
        (status(422), ReviewedAtSource::Unavailable),
        // A large file list and a hostile message are not read.
        (tamper(Tamper::CompareExtras), ReviewedAtSource::Reachable),
    ];
    for (fault, expected) in cases {
        let lab = lab().await;
        let fetcher = lab.fetcher();
        let (reviewed, changed) = lab.edited_branch(HANDBOOK, "t-compare", GUIDE, "# Edited\n");
        lab.host
            .set_commit_fault(HANDBOOK, "compare", fault.clone());
        let found = tracked(
            lab.track(&fetcher, track("t-compare", GUIDE, &reviewed))
                .await,
        );
        assert_eq!(found.head, changed, "{fault:?}");
        assert_eq!(found.latest.bytes, b"# Edited\n", "{fault:?}");
        assert_eq!(found.reviewed, expected, "{fault:?}");
        assert_eq!(lab.hits(HANDBOOK), (1, 1, 1, 1), "{fault:?}");
    }
}

#[tokio::test]
async fn a_compare_that_runs_out_of_the_shared_time_fails_the_read() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (reviewed, _) = lab.edited_branch(HANDBOOK, "t-late", GUIDE, "# Edited\n");
    lab.host.set_commit_fault(HANDBOOK, "compare", slow(1_500));
    let quick = GitBudget {
        timeout_ms: 400,
        ..budget()
    };
    let started = tokio::time::Instant::now();
    let outcome = lab
        .track(
            &fetcher,
            Track {
                budget: quick,
                ..track("t-late", GUIDE, &reviewed)
            },
        )
        .await;
    assert_eq!(outcome, failed(ConnectorIssue::TimedOut));
    assert!(started.elapsed() < Duration::from_millis(1_400));
}

#[tokio::test]
async fn a_compare_that_redirects_is_an_invalid_response() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (reviewed, _) = lab.edited_branch(HANDBOOK, "t-redirect", GUIDE, "# Edited\n");
    lab.host.set_commit_fault(HANDBOOK, "compare", redirect());
    assert_eq!(
        lab.track(&fetcher, track("t-redirect", GUIDE, &reviewed))
            .await,
        failed(ConnectorIssue::InvalidResponse)
    );
}

// ── Deadline and request counts ────────────────────────────────────────────

#[tokio::test]
async fn one_deadline_covers_all_four_reads() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (reviewed, _) = lab.edited_branch(HANDBOOK, "t-slow", GUIDE, "# Edited\n");
    let quick = GitBudget {
        timeout_ms: 400,
        ..budget()
    };
    // Each delay fits, three together do not.
    lab.host
        .set_commit_fault(HANDBOOK, "heads/t-slow", slow(150));
    lab.host.set_commit_fault(HANDBOOK, "history", slow(150));
    lab.host.set_fault(HANDBOOK, GUIDE, slow(150));
    lab.host.set_commit_fault(HANDBOOK, "compare", slow(150));
    assert_eq!(
        lab.track(
            &fetcher,
            Track {
                budget: quick,
                ..track("t-slow", GUIDE, &reviewed)
            }
        )
        .await,
        failed(ConnectorIssue::TimedOut)
    );
    // The same delays inside the standard deadline are fine, and a track is
    // never more than four requests.
    let before = lab.hits(HANDBOOK);
    let found = tracked(lab.track(&fetcher, track("t-slow", GUIDE, &reviewed)).await);
    assert_eq!(found.reviewed, ReviewedAtSource::Reachable);
    let after = lab.hits(HANDBOOK);
    assert_eq!(
        (
            after.0 - before.0,
            after.1 - before.1,
            after.2 - before.2,
            after.3 - before.3
        ),
        (1, 1, 1, 1)
    );
}

// ── Credentials ────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_bearer_value_is_sent_on_all_four_reads_and_only_the_host_decides() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (reviewed, _) = lab.edited_branch(LOCKED, "t-bearer", PLAN, "# Locked edit\n");
    let token = secret(LOCKED_TOKEN);

    let found = tracked(
        lab.track(
            &fetcher,
            Track {
                connection: "fake-git",
                repository: LOCKED,
                credential: Some(&token),
                ..track("t-bearer", PLAN, &reviewed)
            },
        )
        .await,
    );
    assert_eq!(found.reviewed, ReviewedAtSource::Reachable);
    for endpoint in ["commits", "history", "compare", "contents/docs/plan.md"] {
        assert_eq!(
            header(&lab.host, LOCKED, endpoint, "authorization"),
            Some(format!("Bearer {LOCKED_TOKEN}")),
            "{endpoint}"
        );
    }
    assert_eq!(lab.host.auth_stats(LOCKED), (4, 0, 0));

    // Without it the private repository looks absent at the first read.
    assert_eq!(
        lab.track(
            &fetcher,
            Track {
                repository: LOCKED,
                ..track("t-bearer", PLAN, &reviewed)
            }
        )
        .await,
        failed(ConnectorIssue::NotFound)
    );
    assert_eq!(lab.hits(LOCKED), (2, 1, 1, 1));
}

#[tokio::test]
async fn an_echoed_credential_in_any_read_fails_closed_without_leaking() {
    let old = secret("ideapot-planted-old-value");
    let new = secret(LOCKED_TOKEN);
    let forbidden = [&old, &new];
    let old_value = old.expose().to_owned();

    // Reflected only in a header of the compare answer: the document was
    // read, and still nothing is handed back.
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let (reviewed, _) = lab.edited_branch(LOCKED, "t-echo", PLAN, "# Locked edit\n");
    let request = || Track {
        connection: "fake-git",
        repository: LOCKED,
        credential: Some(&new),
        forbidden: &forbidden,
        ..track("t-echo", PLAN, &reviewed)
    };
    lab.host
        .set_commit_fault(LOCKED, "compare", reflected(&old_value));
    let outcome = lab.track(&fetcher, request()).await;
    assert_eq!(outcome, failed(ConnectorIssue::InvalidResponse));
    assert_eq!(lab.hits(LOCKED), (1, 1, 1, 1));
    let shown = format!("{outcome:?}");
    assert!(!shown.contains(&old_value) && !shown.contains("connector-fake"));

    // The control: an unrelated header is fine.
    lab.host
        .set_commit_fault(LOCKED, "compare", reflected("unrelated"));
    assert_eq!(
        tracked(lab.track(&fetcher, request()).await).reviewed,
        ReviewedAtSource::Reachable
    );

    // Each other read, header or body, in turn.
    for (read, fault) in [
        ("heads/t-echo", reflected(&old_value)),
        ("history", reflected(&old_value)),
        ("history", tamper(Tamper::EchoAuthorization)),
        ("compare", tamper(Tamper::EchoAuthorization)),
    ] {
        lab.host
            .set_commit_fault(LOCKED, "compare", FaultSpec::default());
        lab.host.set_commit_fault(LOCKED, read, fault);
        assert_eq!(
            lab.track(&fetcher, request()).await,
            failed(ConnectorIssue::InvalidResponse),
            "{read}"
        );
        lab.host
            .set_commit_fault(LOCKED, read, FaultSpec::default());
    }
    lab.host.set_fault(LOCKED, PLAN, reflected(&old_value));
    assert_eq!(
        lab.track(&fetcher, request()).await,
        failed(ConnectorIssue::InvalidResponse)
    );
}

// ── Refusals ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn nothing_outside_the_configuration_the_grants_or_the_name_rules_reaches_the_host() {
    let lab = lab().await;
    let fetcher = lab.fetcher();
    let connection = lab.config.git("plain-git").unwrap();
    let reviewed = id(&lab.host.branch(HANDBOOK, "main").unwrap());
    let docs_only = {
        let mut permitted = PermittedGitScopes::none();
        permitted.insert(
            "plain-git",
            Uuid::from_u128(7),
            GitScope::new(HANDBOOK, Some("/docs/")).unwrap(),
        );
        permitted
    };
    let refused = |outcome| assert_eq!(outcome, GitTrackOutcome::Refused);

    for (repository, path) in [
        (HANDBOOK, "secret/keys.md"),
        (HANDBOOK, "docs/../secret/keys.md"),
        ("team/ungranted", GUIDE),
        ("outside/repo", GUIDE),
    ] {
        refused(
            lab.track_within(
                &fetcher,
                Track {
                    repository,
                    ..track("main", path, &reviewed)
                },
                &docs_only,
            )
            .await,
        );
    }
    for branch in ["", "a//b", "a/../b", "/a", "a/", "a.lock/b"] {
        refused(lab.track(&fetcher, track(branch, GUIDE, &reviewed)).await);
    }
    refused(
        lab.track_within(
            &fetcher,
            track("main", GUIDE, &reviewed),
            &PermittedGitScopes::none(),
        )
        .await,
    );
    // A look-alike connection is not the configured one.
    let mut lookalike = connection.clone();
    lookalike.label = "Another label".to_owned();
    let repository = GitRepository::parse(HANDBOOK).unwrap();
    refused(
        fetcher
            .track(GitTrackRequest {
                connection: &lookalike,
                repository: &repository,
                path: GUIDE,
                branch: "main",
                reviewed: &reviewed,
                budget: &budget(),
                credential: None,
                permitted: &PermittedGitScopes::whole_repositories(&lookalike, Uuid::from_u128(1)),
                forbidden: &[],
            })
            .await,
    );
    assert_eq!(lab.hits(HANDBOOK), (0, 0, 0, 0));
    for repository in ["team/ungranted", "outside/repo"] {
        assert_eq!(lab.hits(repository), (0, 0, 0, 0));
    }
    // The control: inside the grant the same fetcher tracks.
    assert!(matches!(
        lab.track_within(&fetcher, track("main", GUIDE, &reviewed), &docs_only)
            .await,
        GitTrackOutcome::Tracked(_)
    ));
}

#[tokio::test]
async fn the_composite_routes_a_track_to_the_git_fetcher_and_a_web_fetcher_alone_refuses() {
    let lab = lab().await;
    let web = WebFetcher::with_fixture_resolver(lab.config.clone(), loopback).unwrap();
    let composite = ConnectorFetcher::new(
        WebFetcher::with_fixture_resolver(lab.config.clone(), loopback).unwrap(),
        lab.fetcher(),
    );
    let connection = lab.config.git("plain-git").unwrap();
    let repository = GitRepository::parse(HANDBOOK).unwrap();
    let permitted = PermittedGitScopes::whole_repositories(connection, Uuid::from_u128(1));
    let reviewed = id(&lab.host.branch(HANDBOOK, "main").unwrap());
    let limits = budget();
    let request = || GitTrackRequest {
        connection,
        repository: &repository,
        path: GUIDE,
        branch: "main",
        reviewed: &reviewed,
        budget: &limits,
        credential: None,
        permitted: &permitted,
        forbidden: &[],
    };

    assert_eq!(web.track_git(request()).await, GitTrackOutcome::Refused);
    assert_eq!(lab.hits(HANDBOOK), (0, 0, 0, 0));
    let found = tracked(composite.track_git(request()).await);
    assert_eq!(found.latest.commit, reviewed);
    assert_eq!(found.reviewed, ReviewedAtSource::Reachable);
}
