# Current-tech review — U54 architecture update

**Review date:** 2026-10-14  
**Verdict:** Changes requested: the selected technologies and eight current Stack versions are confirmed, but the newly committed Dioxus fullstack deployment conflicts with AD-1, and the Playwright freshness claim needs updating.  
**Counts:** critical 0 · high 0 · medium 1 · low 1.

## Scope and evidence boundary

Reviewed the architecture spine, its decision/version memlog, D52–D58, and the consuming spec. Focus: AD-1/2/4/12/15, UI e2e and container conventions, Stack, and updated Deferred rows. The working-tree `git diff` for the spine and memlog was empty; update attribution follows the explicitly supplied U54 change list and D52–D58, not an invented uncommitted patch.

This is a primary-source/documentation and limited source-code reality check, not an execution report. No builds, tests, lint, browser sessions, or network RustFS operations were run. The crates.io API returned HTTP 403 through the reader; versioned docs.rs package metadata, package source/readme material, the Rust release API, the PostgreSQL site, and npm registry were used instead. A failed docs.rs documentation build is not evidence that a published crate is unavailable or that application builds fail.

Rationale belongs in the memlog by design; this review does not ask to duplicate rationale or evidence URLs throughout the spine.

## Findings

### CT-U54-01 — Permit the server composition root to link the Dioxus web crate

- **Severity:** medium
- **Location:** AD-1 Rule, line 65; dependency diagram, lines 39–60; interactions with container convention and Structural Seed.
- **Problem:** D53 now commits to Dioxus fullstack SSR/server functions, and D58 explicitly makes `server` the executable including the web UI. However, AD-1 prohibits every workspace dependency absent from the diagram and permits only one exception, `web → application` under `server`. There is no `server → web` edge. The published Dioxus 0.7.10 Axum integration installs the root component and server-function routes with `.serve_dioxus_application(..., App)`: the composition root must link the crate owning that component and its server functions. Following the current graph therefore prevents the declared server executable from composing the declared web implementation. Serving static WASM alone would not implement the committed SSR/server-function role. This is an interaction introduced by committing to Dioxus fullstack and the web-inclusive server executable, not a criticism of the feature rename itself.
- **Concrete fix:** Add `server → web` to the allowed workspace graph, with `server` depending on `web` with its server-side feature enabled. Keep `web → application` conditional on `web/server`, keep the browser build free of application/adapter dependencies, and place Dioxus route/component installation in the declared server composition root. The dependency gate must accept this delivery-layer composition edge.
- **Evidence:** [dioxus-server 0.7.10 package README, Axum Integration](https://docs.rs/crate/dioxus-server/0.7.10) shows the root component passed to router installation, and its dependencies include Axum `^0.8.4`; [Dioxus 0.7.10 features](https://docs.rs/crate/dioxus/0.7.10/features) confirms `server` enables server support and SSR. The receiving/dispatch side was checked: Dioxus router installation serves the root component and registers server-function handling, rather than treating the UI as merely static files.

### CT-U54-02 — Refresh the Playwright version or mark it as an intentional pin

- **Severity:** low
- **Location:** Stack, Playwright Test row, line 181; associated memlog U54 version claim.
- **Problem:** `@playwright/test` 1.64.0 exists, but the npm `latest` endpoint now returns 1.64.1. The official 1.64.1 release was published on October 14 and fixes two regressions, including Chromium cross-origin redirect failures when a route is registered. Thus 1.64.0 cannot currently be presented as the independently confirmed latest release. No claim is made that IdeaPot necessarily triggers either regression; this is a freshness finding explicitly requested by this lens, not a merge blocker by itself. The earlier same-day lookup may have preceded the patch release.
- **Concrete fix:** Update the Stack version and dated memlog evidence to 1.64.1, keeping any subsequently chosen browser/container assets aligned with the package version. Alternatively retain 1.64.0 as an explicit intentional pin, record the newer patch and reason for retaining it, and stop describing it as current/latest.
- **Evidence:** [pinned npm package](https://registry.npmjs.org/@playwright/test/1.64.0), [npm latest](https://registry.npmjs.org/@playwright/test/latest), [official v1.64.1 release and fixes](https://github.com/microsoft/playwright/releases/tag/v1.64.1), [Playwright Docker version-matching guidance](https://playwright.dev/docs/docker).

## Stack audit — all nine rows

| Spine row | Independent evidence | Result as observed on review date |
| --- | --- | --- |
| Rust 1.99.0 | [official announcement](https://blog.rust-lang.org/2026/10/01/Rust-1.99.0/), [official latest release API](https://api.github.com/repos/rust-lang/rust/releases/latest) | Confirmed released October 1; latest non-prerelease tag is 1.99.0. |
| Tokio 1.53.3 | [versioned package metadata](https://docs.rs/crate/tokio/1.53.3) | Confirmed released October 13; package version list shows 1.53.3 as current. Async runtime role fits. |
| Axum 0.8.9 | [versioned package metadata](https://docs.rs/crate/axum/0.8.9) | Confirmed released April 14; current package version list. HTTP server/router and SSE role fits. |
| turso 0.8.3 | [versioned package metadata and README](https://docs.rs/crate/turso/0.8.3) | Confirmed released October 12; current non-prerelease version. In-process SQLite-compatible Rust API with transactions fits the deferred development-backend role. docs.rs rustdoc build failed; package metadata and README remain available. |
| SQLx 0.9.0 | [versioned package metadata and README](https://docs.rs/crate/sqlx/0.9.0) | Confirmed released May 21; current version list. PostgreSQL driver, Tokio runtime option, migrations and transactions are documented. |
| PostgreSQL 18.6 | [official versioning policy](https://www.postgresql.org/support/versioning/) | Confirmed current minor of supported major 18; support through November 14, 2030. The page still lists major 19 as beta, not a replacement stable requirement. |
| Dioxus 0.7.10 | [versioned package metadata](https://docs.rs/crate/dioxus/0.7.10), [features](https://docs.rs/crate/dioxus/0.7.10/features) | Confirmed released July 30; latest stable 0.7.10, with 0.8.0-alpha releases distinguished from stable. Fullstack and server features exist. |
| object_store 0.14.2 | [versioned package metadata](https://docs.rs/crate/object_store/0.14.2) | Confirmed released September 15; current published version list. Planned 0.14.3 is a release schedule entry, not evidence of a published replacement. |
| Playwright Test 1.64.0 | [pinned npm package](https://registry.npmjs.org/@playwright/test/1.64.0), [npm latest](https://registry.npmjs.org/@playwright/test/latest) | Exists; stale as a latest-version claim because latest is 1.64.1. Both package versions require Node >=20. See CT-U54-02. |

## Integration and committed-decision reality checks

### D53 / AD-1: Dioxus fullstack, feature naming, and Axum

The `ssr → server` change is correct for the declared fullstack role. Dioxus 0.7.10 has separate `fullstack`, `server`, `ssr`, and `web` features. `server` enables `dioxus-server`, forwards the fullstack server feature when present, and enables SSR; `ssr` alone does not enable that complete server-function integration. The `dioxus-server` package declares Axum `^0.8.4`, which admits the selected 0.8.9. Native server/browser feature separation is explicitly described in its README. The remaining issue is the workspace composition edge, not a library incompatibility.

`dioxus-server` 0.7.10 also has a failed docs.rs rustdoc build. Its published dependency metadata and README were inspected directly; no API documentation-build success or IdeaPot compile success is claimed.

### D53 / UI e2e: Playwright and Dioxus

[Official Dioxus 0.7 web testing guidance](https://dioxuslabs.com/learn/0.7/guides/testing/web/llms.txt) explicitly recommends Playwright and links web, liveview, and fullstack examples. It describes starting the Dioxus app with `dx serve` rather than a JavaScript application build. Therefore Playwright with a Rust/Dioxus UI is researched and supported, not a training-data assertion. The guide also describes dioxus-ssr component testing; that is distinct from browser e2e and is not used here to claim e2e success.

CLI seeding, fake ports, fresh databases, hydration markers, SSE position waits and two-user privacy checks are application test contracts, not built-in Dioxus capabilities. Their feasibility is consistent with this stack, but none has been executed. Node >=20 and installed browser/system dependencies belong to the e2e runner rather than the production Rust language choice. [Official container guidance](https://playwright.dev/docs/docker) confirms this separation and warns that package/browser image versions must match.

### D55 / AD-15: SSE and Last-Event-ID

[Axum 0.8.9 SSE module](https://docs.rs/axum/0.8.9/axum/response/sse/index.html) provides `Sse`, `Event`, and keepalive support; [Event::id](https://docs.rs/axum/0.8.9/axum/response/sse/struct.Event.html) supplies the wire event ID. [WHATWG SSE processing and Last-Event-ID](https://html.spec.whatwg.org/multipage/server-sent-events.html#last-event-id) specifies browser automatic reconnect behavior and sending the last event ID. Global ledger positions are compatible with this string-valued field.

Axum does not replay application history or authorize recipients automatically. AD-15 correctly assigns replay to `LedgerReaderPort`, per-recipient filtering to AD-8, and state refresh to ordinary queries. For routing, a browser using the default message event consumes `onmessage`; named event types require corresponding listeners. The spine does not require incompatible named-event dispatch. Recreating an EventSource starts with an empty last-event ID; it is not equivalent to automatic reconnect of the existing object. AD-13 already requires rechecking permission/version at reconnect, and the spine does not claim that the browser retains a cursor across page reloads.

### D56 / AD-2, AD-4, AD-12: object_store and RustFS

[object_store 0.14.2 AmazonS3Builder](https://docs.rs/object_store/0.14.2/object_store/aws/struct.AmazonS3Builder.html) exposes custom endpoint, bucket, region, credentials, addressing style, HTTP allowance, and upload-checksum configuration. [Its package README](https://docs.rs/crate/object_store/0.14.2) documents S3, local-file and memory implementations. These fit the proposed adapter and conformance implementations. The cloud-storage features are not supported on browser WASM, which is consistent with server-only blob access and no direct/presigned client access.

[RustFS repository](https://github.com/rustfs/rustfs) confirms an existing Apache-2.0 Rust S3-compatible object store. Its [compatibility matrix](https://github.com/rustfs/rustfs/blob/main/docs/architecture/s3-compatibility-matrix.md) covers object put/get/delete/head, listing and multipart operations while explicitly limiting broad compatibility claims. No undocumented turnkey RustFS-specific object_store integration was assumed: the proposed integration relies on the documented S3 endpoint seam. Successful interoperability with the user-provided instance remains **unconfirmed**, but is explicitly gated by the Deferred RustFS-adapter story and version/endpoint check, so it is not reported as a hidden merge defect.

Upload-then-commit, server-mediated authorization, no dedup, orphan cleanup and incomplete deletion tracking are product contracts, not automatic guarantees of object_store. The cited APIs make the storage operations available; they do not establish IdeaPot transaction behavior. Actual bucket versioning/object-lock/replication settings and deletion completeness must be checked at that already-deferred adapter acceptance gate; current external evidence does not establish the user instance settings.

### D52 / D54 / D57 / D58 and updated Deferred rows

- **D52:** PostgreSQL-first demo and later Turso conformance are explicit user-approved sequencing, not a claim that Turso support was exercised. The supported PostgreSQL and published Turso versions are independently confirmed above.
- **D54:** Model company and later OIDC/search choices are intentionally unselected. No vendor capability, approval, or compatibility is fabricated. Fake model/clock ports and local-account IdentityPort are application decisions, not externally selected products.
- **D57:** `crates/kernel/src/hashchain.rs:1–104` was read as legacy reference. It really implements a SHA-256 per-stream chain over previous hash and canonical event-header bytes with stream binding. This supports selective reuse feasibility, not drop-in compatibility with the new event envelope or proof that externally signed checkpoints exist in the new implementation. The spine correctly defers that implementation and disclaims chain assurance for earlier records.
- **D58:** [Docker multi-stage builds](https://docs.docker.com/build/building/multi-stage/) and [Compose profiles](https://docs.docker.com/compose/how-tos/profiles/) confirm the named build/deployment mechanisms exist and support the stated roles. One application image can contain server/daemon/cli; a test runner may separately provide Node/browser tooling. Deployment-host and HTTPS choices remain explicitly deferred, not falsely verified.

## Handoff

Resolve CT-U54-01 before using the spine as an independently enforceable implementation contract. Treat CT-U54-02 as a current-version evidence refresh. Eight Stack rows and the stated technology roles were independently confirmed; no compile, browser, database conformance, deployment, or real RustFS interoperability success is claimed.
