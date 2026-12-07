---
title: 'legacy 서버 함수의 접근면 축소'
type: 'feature'
ticket: '7'
created: '2026-12-07'
status: 'built'
baseline_revision: '5b94dad9a099d1a145a847b8e3ae15fcaf5bfb9f'
route: 'oneshot'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 이전 세대 `/session` 화면만 쓰던 서버 함수 5개(`load_artifact`, `import_artifact`, `post_comment`, `load_comments`, `preview_comment`, `crates/web/src/routes.rs`)가 지금도 `inventory`로 서버에 등록되어 HTTP로 닿는다. 제품 화면은 쓰지 않고, 일부는 주체 확인조차 하지 않는다(P7).

**Approach:** D32대로 파일과 보존된 legacy 컴포넌트를 지우지 않고, 이 함수들의 `#[server]`를 클라이언트 빌드에만 적용한다(`#[cfg_attr(not(feature = "server"), server)]`). 서버 빌드에서는 일반 함수로 남아 컴파일되지만 등록되는 엔드포인트가 없고, 그 경로 요청은 등록되지 않은 다른 경로와 같은 응답을 받는다.

</intent-contract>

## Implementation Notes

Oneshot: five attribute lines and one new test; no other file changes are needed, because the client stub keeps the preserved components (`components/comment_composer.rs`, `comment_thread.rs`) compiling on the wasm build and the server build keeps the plain functions. Test: `crates/server/tests/legacy_server_fns.rs` (registration list has none of the five and has three product controls; POSTs to their plain and hashed-looking paths answer like `/api/never_registered_fn4242`).

## Review Triage Log

### 2026-12-07 — Review pass
- verdicts: 0 findings — high 0, medium 0, low 0, false 0, maybe-false 0
- findings: none

## Verification

- `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`, wasm clippy (`-p ideapot-web --features web --target wasm32-unknown-unknown`), `cargo test --locked -p ideapot-server --test legacy_server_fns`, `cargo xtask experience-check`, `cargo xtask verify` (a11y gate) -- expected: 통과.
- 서버 시작 로그의 `Registering:` 목록에 5개가 없음(compose app 로그) 및 두 profile의 전체 e2e suite -- expected: 294 passed.

## Auto Run Result

**Summary.** The five server functions only the previous-generation `/session` screen used (`load_artifact`, `import_artifact`, `post_comment`, `load_comments`, `preview_comment` in `crates/web/src/routes.rs`) are no longer registered with the server. Each is now two items: a `#[cfg(feature = "server")]` plain function with the unchanged body, and a `#[cfg(not(feature = "server"))] #[server]` client stub, so the preserved comment components still compile and no file is deleted (D32). The first attempt, `#[cfg_attr(not(feature = "server"), server)]` on one item, was rejected by `cargo xtask experience-check` (9 T3 violations: the scanner stops treating the body as server-only), so the items were split instead of changing the gate.

**Files changed.** `crates/web/src/routes.rs` (the five functions); `crates/server/tests/legacy_server_fns.rs` (new): the registration list has none of the five and exactly one of each of three product functions, and POSTs to their plain, hashed-looking and oversized-suffix paths answer exactly like `/api/never_registered_fn4242`.

**Review.** Quick lens, one pass: 0 findings. Deferred: none. Follow-up review recommended: `false`.

**Verification (local PG and Turso compose, not hosted CI).**
- `cargo fmt --all --check`, workspace clippy (`--features ideapot-adapters/pg`), wasm clippy and wasm build of `ideapot-web`, `cargo xtask experience-check` (0 violations in 2592 items), `cargo xtask verify` (all guards, including the a11y shell and topic gate): OK on the final tree.
- `cargo test --locked --workspace --no-fail-fast`: all passed, including `legacy_server_fns` and the 1396 web tests.
- e2e: 294 passed on PG and 294 passed on Turso. The app's startup log (`pg-service.log`) lists 93 `Registering: POST` entries, none of the five legacy names, and the product controls (`open_topic`, `ask_topic_ai`, `list_topics_reflected`).

**Residual risks.** The client bundle still contains the five stubs (needed by the preserved components); they reach no endpoint. External callers of the five endpoints, if any existed, now get the unknown-path response; none was found in the repository.
