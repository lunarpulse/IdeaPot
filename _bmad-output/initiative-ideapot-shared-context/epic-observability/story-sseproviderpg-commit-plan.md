---
title: '10.2 임계 구간 계측: 명령·SSE·provider·PG commit'
type: 'feature'
ticket: 2
created: '2026-10-25'
status: built
baseline_revision: 'be99a136f72ca6e9d9f9803e3d47e1b2dba58688'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 10.1이 파이프라인을 깔았지만 정작 임계 구간이 조용하다 — 세 명령 서비스 핸들러와 SSE 전달, provider 호출, PG commit 경로에 span·메트릭이 없어, provider 오류(429/quota vs 네트워크)는 `ModelError::Unavailable`로, SSE 백프레셔는 침묵으로 사라진다.

**Approach:** 네 영역에 계측을 넣는다 — (1) 세 명령 핸들러에 `command` span(outcome·replay 포함)과 명령 카운터·지속시간, (2) SSE 연결 수명 span과 백프레셔 카운터(reserve의 타임아웃/채널 닫힘 분리), (3) provider 호출에 상태 기반 오류 등급과 카운터·지속시간(포트 계약은 불변, 축소 직전에 기록), (4) PG commit·가드에 `#[instrument]` span(기존 `append` 스타일). 메트릭은 `opentelemetry` API 크레이트(global provider 없으면 no-op)로, provider 없는 빌드·테스트는 영향받지 않는다.

## Boundaries & Constraints

**Always:** `ModelError` 포트 계약과 도메인 동작은 그대로 — 등급은 어댑터 안에서 축소 직전에 span·메트릭으로만 기록한다. span 필드는 유한 값(command_type은 `&'static str`, topic_id는 UUID 문자열)만. 기존 `append` span(`ledger.rs:115`)의 스타일을 따른다. `std::time::Instant`는 계측 전용이며 국소 `#[allow]`로 쓴다(10.1 선례). exporter off 시 전 계측 no-op(전 suite 통과가 증명).

**Never:** 사용자 식별 자료를 라벨에 넣지 않는다(principal_id 제외 — 내부 UUID도 라벨 아닌 span 필드로만). 요청 본문·프롬프트 내용을 로그·span에 기록하지 않는다. SDK·OTLP 크레이트는 server `otel` feature에만 둔다 — application/adapters는 API 크레이트만. SSE 정책(타임아웃 시 연결 종료 등)을 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| Provider 성공 | 200 + 스키마 답변 | span `provider.answer`(class=success), 카운터·지속시간 증가 | - |
| Provider 429 | non-2xx 429 | 메트릭 class=rate_limited, `ModelError::Unavailable` 반환 | 포트 불변 |
| Provider 네트워크 | connect/timeout 오류 | class=connect/timeout | 조용 |
| 명령 replay | 동일 command_id 재전송 | command span outcome=replay | - |
| 명령 conflict | 기대 버전 불일치 | outcome=conflict | 기존 오류 반환 |
| SSE 백프레셔 | `reserve` 5s 타임아웃 | `sse.backpressure` 카운터(타임아웃/채널 닫힘 구분), 종료 정책 현행 유지 | - |
| Exporter off | endpoint unset | 계측 no-op, 전 suite 통과 | - |

</frozen-after-approval>

## Code Map

- 세 명령 핸들러(계측 지점 — 플러밍이 인라인 반복됨, 공유 헬퍼 없음): `application/src/services/workbench.rs` `handle_workbench`(:896-1403; 가드 :930, 권한 :931-937, replay 조기반환 :938-947, 커밋 :1379-1394), `understanding.rs` `handle_understanding`(:228-448; 같은 단계 :256/:264-273/:427-439), `agreement.rs` `handle_agreement`(:386-631; :414/:422-431/:610-622). 가용 필드: `command_type`(&'static str, :914-923/:245-249/:403-407), `topic_id`, `command_id`, `principal_id`.
- 신규 헬퍼 `application/src/services/observe.rs`(제안): 카운터 `commands`(service=workbench|understanding|agreement, command, outcome)·히스토그램 `commands.duration` — `opentelemetry` API `global::meter("ideapot")`로 LazyLock 초기화(10.1 `otel.rs` INSTRUMENTS 패턴 참고).
- SSE: `server/src/sse/mod.rs` — `subscribe`(:147 근처, principal 확인 :174), 전달 태스크(:193-208), `reserve`(:89-96; 타임아웃과 채널 닫힘이 같은 `Err(())`로 축소 — 두 map_err :92-95에서 분기). 상수 `SEND_DEADLINE=5s`(:27). 주의: server crate에서 `tracing`은 `otel` feature에만 있음 — `server` feature에 `dep:tracing` 추가 필요.
- Provider: `adapters/src/llm.rs` `answer`(:66-110) — 상태 가시점은 :91-92뿐(status·headers·model_id·purpose·topic_id 가용, 경과시간 없음); 전송 오류 `map_err`(:90)는 `reqwest::Error` 폐기 전 `is_timeout()/is_connect()` 판별 가능. `llm` feature는 `dep:reqwest`뿐 → `dep:tracing`, `dep:opentelemetry` 추가.
- PG: `adapters/src/pg/topic_store.rs` — `acquire_command_guard`(:90-113, detach :97, 어드바이저리 락 :98-109), `commit`(:135-506; 장벽 락 :151-156, 버전 충돌 반환 :210-211), `begin_topic_projection_read`(:791-805, 같은 장벽 :800). 파일에 span 없음. 스타일 기준: `pg/ledger.rs` `#[instrument(skip(self, events), fields(stream_id, command_id))]`(:115) + 파일 상단 allow 2개(:13-14).
- 의존성: 워크스페이스 `opentelemetry`(API, default-features=false) 이미 pin — `application/Cargo.toml`(tracing 무조건 의존과 같은 층위)·`adapters/Cargo.toml`(`pg`,`turso`,`llm` feature에) 추가. clippy.toml이 `std::time::Instant` 금지 — 국소 allow 필수.
- 참고(수정 금지): `command_handler.rs:124-273` 재시도 이벤트는 레거시 substrate 전용(신규 서비스 미경유).

## Tasks & Acceptance

**Execution:**
- [x] `Cargo.toml`(application·adapters) — `opentelemetry` API 의존성 추가(adapters는 llm/pg/turso feature에 tracing과 함께)
- [x] `application/src/services/observe.rs`(신규) — 명령 카운터·지속시간 헬퍼; 세 핸들러에 `command` span(`#[instrument]` 또는 수동 info_span: command_type, topic_id, outcome, replay)과 메트릭 기록
- [x] `server/Cargo.toml` + `sse/mod.rs` — server feature에 `dep:tracing`; 연결 span(`sse.connection`: principal_id, 접속/종료 이벤트), `reserve` 타임아웃/닫힘 분기 + `sse.backpressure`·`sse.connections` 카운터(otel cfg)
- [x] `adapters/src/llm.rs` — 등급 순수 함수(429→rate_limited, 401/403→auth, 5xx→server_error, 기타 4xx→client_error, is_timeout→timeout, is_connect→connect, 그 외→network, 파싱→invalid_response) + `provider.answer` span·`provider.requests` 카운터·`provider.duration`; 포트 반환값 불변
- [x] `adapters/src/pg/topic_store.rs` — `acquire_command_guard`·`commit`·`begin_topic_projection_read`에 `#[instrument]`(append 스타일; fields: stream 수, conflict)
- [x] 단위 테스트 — 등급 함수 표(9류) + `reserve` 분기(가능 시); 기존 suite 회귀는 게이트로

**Acceptance Criteria:**
- Given lgtm+endpoint, when 등록 e2e 여정 1회, then Tempo에서 `http.request → command → append` span 순서가 식별되고 replay/conflict outcome이 span에 보인다.
- Given provider 429(모의 또는 실측), when 질문 1건, then `provider.requests{class=rate_limited}` 카운터가 증가하고 UI는 기존과 동일한 재시도 가능 오류를 낸다.
- Given endpoint unset, when 전체 게이트, then 계측은 no-op이고 등록 suite가 통과한다.

## Implementation Notes

- 명령: 각 `handle_*`는 얇은 래퍼(command_type 산출 → `observe::command`)가 되고 본문은 `handle_*_inner`(replay 여부 bool 반환)로 이동. outcome = ok|replay|conflict|not_found|unavailable|invalid. principal_id는 span에도 넣지 않음.
- provider span에서 `purpose`는 제외 — `ai_session.rs:181`에서 topic purpose(사용자 본문)가 들어올 수 있음. 메트릭 라벨은 class+model.
- SSE: `reserve` → `reserve_within(deadline)` 분리(테스트용), `Backpressure{Timeout,Closed}`; `sse.connections`는 UpDownCounter(활성 연결 수). `otel::SERVICE_NAME`을 `pub(crate)`로.
- PG: `commit` span 필드 streams/events/conflict(버전 불일치 시 true). `acquire_command_guard`는 command_type·topic_id(scope_marker).
- `--features turso` clippy와 `ledger_codec.rs`의 disallowed `serde_json::Value` 오류는 기존 상태(미변경 파일).

## Plan Change Log

## Review Triage Log

### Pass 1 (quick, 2026-10-25)

Verdicts: 0 high / 0 medium / 3 low / 0 false.

- low / patch — the `commit` span recorded `conflict` only on the expected-version mismatch; the content-insert 23505 path (`content_insert_error`) also returns `PortError::Conflict` without recording it. Fixed: the mapping now records `conflict=true` while the span is current.
- low / accepted-deviation — the acceptance criterion names the span chain `http.request → command → append`, but the service commit path goes through `CommitPort::commit` (`PgTopicStore::commit`, instrumented as `commit`); `append` exists only on the legacy `LedgerWriterPort` path. Verified in Tempo: traces show `http.request → command → acquire_command_guard/commit`. The instrumentation is correct; the AC's span name was a planning error. No code change (fixing it would edit the frozen block); this row is the AC's authoritative reading.
- low / patch — `dep:opentelemetry` was added to the unused `pg` and `turso` features; removed (only `llm` uses the crate), restoring the minimal diff.

## Design Notes

- 메트릭 의존성 그래프: server(SDK·OTLP, otel feature) ← global provider; application/adapters(API만) — provider 부재 시 no-op, 단위 테스트·CI 무영향.
- provider 등급은 상태코드·전송오류 종별만으로 결정(바디 파싱 없음 — 429+insufficient_quota 구분은 헤더/코드 불가 시 rate_limited로 통합).
- SSE 카운터 코드는 `#[cfg(feature = "otel")]`(server)로 게이트해 비-otel 빌드 컴파일 유지; span은 tracing만으로 상시.

## Verification

**Commands:**
- `cargo test -p ideapot-server` / `cargo test -p ideapot-application` / `cargo test -p ideapot-adapters --features pg,llm` — expected: 등급·reserve 단위 테스트 포함 통과
- `cargo clippy -p ideapot-server --all-targets --no-deps -- -D warnings`(±`--features otel`) — expected: clean
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — expected: 누출 없음

**Manual checks (orchestrator):**
- lgtm 기동 + native 서버로 KF-2 여정 1회(또는 등록 e2e 1spec) → Grafana에서 span 순서·명령 outcome·provider 등급 확인; provider 429는 실측 불가 시 모의 서버로
- 등록 compose e2e suite 20/20 (exporter off 회귀)
