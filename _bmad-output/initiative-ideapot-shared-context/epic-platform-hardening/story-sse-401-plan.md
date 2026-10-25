---
title: '플랫폼 보안 경화: SSE 세션 수명, 401 처리, 권한 재판정'
type: 'fix'
ticket: '9.1'
created: '2026-10-25'
status: built
baseline_revision: '13f1aa6'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['edge-case-hunter', 'verification-gap', 'claims-check', 'deletion-check']
review_loop_iteration: 1
followup_review_recommended: false
context:
  - '{project-root}/AGENTS.md'
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-team-demo/epic-team-demo-retrospective.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** epic-team-demo 회고 심 리뷰 1–4번이 발견한 네 허점. (1) SSE 전달 태스크가 구독 시점의 principal UUID만 캡처해 로그아웃·세션 만료 후에도 열린 연결이 사안 식별자·알림을 계속 받는다(`crates/server/src/sse/mod.rs` subscribe). (2) 인증 미들웨어의 401이 빈 본문으로 돌아와 dioxus 클라이언트가 디코드 실패(일시 오류와 동일)로 분류하면 이미 렌더된 비공개 UI가 잔류한다. (3) `ask_question`·`compose_summary`가 처리 승인을 초입에 한 번만 읽어 콘텐츠 읽기 대기 중 철회되어도 provider 호출 전 재판정이 없다. (4) `ask_question`이 맥락 조립에 쓴 workbench 스냅샷의 주장(claim) 스트림 상태를 추론 전에 재확인하지 않아 낡은 주장 상태로 답변이 커밋·예산 차감된다.

**Approach:** (1) SSE 구독이 세션 쿠키 토큰을 `SessionLifetimePort`(server sse 모듈, `AuthState` 구현: `PgSessions::resolve`)와 함께 전달 태스크로 넘기고 루프 매 회전(최소 reconcile 간격 250ms)마다 토큰 활성을 재검증해 무효면 연결을 종료한다. (2) `authenticate_request`의 401 응답에 dioxus `ErrorPayload` 형식(`{"message":"unauthenticated","code":401}`) JSON 본문을 붙여 클라이언트가 `ServerError`로 복원하게 하고, web의 `topic_read_denied`가 `code: 401`도 거부로 분류하며(기존 메시지 매칭 유지) `LiveConnection`이 EventSource 치명 오류(readyState CLOSED — 세션 거부로 재접속 불가) 때 보호 UI를 초기화한다. (3) 두 AI 명령의 provider 호출 직전에 `current_data_processing`을 다시 읽어 `permits` 재판정, 거부면 `Denied`. (4) `ask_question`의 provider 호출 직전에 workbench 스냅샷을 다시 읽어 claim 스트림 이벤트 지문(ClaimRecorded/Reviewed/Related의 ledger event_id 열)이 바뀌면 `Conflict`.

## Boundaries & Constraints

**Always:**
- 회고 액션 1–2 범위(심 1–4번)만 고친다. 새 기능·화면을 만들지 않는다.
- 판정은 기존 서비스·포트 경계 안에서 한다(AD-8). SSE 알림 판정 로직(`read_notification_page`, `AccessService`)은 그대로 둔다.
- 최소 diff: `SseState::new` 시그니처는 유지(기존 호출자 호환), 세션 수명 포트는 빌더로 주입.
- 결정적 테스트만: 실제 LLM/PG 의존 없이 기존 fake(ReadFixture, MemoryCommitPort, ScriptedRealtimeEventReader, lazy pool)를 확장.
- UI 문구 변경 없음(영어 유지). 계측은 기존 `sse.connection` span·tracing 이벤트 안에서 메시지만 추가.

**Never:**
- 프롬프트 인젝션 분리, 오류 계약 typed 번환(회고 액션 5), advisory-lock bounding(액션 6), 통지 정책 스냅샷(액션 10), e2e suite 신규 작성·실행(오케스트레이터 소유).
- `crates/adapters/tests/turso_tracer.rs`, `_bmad-output/initiative-ideapot-shared-context/walkthrough-spike-2-1-turso-tracer/` 비휴집.
- 기존 이벤트 스키마·마이그레이션 변경, 세션 쿠키 형식 변경, SSE 알림 payload 변경.
- 커밋 금지(오케스트레이터 소유).

## Code Map

| 동작 | 파일 | 변경 |
|---|---|---|
| a | `crates/server/src/sse/mod.rs` | `SessionLifetimePort` 트레이트, `SseState.session_lifetime` 필드+빌더, subscribe의 토큰 캡처·사전 검증·루프마다 재검증 후 연결 종료 |
| a | `crates/server/src/auth.rs` | `SESSION_COOKIE` pub(crate), `AuthState`에 `SessionLifetimePort` 구현, 401 JSON 본문 |
| a | `crates/server/src/main.rs` | `AuthState` 조기 생성 후 SSE 상태에 주입 |
| b | `crates/server/src/auth.rs` | 401 응답 본문(`message`/`code`) |
| b | `crates/web/src/routes.rs` | `topic_read_denied`에 `code: 401` 분류 추가 |
| b | `crates/web/src/live_updates.rs` | `LiveConnection` error 핸들러: CLOSED면 보호 UI 초기화(기존 reset 경로 재사용) |
| c | `crates/application/src/services/ai_session.rs` | `ask_question`·`compose_summary` provider 호출 직전 승인 재판정 |
| d | `crates/application/src/services/ai_session.rs` | `claim_event_ids` 지문 + `ask_question` 추론 전 claim 스트림 재확인 |

## Tasks

1. SSE 세션 수명(동작 a) + server 테스트(폐기 시 연결 종료·미수신, 만료 토큰 구독 거부).
2. 401 본문·클라이언트 분류·UI 정리(동작 b) + auth/web 테스트.
3. 승인 재판정·claim 재확인(동작 c·d) + application 테스트(콘텐츠 읽기 중 철회 → Denied/Conflict, model 0호출, 미커밋).
4. `cargo test -p ideapot-server -p ideapot-web -p ideapot-application`, `cargo clippy -p … --all-targets -- -D warnings`, `cargo fmt -p …`.

## Acceptance

- 만료·철회 세션의 SSE 연결 종료(Rust 테스트), 401 후 비공개 UI 정리(본문/분류 테스트), 승인 철회 후 외부 전송 차단(재판정 테스트), 추론 전 주장 상태 재확인(Conflict 테스트).
- e2e 등록 suite은 오케스트레이터 게이트에서 확인(이 스토리 레인 밖).

</intent-contract>

## Implementation Notes

- (기록용) 회고 심#2의 web 측 절반(거부 메시지 매핑 `topic_read_denied` + `access_denied` 신호 초기화)은 epic-team-demo 1.11 `d2c3d74`에 이미 상륙해 있었다. 이 스토리는 빈 본문 401이 만드는 나머지 허점(디코드 실패→일시 오류 취급)을 막는다: 미들웨어 401에 dioxus `ErrorPayload` 호환 본문을 붙이고 `code:401` 분류·SSE 치명 오류 시 UI 정리를 추가했다.

## Verification (2026-10-25, build session)

- `cargo test -p ideapot-server` — lib 19 passed(신규: SSE 철회 종료·만료/쿠키결측 구독 거부·401 본문 형식), 0 failed.
- `cargo test -p ideapot-application` — 201 passed(신규 3: 승인 철회→ask Denied, 승인 철회→summary Denied, 주장 리뷰→Conflict; 모두 model 0호출·미커밋), 0 failed.
- `cargo test -p ideapot-web` — 5 passed(신규: code 401 분류), 0 failed.
- `cargo clippy -p ideapot-server -p ideapot-application -p ideapot-web --all-targets -- -D warnings` — 통과.
- `cargo fmt -p` 위 3크레이트 적용(무관 파일 fmt drift는 되돌림).
- Compose e2e·전역 게이트는 오케스트레이터 소유(미실행).

## Review Triage Log

### 2026-10-25 — Full review pass (gpt-6.1-sol reviewer)
- verdicts: 2 findings — high 2, medium 0, low 0; both accepted and patched by PatchNineOne before the story commit
- findings:
  - `[high]` new SSE `error` listener registration replaced the existing `change` listener in `crates/web/src/live_updates.rs`, silently dropping normal notifications (live refresh + membership-revocation clearing dead) — patched: both registrations restored, both cleanup paths retained.
  - `[high]` `ask_question` re-adjudicated processing approval BEFORE the final workbench snapshot await; approval withdrawn during that await still reached the provider (TOCTOU) — patched: snapshot + claim-fingerprint comparison now runs first, approval adjudication immediately precedes the model call; regression `approval_withdrawn_during_final_snapshot_denies_before_provider_call` asserts Denied, 0 model calls, 0 commits.
- evidence after patches: application suites all green (incl. 3 withdrawal/claim regressions), web 5 passed, workspace clippy `-D warnings` green, fmt clean, `cargo check -p ideapot-server --no-default-features --features web --target wasm32-unknown-unknown` green, compose e2e via `playwright` service **20 passed (1.1m)**.
- verification gap noted by reviewer, not blocking: store-error classification during SSE session recheck (currently treated as revocation — denied-by-default) has no dedicated test; owner: next sweep (deferred-work style, small).
