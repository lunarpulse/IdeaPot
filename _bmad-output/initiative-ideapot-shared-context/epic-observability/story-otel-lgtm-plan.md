---
title: '10.1 OTel 트레이서: LGTM 스택과 최소 파이프라인'
type: 'feature'
ticket: 1
created: '2026-10-25'
status: built
baseline_revision: 'd3423bbec8bb8e2cdfcdf0028f1c34814956e3c9'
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

**Problem:** 관측 파이프라인이 없다 — 서버·어댑터의 tracing 이벤트 13곳과 span 1개가 subscriber 부재로 어디에도 기록되지 않고, provider 오류의 원인(429/quota 등)도 `ModelError::Unavailable`로 축소되어 사라진다(회고 2026-10-24 확인). 개발·디버깅·AI 검증이 근거 없이 진행된다.

**Approach:** `grafana/otel-lgtm:0.38.0` 스택을 devcontainer compose(MagicPot, 호스트 엔진 — Grafana는 호스트 :3000 공개)와 IdeaPot `observability` 프로필에 띄우고, 서버에 `otel` feature-gated tracing subscriber + OTLP exporter 초기화와 인증 우회 `/health`·`/metrics` 엔드포인트를 넣어, 하나의 요청이 trace(Tempo)·로그(Loki)·메트릭(Prometheus)으로 Grafana에 보이는 최소 경로를 완성한다.

## Boundaries & Constraints

**Always:** otel 의존성은 `crates/server`의 신규 `otel` feature 뒤에만 둔다(architecture D28; web/wasm 빌드는 dep 누출 없음). `OTEL_EXPORTER_OTLP_ENDPOINT`가 비거나 없으면 exporter를 전부 끈다(기본 off — 기존 실행·e2e 호환). `/health`·`/metrics`는 인증·Origin 레이어를 우회한다. 기존 tracing 호출·span(아래 Code Map 재고)은 수정하지 않는다. LGTM은 고정 태그 `0.38.0`. architecture Stack 표에 pin을 추가한다.

**Never:** tonic/gRPC 스택을 추가하지 않는다(http-proto + reqwest-blocking-client만). 제품 동작·포트 계약·e2e 기본 경로를 바꾸지 않는다. `reqwest-rustls`를 활성화하지 않는다(aws-lc/OpenSSL 라이선스). `app` 서비스의 `depends_on`에 lgtm을 두지 않는다(프로필 부수효과).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| Exporter off | `OTEL_EXPORTER_OTLP_ENDPOINT` unset/empty | 이전과 동일한 동작, stdout fmt 로그(RUST_LOG, 기본 info)만 | OTLP 에러 없음 |
| Exporter on | endpoint=`http://lgtm:4318` | trace·로그·메트릭이 LGTM에 유입 | endpoint 불능 시 exporter가 조용히 재시기, 서버는 계속 동작 |
| Health | 비인증 `GET /health` | 200 | - |
| Metrics | 비인증 `GET /metrics` | Prometheus 텍스트 | - |

</frozen-after-approval>

## Code Map

- `crates/server/src/main.rs` L47-68 — 초기화 삽입점: 환경 읽기(L52 `DATABASE_URL`) 직후, tokio runtime(L54-58) 진입 전후. `dioxus::serve`(L144-163)는 자체 런타임이므로 전역 초기화는 main에서 1회.
- `crates/server/src/lib.rs` L43-58 — `app_router_with_auth_state`: route 체인 → state → serve_dioxus → auth 레이어(L48-50 라우트는 인증 뒤에 옴) → Extension. `/health`·`/metrics`는 레이어 적용 후 merge하거나 `auth.rs` `authenticate_request`의 allowlist로 우회. 테스트용 `app_router_with_state`(L34-39)에도 추가.
- 기존 tracing 재고(수정 금지, 유입 확인용): `application/src/services/{artifact_handler:247,331; command_handler:124-273 6건; comment_handler:188; round_opening:121}.rs`, `adapters/src/pg/ledger.rs:115` `#[instrument] span "append"`·`:433`.
- `Cargo.toml` + `crates/server/Cargo.toml` — `[workspace.dependencies]` pin 세트(Design Notes)와 `otel = ["dep:…"]` feature.
- `docker-compose.yml` — app env에 `OTEL_EXPORTER_OTLP_ENDPOINT: ${OTEL_EXPORTER_OTLP_ENDPOINT:-}`; `volumes:`(L152) 앞에 `profiles: ["observability"]` lgtm 서비스(3000:3000, 4318). app→lgtm depends_on 금지.
- `/home/lunarpulse/dev_ws/.devcontainer/docker-compose.yml` — MagicPot 프로젝트(호스트 엔진). lgtm 서비스 추가(ports 3000:3000; devcontainer 안에서는 `http://lgtm:4318`). 이 파일은 비-git 작업공간이라 커밋 불가 — 파일 편집으로만 반영.
- `.env.example` — `OTEL_EXPORTER_OTLP_ENDPOINT` 키(주석: observability 프로필/native dev에서 설정).
- `architecture-…-shared-context.md` Stack 표(~L173-184) — otel pin 행 추가.
- `README.md` — 최소 관측 안내(실행법, Grafana URL; 상세 조회는 10.3).

## Tasks & Acceptance

**Execution:**
- [x] `Cargo.toml`, `crates/server/Cargo.toml` — pin 세트 추가 + `otel` feature(dep 전부)
- [x] `crates/server/src/otel.rs`(신규) — `init_observability()`: registry subscriber(fmt+env-filter+OTLP layer+tracing appender), meter provider(OTLP+prometheus reader), endpoint empty 조기 반환, main.rs L52 직후 호출
- [x] `crates/server/src/lib.rs` — `/health`·`/metrics` 비인증 라우트
- [x] `crates/server/tests/`(기존 패턴) — `/health`·`/metrics` 응답 테스트
- [x] `docker-compose.yml` — app env + observability 프로필 lgtm
- [x] `.devcontainer/docker-compose.yml`(MagicPot) — lgtm 서비스
- [x] `.env.example`, architecture Stack 표, `README.md` — 키·pin·최소 안내

**Acceptance Criteria:**
- Given endpoint unset, when 서버 기동·기존 gate 실행, then 이전과 동일하게 통과하고 exporter는 무동작한다.
- Given lgtm 기동+endpoint 설정, when 브라우저에서 로그인 요청 1건, then Tempo·Loki·Prometheus에 각 1건 이상이 호스트 Grafana(:3000)에서 조회된다.
- Given 비인증 `GET /health`·`GET /metrics`, then 200과 Prometheus 텍스트가 반환된다.

## Implementation Notes

- `otel` is in `ideapot-server` default features (`default = ["server", "otel"]`) so `cargo test -p ideapot-server` exercises `/metrics`; it stays a server-only feature (wasm web clippy clean, no otel in web tree). Without `otel`, `/health` remains and `/metrics` is absent.
- `/health`·`/metrics` are merged after the auth layer (`operational_routes()` in `lib.rs`); test covers both `app_router_with_state` and the production `app_router_with_auth_state` (lazy, never-connected pool).
- Endpoint empty → fmt subscriber (RUST_LOG, default info) + Prometheus-reader meter provider only; no OTLP exporter is built. Endpoint set → OTLP/HTTP span exporter, log bridge (exporter's own `opentelemetry`/`reqwest`/`hyper`/`h2` targets filtered out to avoid an export loop), periodic metric exporter, all reading `OTEL_EXPORTER_OTLP_ENDPOINT` and appending `/v1/<signal>`.
- Added `otel::observe_request` middleware on the production router (span `http.request` + one `request served` info event + `http.server.requests`/`http.server.request.duration` with method/status labels): required so a login request yields ≥1 trace/log/metric (existing spans don't fire on login). Uses `std::time::Instant` with a scoped `#[allow]` (shell telemetry, not domain).
- Installing our subscriber first makes dioxus' `initialize_default` logger yield (`has_been_set`).
- reqwest 0.13.5 enters with only the `blocking` feature (no rustls/TLS); no tonic in the tree. OTLP endpoint must therefore be plain `http://`.
- Repo-wide `cargo clippy --workspace ... -D warnings` fails on pre-existing `serde_json::Value` disallowed-type errors in `crates/adapters/src/ledger_codec.rs` (baseline d3423bb, untouched here); `cargo clippy -p ideapot-server --all-targets --no-deps -D warnings` is clean.

## Plan Change Log

## Review Triage Log

### Pass 1 (quick, 2026-10-25)

Verdicts: 0 high / 2 medium / 3 low / 0 false.

- low / patch — README claims `/metrics` is "always" served, but it exists only with the `otel` feature (`lib.rs` cfg-gates the route); default builds unaffected. Fix: qualify the README sentence.
- low / patch — `operational_routes.rs` test asserts bypass with cookie-less GETs, which never reach the auth layer's DB path (`auth.rs` only queries with a session cookie), so the bypass is not exercised. Fix: send a bogus session cookie — the lazy pool must not be consulted.
- medium / patch — malformed `OTEL_EXPORTER_OTLP_ENDPOINT` (typo, `https://` with the TLS-less client) panics at startup via `.expect`, bricking the server; the matrix requires quiet degradation. Fix: exporter-build failure falls back to the no-exporter path with one error log.
- high / patch — escalated from low after evidence: `default = ["server","otel"]` put the OTLP reqwest-blocking client (tokio net → mio) into every `dx bundle --platform web` build; the Docker demo/e2e image build failed at `dx bundle` with 35 mio `sys` errors (isolated project run 2026-10-25). Fix applied (round 2): `default = ["server"]` restored, `test-kit = ["server","otel"]`, Dockerfile builds the server with `--features otel`, tests cfg-gate `/metrics`, README wording updated. Image rebuild + registered e2e suite = the closing evidence.
- medium / patch — `observe_request` wraps the merged operational routes, so every `/metrics` scrape and `/health` probe emits a span, info log and counter increment — probe traffic floods Tempo/Loki/stdout and skews request metrics. Fix: skip `HEALTH_PATH`/`METRICS_PATH` in the middleware.

## Design Notes

Pin 세트(crates.io 2026-10-25 확인, 전부 Apache-2.0/MIT — 라이선스 게이트 신규 항목 없음):

| Crate | Version | Role |
|---|---|---|
| `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`, `opentelemetry-appender-tracing`, `opentelemetry-prometheus` | 0.33.1 | API·SDK·OTLP(http-proto, reqwest-blocking-client, trace+metrics+logs)·로그 appender·/metrics reader |
| `tracing-opentelemetry` | 0.34.0 | tracing→OTel span |
| `tracing-subscriber` | 0.3.23 (env-filter, fmt, registry) | 글로벌 subscriber |
| `prometheus` | 0.14.0 (no default) | Registry·TextEncoder |
| image | `grafana/otel-lgtm:0.38.0` | LGTM all-in-one (3000/4318) |

- blocking reqwest client는 OTLP 0.33의 권장 조합(자체 스레드 export) — reqwest 0.13이 0.12와 병존(deny `multiple-versions` = warn 감수).
- metrics는 OTLP로도 나가고, `/metrics`는 prometheus reader가 같은 SdkMeterProvider에서 서빙.

## Verification

**Commands:**
- `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` — expected: 기존과 동일 통과
- `cargo test -p ideapot-server` — expected: 신규 /health·/metrics 테스트 포함 통과
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` — expected: otel 누출 없음

**Manual checks (orchestrator가 implement 후 실행):**
- devcontainer compose에 lgtm 기동 → native 서버(endpoint=http://lgtm:4318) 가동 → 요청 1건 → 호스트 http://localhost:3000 Grafana에서 trace·로그·메트릭 확인
- IdeaPot `docker compose --profile observability up app lgtm` → 같은 확인
