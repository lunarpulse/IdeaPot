---
title: 'AI 세션 thin path: 비공개 질문에서 근거 사용 기록까지'
type: 'feature'
ticket: '2'
created: '2026-10-15'
status: 'built'
baseline_revision: '34f60cb05dd4792647973c2d9ee86b8768489654'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 사안은 열 수 있지만(1.1) AI 세션이 없다. `ModelPort`, 세션당 질문 한도, AI 출력 파생물, 근거 사용 기록이 없어 이후 스토리(6 맥락 조립, 7 공유)가 올라설 비공개 AI 경로가 비어 있다. ledger는 추가 전용이라 첫 AI 이벤트의 모양을 나중에 고칠 수 없다.

**Approach:** 사안 화면에 S-03 패널을 붙이고 `질문하기 → 한도·데이터 처리 범위 확인 → ModelPort → 답 저장 + 근거 사용 기록 + 한도 차감`을 한 AD-2 commit으로 잇는다. OpenAI `gpt-6-luna` adapter와 가짜 adapter는 같은 port 뒤에 둔다. `e2e/ai-session.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 상태 변경은 명령 → application handler → `domain::decide` → `CommitPort::commit`만 거친다. 질문·답 본문(ContentStore 파생물), 이벤트, 한도 차감은 한 batch다. 요청 주체는 서버 세션에서만 얻는다.
- 모든 AI 출력에 근거 사용 이벤트(AD-10)가 남는다: 출력 ID, 호출 목적, 수신자, 모델 ID·조립 규칙 버전, 사용한 `ContentRef`·이벤트 ID, 권한 판정 ledger 위치, 접근 불가로 빠진 개수·이유. ledger에는 본문이 없고 `ContentRef`만 있다(AD-4).
- 세션은 소유자 한 명 전용이다. 다른 계정에는 세션의 내용·존재·제목이 조회·서버 함수·페이지 제목·접근성 트리 어디에도 나타나지 않는다. 사안·소유자당 세션은 하나다.
- 질문 한도는 설정값이며(코드 상수 금지, 기본 10) 세션이 열릴 때 세션 이벤트에 고정된다. 한도가 설정되지 않았거나 소진되면 모델을 호출하지 않는다. 소진은 성공이 아니라 **미해결**이며 자동 갱신은 없다.
- 모델 호출 전 데이터 처리 범위(D60: OpenAI `gpt-6-luna`, 데모 fixture 공간, 응답 저장 끔 `store:false`, 호스팅 도구 없음)를 확인한다. 범위 밖이거나 알 수 없으면 보내지 않는다(가짜 adapter 경로도 같은 확인을 거친다). 로그·오류에 prompt·출력 본문·API 키를 남기지 않는다.
- `ModelPort`는 `application`이 소유한 작은 trait이고 구현은 `adapters`(feature `llm`)에 둔다. `domain`·`application`은 HTTP 클라이언트에 의존하지 않는다. 운영 composition root는 가짜 adapter와 테스트 시나리오 설정을 켤 수 없다(컴파일 단계 분리).
- AI 출력은 이해 정렬·입장·동의·합의를 만들거나 바꾸지 않는다(AD-10). 이름은 Naming Lexicon을 따른다(Create/Update 등 금지 동사 불가).

**Never:** 접근 정책 확장(entry 3), 전체 `ContextAssembler`와 "일부 관점이 빠짐" 계산(entry 6; 여기서는 사안 제목·목적과 세션 대화만 쓰는 얇은 조립 경계이며 빠진 개수는 0으로 기록), 공유·S-04(7), SSE(8), S-02 자료·주장(5), 영속화 conformance(4), S-12 예산 정책 화면, 간단보기를 하지 않는다. 클라이언트가 보낸 사용자 ID·한도·모델 ID를 신뢰하지 않는다. 1.1 이벤트 바이트, 마이그레이션 `0001`–`0008`, Rust·SQLx 핀을 바꾸지 않는다. 운영 서버에 `MODEL=fake` 같은 전환 스위치를 두지 않는다.

**Decisions (사용자, 2026-10-15):** (1) 한도는 모델 호출 하나마다 1을 차감한다(사용자 질문→답·후속 질문 한 번이 1회). (2) 실패한 모델 호출(오류·시간 초과·형식 오류)은 차감도 commit도 없고 재시도할 수 있다. (3) 재개를 이 스토리에 넣는다: 관리자 CLI가 새 한도를 설정한 뒤 세션 소유자가 명시적으로 재개하며 무응답은 미해결이다. (4) 데이터 처리 범위는 ledger 결정 이벤트(provider·모델·목적·처리 설정·승인자·승인한 사안 ID 목록)로 기록하고 호출 전 사안 ID를 대조한다. (5) 한도 값은 배포 설정 `IDEAPOT_QUESTION_LIMIT`(`.env.example` 기본 10)이며 세션이 열릴 때 세션 이벤트에 고정된다. 미설정이면 세션을 열지 않는다. (6) 범위가 커도 한 계획으로 유지한다(Keep).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 첫 질문 | 한도 설정됨, 범위 안, 가짜 모델 정상 | 세션 열림, 비공개 답(근거·가설·미확인 영역)과 근거 사용 기록이 commit, 남은 질문 감소 | — |
| 같은 `command_id` 재제출 | 응답 유실 후 재시도 | 같은 결과, 모델 재호출·재차감 없음 | 다른 digest면 `Conflict` |
| 한도 소진 | 사용량 = 한도 | 모델 호출 없음, "질문 예산 소진 / 미해결 질문이 남아 있습니다", 입력 막힘 | 자동 갱신 없음 |
| 한도 미설정 | 설정값 없음 | 세션 열기·질문 거부, 모델 호출 없음, 설정 안내 | `Denied`류 오류, commit 없음 |
| 다른 계정(지민) | 준호의 사안·세션 ID | S-01·화면·서버 함수 어디에도 세션 없음 | 존재 여부를 구분하지 않는 같은 응답 |
| 범위 밖/불명 | 데이터 처리 범위 확인 실패 | 모델 호출 없음, commit·차감 없음, 입력 보존 | 오류 상태 표시 |
| 모델 실패·시간 초과·형식 오류 | adapter 오류 | 차감·commit 없음, 오류 표시, 입력 보존 | 재시도 가능 |
| 마지막 한 칸 동시 제출 | 두 요청 | 한 건만 commit, 나머지 `Conflict`, 한도 초과 불가 | 화면에 실패 표시 |
| 재개 | 소진 뒤 관리자 CLI가 새 한도 설정, 소유자가 재개 | 새 한도가 사용량보다 크면 다시 질문 가능 | 새 한도가 사용량 이하면 CLI 거부; 재개 명령 없이는 질문 불가; 소유자가 아니면 재개 불가 |

</frozen-after-approval>

## Code Map

- `crates/domain/src/topic.rs:8-64`, `crates/domain/src/lib.rs:134-215` -- `ContentRef`, `decide` 패턴, 닫힌 `DomainEvent`·canonical encoder. 새 `ai_session` 모듈(세션 stream은 fold 필요)과 이벤트 등록. `domain`은 `kernel`만 의존.
- `crates/domain/src/lib.rs`, `crates/adapters/src/event_wire.rs:32-59`, `crates/adapters/src/pg/ledger.rs:955-1003`, `crates/domain/tests/round_opened_golden.rs:79-92`, `crates/application/src/{projections,services/anchoring,services/round_opening}.rs` -- 새 이벤트가 닫힌 enum의 exhaustive match·wire 번역·재구성에 모두 닿는다. 기존 golden은 보존하고 새 golden을 `crates/domain/tests/golden/`에 추가.
- `crates/application/src/services/topic_opening.rs:45-158` -- 질문 handler의 원형: principal → request digest·idempotency 선조회 → decide → envelope → commit. `ports/topic.rs:38-126`(`CommitBatch`, `ContentWrite`, `IdempotencyKey`, `ContentStorePort::get`)를 재사용.
- `crates/application/src/ports/` -- 새 `model.rs`(`ModelPort`)와 세션 읽기 port. `ports/determinism.rs:51-139` `ClockPort::now_micros`·`IdPort::next_uuid` 재사용(production 이벤트 ID는 프로세스 로컬 카운터 — deferred-work 기록, 이 스토리가 고치지 않음).
- `crates/application/src/testkit/{commit_memory,fakes,determinism_fakes}.rs`, `tests/topic_opening.rs:64-263` -- lock-atomic 메모리 commit, `FakeClock/FakeId`, 재시도·conflict·rollback 테스트 패턴. 가짜 `ModelPort`는 testkit에 둔다.
- `crates/adapters/src/pg/topic_store.rs:104-305,322-419`, `pg/migrate.rs:6-26`, `pg/topic_authorization.rs:16-46` -- pg commit 트랜잭션(READ COMMITTED + advisory barrier), projection catch-up, 소유자 필터. 세션 projection·읽기를 같은 방식으로 추가. 본문을 가져오기 전에 `owner_id`로 거른다.
- `crates/adapters/src/llm.rs:1-2`(빈 scaffold), `crates/adapters/Cargo.toml` -- 여기에 OpenAI `ModelPort` adapter. `Cargo.lock`에 reqwest 0.12.28·hyper 1.10·hyper-rustls 0.27 있음(오프라인 빌드 미검증). `adapters`는 `domain`에 직접 의존 금지(`xtask/src/main.rs:355-513` 게이트), `deny.toml` 라이선스 통과 확인.
- OpenAI: Responses API(`POST /v1/responses`), 모델 ID `gpt-6-luna`, `store:false`, `tools` 없음, structured output JSON schema 사용 가능(developers.openai.com/api/docs/models/gpt-6-luna). 키·베이스 URL·모델 ID는 env로 주입.
- `crates/web/src/routes.rs:89-169,507-560,633-782` -- `request_principal`, `list_topics`/`open_topic` 서버 함수, `Route` enum, TopicHome의 hydration 표지·재시도 command ID·세대 가드. S-01 행에는 링크가 없고(`753-765`) `/session/:id`는 레거시 artifact 화면(`842-869`)이므로 새 사안 route를 추가하고 S-01에서 연결.
- `crates/server/src/main.rs:55-146`, `lib.rs:44-60`, `auth.rs:94-178`, `crates/web/src/app_state.rs:20-58` -- composition root·`AppState` 주입(`OnceLock`)·보호 경로·Origin 검사. 새 페이지 경로를 보호 경로에 추가.
- `crates/cli/src/main.rs:10-263`, `crates/cli/tests/seed_rerun.rs` -- 수작업 dispatch, 엄격한 seed schema v1(fixture·JSON 결과). `admin session-limit`과 seed 확장(결과에 사안·세션 필드 추가 시 버전 처리).
- `e2e/{playwright.config.ts:3-14(testMatch가 tracer.spec.ts만),tracer.spec.ts:4-11,107-153,package.json}`, `docker-compose.yml:39-76`, `Dockerfile`, `.env.example`, `README.md` -- 새 spec 등록, 두 계정(준호·지민은 현재 fixture에 없음) fixture, 비밀 env. 가짜 모델 서버는 `test-kit` feature 전용 합성이다.
- `ux-…/mockups/s03-private-facilitation.html:142-237`, `style/tailwind.css` -- S-03 마크업(aside·목적 라디오·예산·메시지·입력, 소진 상태 문구). 팔레트가 DESIGN.md와 다름은 알려진 불일치이며 여기서 재디자인하지 않는다.
- 변경 금지: `crates/positive-controls/*`, 레거시 artifact/comment 경로, `0001`–`0008`.

## Tasks & Acceptance

**Execution:**
- [ ] `migrations/0009_ai_session.sql` -- 세션 projection(소유자·사안·한도·사용량·상태·checkpoint), 데이터 처리 결정(승인 사안 ID) 저장 -- 토대
- [ ] `crates/domain/src/ai_session.rs`, `crates/domain/src/data_processing.rs` -- `OpenAiSession`·`AskQuestion`·`RaiseQuestionLimit`·`ResumeAiSession`·`ApproveDataProcessing`, 이벤트(세션 열림, 질문·답, 근거 사용, 한도 차감·소진, 한도 상향, 재개, 처리 결정), fold·`decide`, canonical encode·golden -- AD-3·AD-10·AD-11
- [ ] `crates/application/` -- `ModelPort`, 세션 handler(idempotency 선조회, 한도·범위 확인, 모델 호출, 단일 batch), 얇은 맥락 조립, 세션 query, testkit 가짜 모델 -- AD-2·AD-11
- [ ] `crates/adapters/` -- OpenAI `ModelPort`(feature `llm`, 로컬 mock HTTP로 시험), pg 세션 projection·읽기·범위 저장 -- 영속화
- [ ] `crates/wire/` -- 세션·답·예산 DTO(AD-8 통과분만), 오류 봉투 -- 전송
- [ ] `crates/server/`, `crates/web/` -- 사안 route + S-03 패널, S-01 링크, 서버 함수, 보호 경로, `test-kit` 전용 가짜 모델 composition -- UI 한 줄
- [ ] `crates/cli/` -- seed 확장(두 계정·사안·데이터 처리 결정), `admin session-limit`(새 한도), `admin data-processing approve` -- 시드 규약
- [ ] `Dockerfile`, `docker-compose.yml`, `.env.example`, `e2e/` -- e2e용 `test-kit` 빌드 target, env(키·모델·한도), `ai-session.spec.ts`, `testMatch` 확장 -- verify
- [ ] 테스트 -- I/O 매트릭스 전 행(재제출, 소진, 미설정, 타 계정, 범위 밖, 실패, 동시 제출, 재개)
- [ ] `README.md` -- 설정·실행·e2e 문서

**Acceptance Criteria:**
- Given 가짜 모델과 한도 N으로 기동한 e2e 서버, when `e2e/ai-session.spec.ts`를 실행하면, then 준호가 비공개 답을 받고 한도 소진 시 "질문 예산 소진/미해결"로 멈추며 지민의 DOM·접근성 트리·페이지 제목에 그 세션이 없어 통과한다.
- Given 저장된 AI 출력, when ledger와 content store를 검사하면, then 출력마다 근거 사용 이벤트가 있고 이벤트에 본문이 없으며 `ContentRef`만 있다.
- Given 운영 composition(`test-kit` 꺼짐)으로 빌드한 서버, when 기동하면, then 가짜 모델·시나리오 설정이 코드에 없고 한도·모델·키가 없으면 세션을 열지 않는다.
- Given 범위 밖 사안, when 질문하면, then 모델 adapter가 호출되지 않는다(호출 횟수 단언).

## Implementation Notes
**Implementation/verification record (2026-10-15):**

| Matrix row | Evidence | Status |
|---|---|---|
| First question / stored output | `pg_ai_session_persists_owner_scope_budget_and_private_content_atomically`; OpenAI adapter mock; `e2e/ai-session.spec.ts` | PostgreSQL, mock, and browser E2E passed |
| Same `command_id` / changed digest | `command_retry_is_idempotent_and_digest_mismatch_conflicts_without_recalling_model` | Covered |
| Budget exhausted / model not invoked | `spent_budget_prevents_provider_call`; domain reducer test | Covered |
| Missing limit / foreign session | `missing_limit_and_foreign_session_fail_without_model_invocation` | Covered |
| Scope denied / model failure | `out_of_scope_and_model_failure_leave_the_batch_uncommitted` | Covered |
| Simultaneous last slot | `simultaneous_last_slot_requests_commit_exactly_one_debit` | Covered in application fake commit; PostgreSQL race not verified |
| Raise limit then owner resumes | `pg_ai_session_persists_owner_scope_budget_and_private_content_atomically` and domain reducer test | Covered through PostgreSQL handlers and fold |
| Persisted projection, transaction batch, private content, owner-only reads | `pg_ai_session_persists_owner_scope_budget_and_private_content_atomically` | PostgreSQL test passed |
| Static canonical goldens for each AI/processing event | `ai_session_golden.rs` plus eight checked-in `.canonical.hex` fixtures | Passed |
| Browser behavior/second-account non-disclosure | `e2e/ai-session.spec.ts` and `e2e/tracer.spec.ts`, native test-kit server | Both Playwright specs passed |

**Executed:** `cargo build --offline --workspace --all-targets`; `cargo test --offline --workspace`; `cargo clippy --offline --workspace -- -D warnings`; `cargo fmt --check`; `cargo xtask check-license-headers`; production and `test-kit` server builds; `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test --offline -p ideapot-adapters --features pg --test pg_tracer --test pg_ai_session -- --ignored`; `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test --offline -p ideapot-cli --test seed_rerun -- --ignored`; `cargo test --offline -p ideapot-domain --test ai_session_golden`; and native Playwright `ai-session.spec.ts` (1 passed) plus `tracer.spec.ts` (4 passed), using a throwaway PostgreSQL database and test-kit server. Live OpenAI remains unverified; adapter HTTP behavior is covered by mock HTTP. The requested `dx bundle` was attempted but reported a Dioxus CLI/package version mismatch (0.7.10 vs 0.7.9), failed wasm `mio` compilation with server defaults, then the no-default web bundle reported `wasm-opt` SIGABRT (`compile unit size was incorrect`) while emitting bundle assets. The native test-kit server and both browser specs still passed. Docker-only testcontainers coverage remains unavailable (`/var/run/docker.sock` missing); DATABASE_URL-backed PostgreSQL tests passed.


## Plan Change Log

## Review Triage Log

- Quick lens (loop 0): 7 findings — 2 high / 5 medium, 0 false; all route to patch.
- high / patch — `docker-compose.yml:92-99`: the diff deleted the Playwright service's `environment:` key, leaving its variables nested under the `command` list entry; invalid YAML, so `docker compose --profile e2e run --rm --build playwright` cannot load (verified by reading the file against the diff).
- high / patch — `crates/adapters/src/llm.rs:42-45,85-90`: `ResponseItem.content` is required, but Responses API `reasoning` output items carry no `content`; gpt-6-luna defaults to `reasoning.effort` medium, so a real response with a reasoning item fails deserialization before the answer is read, and `find_map` can also pick non-message text (verified against the struct and the model page's reasoning default).
- medium / patch — `crates/adapters/src/pg/topic_store.rs:381-390` (and `administrative_session_state`): projection row and stream version are two separate READ COMMITTED statements; a commit landing between them pairs stale `questions_used` with the new version, so a second answer can commit against one remaining slot and break the AD-10 limit (verified: the projection is updated inside the commit transaction, so the mismatch exists only on this read path).
- medium / patch — `crates/adapters/src/llm.rs:26-30`: `reqwest::Client` has no timeout; a stalled provider leaves the command pending and the UI disabled instead of the retryable failure the matrix requires.
- medium / patch — `crates/adapters/src/llm.rs:14-15`: an empty `OPENAI_API_KEY` (the `.env.example` and compose default) passes `from_env`, so production composition installs the model and sessions open without a usable key, contradicting the acceptance criterion.
- medium / patch — `crates/web/src/routes.rs:254-268`: `ask_topic_ai` skips the `ai_question_limit.is_none()` guard that `open_topic_ai_session` applies; the matrix says an unset limit rejects asking as well.
- medium / patch — `crates/application/src/services/ai_session.rs:397-418`: `raise_question_limit` validates against current state before the idempotency lookup, so a retry of a successful raise (the CLI derives the same command ID) is denied instead of returning the original success; `resume_ai_session` should be checked for the same ordering.

## Design Notes

세션 stream은 새 UUIDv7이고 사안·소유자당 하나는 서버가 `(사안 ID)`에서 유도한 idempotency key로 강제한다(기존 `(주체, 명령 유형, scope, key)` 유일성 재사용; 클라이언트 key 아님). 모델 호출은 commit 밖에서 하고(AD-2 트랜잭션에 외부 I/O 금지) 결과를 한 batch로 commit하며, 세션 stream expected version이 동시 제출의 한도 초과를 막는다. 모델 응답은 구조화 JSON(`근거`·`가설`·`미확인`·선택적 `후속 질문{질문,이유}`)으로 검증하며 어긋나면 거부한다. 얇은 조립 입력은 사안 제목·목적 `ContentRef`와 세션의 이전 질문·답이고 이것이 근거 사용 기록의 `used` 목록이 된다. 가짜 모델은 `test-kit` feature를 켠 별도 서버 빌드에서만 합성하며 응답 시나리오(고정 답, 실패)와 초기화는 그 빌드 전용 설정이다. 이미지의 기본 target은 이 feature를 컴파일하지 않는다.

새 한도는 세션의 총 한도이며 사용량보다 커야 한다(`RaiseQuestionLimit`, 관리자 CLI). 소유자가 `ResumeAiSession`으로 명시 재개하기 전에는 질문할 수 없다(상향만으로 자동 재개 안 됨). 데이터 처리 결정은 `ApproveDataProcessing` 이벤트가 provider·모델 ID·목적·처리 설정(`store:false`·도구 없음)·승인자 계정·승인 사안 ID 목록을 담고, 질문 handler는 호출 직전에 현재 결정이 모두 일치하는지 확인한다. 요청 시각·한도 상태는 `ClockPort`·세션 fold로만 얻는다.

## Verification

**Commands:**
- `cargo test --workspace` -- expected: 통과
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers` -- expected: 통과 (의존 방향 게이트 포함)
- `cargo test -p ideapot-adapters --features pg -- --ignored` -- expected: pg 통합 통과
- `test-kit` 서버 빌드로 마이그레이션·seed 후 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/ai-session.spec.ts` -- expected: 통과

**Manual checks (if no CLI):**
- Docker가 없으면 이미지·compose 실행은 미검증으로 보고한다. 실제 OpenAI 호출은 키가 없어 mock HTTP로만 검증하고 live 호출은 미검증으로 보고한다.

## Code Review

### 2026-10-15

**Code review complete.** 0 `decision-needed`, 12 `patch`, 1 `defer`, 0 rejected.

Scope: Ticket 1.2; baseline `34f60cb05dd4792647973c2d9ee86b8768489654` through the working tree; 56 files, +3847/-53 lines. Full plan-context review. All four lenses completed: blind-hunter, edge-case-hunter, verification-gap, intent-alignment.

All patch findings below are **medium** and have been applied. The deferred finding is **maybe-false**, medium if confirmed, and is unchanged. The plan remains `built`.

- [x] [Review][Patch] Gate the new PostgreSQL integration target behind `pg` [crates/adapters/tests/pg_ai_session.rs:7] — The test unconditionally imports the feature-gated adapter, without a matching Cargo `required-features` entry. Package-local compilation without `pg` fails on this new target; the same run also exposes a separate pre-existing `pg_projection` gating failure.
- [x] [Review][Patch] Isolate the browser scenario from persistent sessions and ambiguous topic selectors [e2e/ai-session.spec.ts:27] — The scenario exhausts the sole session of the stable seeded topic. The persistent Compose volume and idempotent seed preserve that session, so a later run cannot find `Open private session`. Other tracer tests also create titles with the same prefix, making the non-exact link selector ambiguous. Sources: blind-hunter, edge-case-hunter, verification-gap.
- [x] [Review][Patch] Remove the e2e service's production host-port collision [docker-compose.yml:62] — Both `app` and `app-e2e` publish host port 8080. Enabling the e2e profile with `up`, or starting the documented Playwright dependency while the ordinary app is running, causes a bind conflict. Playwright uses the internal Compose service address.
- [x] [Review][Patch] Distinguish a new processing approval from a retry of an earlier decision [crates/cli/src/main.rs:129] — Approve A, then B, then A again: argument-derived command identity replays A's old receipt instead of appending a new decision. The latest effective decision stays B while the CLI reports A approved. Sources: blind-hunter, edge-case-hunter.
- [x] [Review][Patch] Deduplicate concurrent same-command inference before the provider call [crates/application/src/services/ai_session.rs:233] — Two simultaneous requests with the same command ID both miss the completed-receipt lookup and invoke the provider. Commit deduplication prevents a second debit, not a second external call. Runtime reproduction: both requests succeeded, model calls = 2, committed events = 4 for a one-question session.
- [x] [Review][Patch] Keep mutable deployment limits out of existing-session retry identity [crates/application/src/services/ai_session.rs:129] — The owner/topic key is stable, but its digest includes the deployment limit. Runtime reproduction: initial open with 10 succeeded; reopening with 20 returned `Conflict` before the existing-session lookup. Existing sessions are supposed to retain their creation-time limit.
- [x] [Review][Patch] Preserve command-key scope when assigning approval projection identity [crates/adapters/src/pg/topic_store.rs:311] — `approval_id` is globally unique, but the insert uses the raw command UUID while idempotency is principal-scoped. The seed uses one fixed approval command UUID for every fixture; a second fixture with another approver misses idempotency and collides with the first approval's primary key.
- [x] [Review][Patch] Record the authorization checkpoint of the processing decision actually used [crates/application/src/services/ai_session.rs:316] — `owned_session` captures a ledger head before the separate approval lookup. A new approval committed between those reads can authorize the call while `EvidenceUsed` records a position preceding that approval. The audit checkpoint cannot reconstruct the decision used. Source: edge-case-hunter.
- [x] [Review][Patch] Verify prior conversation input and provenance [crates/application/src/services/context_assembler.rs:38] — Application fixtures always have empty history and their models ignore the request; PostgreSQL's second-turn model also ignores its input. Removing history assembly would leave current evidence green while losing conversation context and prior content/event references. Add a deterministic nonempty-history behavior case. Source: verification-gap.
- [x] [Review][Patch] Verify every processing-policy rejection dimension [crates/domain/src/data_processing.rs:57] — Existing denial coverage varies only approved topic IDs. Provider/model/purpose mismatch, response storage enabled, and hosted tools configured have no rejection assertions. Verify denied calls make zero provider calls and no commits. Source: verification-gap.
- [x] [Review][Patch] Exercise foreign direct-detail access, not only home-list absence [crates/adapters/src/pg/topic_store.rs:449] — The browser checks only the observer's home page; PostgreSQL checks foreign sessions but not `owned_topic`. Removing the new topic-owner filter could expose title/purpose through the detail route without failing those checks. Verify direct foreign and nonexistent topic access have equivalent unavailable results and no private DOM/accessibility content. Source: verification-gap.
- [x] [Review][Patch] Assert the deterministic answer body at the browser boundary [e2e/ai-session.spec.ts:33] — The browser checks question text and a static response heading, not the rendered answer. Dropping evidence/hypotheses/unknowns/follow-up sections or clearing the DTO fields would remain green. Assert the fake adapter's known answer content. Source: verification-gap.
- [x] [Review][Defer] Verify stale-response rejection across A→B→A navigation [crates/web/src/routes.rs:1173] — deferred: the topic-ID-only completion guard admits an earlier visit's response if the same component signals survive navigation, potentially overwriting a newer snapshot or draft. Whether Dioxus preserves that component instance on the relevant route transitions was not established. Reproduce with a delayed response and A→B→A navigation, observing mounted component lifetime and draft/session state before changing the guard.

#### Per-finding triage evidence

Verdicts below were assigned before grouping; duplicate reports retain their individual evidence and routing.

| ID | Source | Verdict | Evidence / destination |
| --- | --- | --- | --- |
| 1 | blind-hunter | medium | New `pg_ai_session` unconditionally imports `pg`; package-local no-feature compilation reports E0433 at line 7. Patch: feature gate. |
| 2 | blind-hunter | medium | Stable fixture topic, persistent `pgdata`, and seed idempotency preserve the exhausted session; the open button is rendered only when no session exists. Patch: browser isolation. |
| 3 | blind-hunter | medium | Both Compose services map `8080:8080`; profile activation includes the unprofiled app. Patch: e2e port. Docker runtime unavailable; static configuration conflict is explicit. |
| 4 | blind-hunter | medium | CLI argument-derived identity, handler receipt replay, and latest-position approval selection make A→B→A leave B effective. Patch: approval decision identity. |
| 5 | blind-hunter | medium | Barrier-controlled same-command runtime smoke observed two provider calls and one committed batch. Patch: in-flight deduplication. |
| 6 | blind-hunter | maybe-false | The UUID-only guard is present, but component reuse through A→B→A remains unverified. Defer pending delayed-response browser reproduction. |
| 7 | blind-hunter | medium | Runtime smoke observed `Ok(10)` then `Err(Conflict)` after changing the deployment limit to 20. Patch: existing-session digest. |
| 8 | blind-hunter | medium | Projection primary key is raw command UUID; seed fixes that UUID while idempotency includes principal. A different approver reaches the conflicting insert. Patch: approval projection identity. |
| 9 | edge-case-hunter | medium | Same A→B→A receipt-replay path as finding 4. Patch: approval decision identity. |
| 10 | edge-case-hunter | medium | Session checkpoint and approval are read separately, in that order; the evidence event copies the earlier position. Patch: consistent approval checkpoint. |
| 11 | edge-case-hunter | medium | Reused exhausted session removes the open button; tracer-generated prefix titles also match the non-exact selector. Patch: browser isolation. |
| 12 | verification-gap | medium | Filed regression evidence: history is empty in application fixtures; fake models ignore requests, including PostgreSQL's second question. Patch: history/provenance coverage. |
| 13 | verification-gap | medium | Filed regression evidence: only topic-scope denial is varied, leaving five processing-policy rejection dimensions unexercised. Patch: policy rejection coverage. |
| 14 | verification-gap | medium | Filed regression evidence: observer checks home only, and PostgreSQL foreign checks cover sessions rather than topic detail. Patch: direct-access privacy coverage. |
| 15 | verification-gap | medium | Filed broken-verification evidence: browser assertions accept an answer heading with no answer body. Patch: rendered answer coverage. |
| 16 | verification-gap | medium | Persistent seeded session and conditional open-button rendering independently substantiate the rerun failure. Patch: browser isolation. |

Intent-alignment audit: the implementation provides a thin application/ledger vertical slice with a simplified conversation section. Operator CLI approval is not a user-facing processing confirmation; live OpenAI, downstream sharing, and the full S-03 side-panel design are not established by the browser scenario. These are descriptive scope/evidence distinctions, not additional defects.

#### Verification performed in this review

- `cargo test --offline -p ideapot-application --test ai_session`: **7 passed**.
- `cargo test --offline -p ideapot-adapters --features llm --test llm_mock`: **2 passed**.
- `cargo test --offline -p ideapot-adapters --no-run`: **failed**, including E0433 for the new unguarded `pg_ai_session` target; also reports the separate pre-existing `pg_projection` target.
- Throwaway executable against the current application handlers: changing the opening limit produced `Conflict`; concurrent identical commands made two model calls but committed one four-event batch.
- Docker/Compose execution, live OpenAI, browser navigation-race reproduction, and a browser rerun were not performed in this review. Persistent-session and port findings are established by traced code/configuration, not claimed browser/container observations.

#### Rejected

None.

#### Patch completion and verification

All 12 approved patches applied on 2026-10-15. The deferred navigation-race item and plan status are unchanged.

- PostgreSQL integration target requires `pg`; the separate pre-existing `pg_projection` gating issue remains outside these patches.
- Approval CLI invocations use fresh command IDs; seed IDs derive from the complete logical approval. Projection identity uses the approval event's stream UUID, preserving principal-scoped command uniqueness.
- A per-command guard covers receipt lookup, provider invocation, and commit. Memory uses keyed mutexes; PostgreSQL uses session advisory locks on detached connections. A failed provider call releases the guard for retry.
- Existing owner/topic sessions retain their creation-time limit after deployment configuration changes. Approval lookup and its authorization checkpoint share a single PostgreSQL statement snapshot.
- Regression coverage exercises overlapping commands across adapter instances, retry after provider failure, changed deployment limits, every policy mismatch, prior-turn ordering/provenance, and foreign/nonexistent topic access.
- Each browser run seeds a unique approved topic through the CLI; selectors are exact and answer assertions cover all deterministic response sections. The e2e image includes the CLI, and `app-e2e` no longer publishes host port 8080.

Exercised checks:

- `cargo test --offline --workspace`: passed, including 11 application AI-session tests and the nonempty-history assembler case.
- `cargo clippy --offline --workspace -- -D warnings`, `cargo fmt --check`, and `cargo xtask check-license-headers`: passed.
- `cargo build --offline --workspace --all-targets` and `cargo build --offline -p ideapot-server --features test-kit`: passed.
- `cargo test --offline -p ideapot-adapters --features pg --test pg_ai_session -- --ignored`: 1 passed against local PostgreSQL.
- `cargo test --offline -p ideapot-cli --test seed_rerun -- --ignored`: 1 passed, including distinct fixtures and effective A→B→A approval decisions.
- Fresh hydrated client bundle: `dx bundle --package ideapot-server --platform web --fullstack false --no-default-features --features web --debug-symbols false --out-dir /tmp/ideapot-ticket12-web-smoke --offline` succeeded.
- Native test-kit server with PostgreSQL and `AI_TEST_SCENARIO=fixed-answer`: AI Playwright spec passed twice consecutively without resetting the database; the complete Playwright suite then passed all 5 tests against the same database.
- Additional Chromium surface inspection observed both structured answers and the exhausted budget (`Remaining questions: 0`); screenshot inspected. The shared browser daemon was unavailable, so native Playwright launched Chromium directly. Headless host fonts lack Korean glyphs; DOM assertions verified the complete Korean fixture text.

Limits: Docker is unavailable, so image/Compose execution remains unverified. Live OpenAI and the deferred A→B→A navigation race remain unverified. Initial integration compile/fixture errors and stale-client smoke failures were corrected before the passing checks above.
