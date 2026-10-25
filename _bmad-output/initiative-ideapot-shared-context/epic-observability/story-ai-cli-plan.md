---
title: '10.3 AI 에이전트 관측 인터페이스: 조회 CLI와 행동 검증'
type: 'feature'
ticket: 3
created: '2026-10-25'
status: built
baseline_revision: 'bf8b01b632c8ceeb5a5d70745a19d6581edf75f3'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 10.1–10.2가 데이터를 흘려보내지만 사람만 Grafana UI로 볼 수 있다 — AI 에이전트가 여정의 trace·로그·메트릭을 근거로 동작을 검증하려면 브라우저가 필요하다.

**Approach:** `cargo xtask observe` 조회 CLI와 README 관측 문서를 만든다. Grafana·Loki·Tempo 조회 API를 감싸 여정의 span 존재·순서와 오류 로그를 텍스트로 반환하고, `--verify` 모드는 예상 span 집합(http.request, command, sse.connection, acquire_command_guard)과 provider 오류 등급 메트릭 조회를 단정해 AI 에이전트의 행동 검증 입구가 된다.

## Boundaries & Constraints

**Always:** 읽기 전용 조회만(대시보드 생성·데이터 소스 변경 없음). 엔드포인트는 `GRAFANA_URL`(기본 `http://localhost:3000`), 인증 없음(LGTM 익명). 조회 구문은 검증된 형식만 쓴다(아래 Code Map). `--verify` 실패는 0이 아닌 exit code와 함께 어떤 단정이 빌졌는지 출력.

**Never:** 제품 코드(crates/{server,application,adapters,web}) 변경 없음. 새 runtime 의존성은 xtask에만. 개인 정보(본문·프롬프트)를 출력하지 않는다 — span 이름·라벨·로그 라인의 메타데이터만.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| 여정 span 조회 | `cargo xtask observe spans --service ideapot-server` | 최근 span 이름·빈도 목록(TraceQL) | 빈 결과면 "no spans"와 힌트 |
| 오류 로그 검색 | `observe logs --grep "backpressure"` | 매칭 로그 라인(시간 역순, 상한 50) | 빈 결과 안내 |
| 메트릭 조회 | `observe metrics --query commands_total` | 시계열 라벨·값 | 빈 시 안내 |
| 행동 검증 | `observe verify` | 예상 span 4종·provider 메트릭 단정, PASS/FAIL | FAIL 시 exit 1 + 빠진 항목 |
| Grafana 불능 | LGTM 미기동 | 한 줄 오류 + 기동 안내 | exit 1 |

</frozen-after-approval>

## Code Map

- `xtask/src/main.rs`(1855줄, 단일 파일 + `gates/`) — dispatch 패턴: `main()`의 `match args`(:14-21, `"verify"`/`"conformance"`)에 `"observe"` 추가, `cmd_observe()` 하위 명령 spans/logs/metrics/verify.
- 검증된 조회 형식(10.1–10.2 스모크에서 실증):
  - Grafana 헬스: `GET {GRAFANA_URL}/api/health` → 200.
  - 데이터소스 uid: `GET /api/datasources` → JSON 배열(name/type/uid; LGTM 기본 uid = `loki`,`prometheus`,`tempo`,`pyroscope`).
  - Tempo span 검색(프록시): `GET /api/datasources/proxy/uid/tempo/api/search?q={ .service.name = "ideapot-server" && name = "X" }&limit=N` — **주의: bare `name` 단독은 이 Tempo에서 구문 오류; `.service.name` 결합형만 동작(10.2 스모크 실증)**. 응답 `traces[].rootTraceName/traceID`.
  - Loki: `GET /api/datasources/proxy/uid/loki/loki/api/v1/query_range?query={service_name="ideapot-server"} |= "…"&limit=N` — `data.result[].values[][1]`이 로그 라인.
  - Prometheus: `GET /api/datasources/proxy/uid/prometheus/api/v1/query?query=Q` — `data.result[].metric/.value`.
- `xtask/Cargo.toml` — `reqwest`(0.12, `blocking`,`json`, TLS 없이도 동작해야 하므로 default-features=false + `blocking`,`json`)·`serde_json`(이미 있으면 재사용; conformance가 JSON을 다루는지 확인) 추가. 실패 시 오류는 anyhow/기존 xtask 오류 스타일.
- `README.md` 관측 섹션(10.1이 추가) 확장 — `xtask observe` 사용법, AI 에이전트 워크플로(여정 실행 → observe verify), 예상 출력.

## Tasks & Acceptance

**Execution:**
- [x] `xtask/Cargo.toml` — 조회용 의존성
- [x] `xtask/src/main.rs` — `"observe"` dispatch + `cmd_observe`(spans/logs/metrics/verify; Grafana 헬스·uid 확인 선행)
- [x] 단위 테스트 — 인자 파싱·출력 포맷(가능 범위; HTTP는 수동)
- [x] `README.md` — 관측 섹션 확장

**Acceptance Criteria:**
- Given lgtm+서버 가동·여정 1회, when `cargo xtask observe verify`, then 예상 span·메트릭 단정이 PASS로 끝난다.
- Given LGTM 미기동, when `cargo xtask observe spans`, then 한 줄 안내와 exit 1.
- Given observability 미변경 트리, when 등록 suite, then 20/20 통과(회귀 없음).

## Implementation Notes

- `cmd_observe` lives in `xtask/src/observe.rs` (module wired from `main.rs`) to keep main.rs from growing; provider metric asserted as `provider_requests_total` (from adapters `provider.requests` counter).

## Plan Change Log

## Review Triage Log

### Pass 1 (quick, 2026-10-25)

Verdicts: 0 high / 0 medium / 8 low / 0 false.

- low / patch — Intent promises span order; verify checked existence only. Fixed: cross-spanset chain query `{ .service.name = S && name = "http.request" } && { name = "command" }` asserts co-trace containment (order implied by span parenting; no timestamp comparison — noted in code).
- low / patch — `spans` listed root names only; matrix promises span names and counts. Fixed: nested-span counts for the four expected spans appended after the root summary.
- low / patch — provider metric silent by default vs the frozen matrix. Fixed: explicit `SKIP provider_requests_total (--with-provider)` line; flag keeps real assertion (non-AI journeys must not fail by default).
- low / patch — metric checks ignored `--service` and the summary was misleading. Fixed: `verify PASS|FAIL service-spans=X metrics=global` + comment (the `service` label is the command's application service, not the server; metrics cannot be service-scoped).
- low / patch — no time window; stale spans could PASS. Fixed: `--since-seconds` (default 900) window on verify's Tempo searches, `start` and `end` always sent together (live catch: Tempo 400 on start-alone).
- low / patch — unescaped service/span-name interpolation into TraceQL/LogQL. Fixed: shared escaping of `\` and `"`.
- low / patch — datasources/missing-datasource errors lacked the start hint and could be multi-line. Fixed: uniform one-line errors, bodies trimmed.
- low / patch — Loki's 1-hour default lookback undocumented. Fixed: README + empty-result message mention the window.

## Design Notes

- CLI 출력은 사람·에이전트 공용: 한 줄 한 항목, `key=value` 라벨, 종료 요약.
- `observe verify`의 예상 집합은 10.2 계측 그대로: span `http.request`,`command`,`sse.connection`,`acquire_command_guard` + 메트릭 `commands_total`(provider 등급은 여정에서 AI 호출이 없으면 비어도 PASS — `--with-provider` 플래그로만 단정).

## Verification

**Commands:**
- `cargo build -p xtask` / `cargo test -p xtask` — expected: 통과
- `cargo clippy -p xtask --all-targets --no-deps -- -D warnings` — expected: clean
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — expected: 누출 없음

**Manual checks (orchestrator):**
- lgtm + otel 서버 + 여정 1spec 실행 → `cargo xtask observe verify` PASS; LGTM 정지 상태에서 spans → exit 1 안내
- 등록 compose e2e 20/20 (회귀)
