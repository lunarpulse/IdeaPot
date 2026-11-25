---
title: 'e2e 15초 타임아웃 플레이크 원인 조사와 수정'
type: 'bugfix'
ticket: '13'
created: '2026-11-24'
status: done
baseline_revision: 'cd83ccb379'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance-retrospective.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-overview-decision-usability-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/CONVENTIONS.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `7b79782`(브랜치 `feat/epic3-inputs-and-change`, 12.25 닫힘)에서 `rg`·읽기로 확인한 이름과 줄이다. 줄 번호는 길잡이이고 찾을 때는 이름으로 찾는다. **"plan-only"**는 이 엔트리가 새로 만드는 이름이다. **[INFERENCE]**는 코드로 뒷받침되지만 실행으로 확인하지 않은 추론이다. 이 엔트리는 **조사 엔트리**다: 결과가 시험 쪽 수정일지, 제품 성능 수정일지, 환경 규칙일지 미리 정하지 않고 A(증거) → B(분류) 뒤 결정 지점 DP1에서 오케스트레이터가 사용자와 C(수정)를 정한다. 근거: tickets.toml 엔트리 13(커밋 `0561860cb7`, `after = [1]` — 13.1은 `done`; 13.8 hosted CI와 13.10 sweep이 이 엔트리를 기다림), deferred-work(DW) :672(12.24 Turso `live-updates:27` 원인), :716(12.26 후보 (k)), :724(12.25 "알려진 제한: 홈 읽기 지연"), 에픽 12 회고(RETRO) RF-10·A5(:144-145, :217, :277), 12.25 계획 Gate fix :715(측정)와 그 저장소 밖 산출물 `/tmp/ideapot-125-measure/`(`repeat.sh`, `drive.sh`, `measure.spec.ts`, `repeat-app.log` — 앱 요청 로그의 `request served … duration_s=` 줄), 그리고 이전 계획의 Auto Run Result. `tickets.py find 13.13`의 `plan` 값은 `story-e2e-15-plan.md`이지만 오케스트레이터 지시대로 이 파일 이름을 쓰고 frontmatter `ticket: '13'`으로 엔트리에 붙는다(Plan Change Log). 같은 폴더의 `story-untitled-plan.md`(엔트리 1)와는 상관없다. 계획 작성 중 빌드·시험·docker·e2e는 돌리지 않았다.

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 전체 compose e2e마다 몇 개의 시험이 15초(일부는 60초) 시간 초과로 실패하고 단독 재실행에서는 통과해 담당이 없었다. `invariant-impact`(PG `page.goto` 15 s, 회고 RF-10: Auto Run Result 19곳 중 14곳), `work-mode:41/94/172/231/303`, `expert-request:254`, `workbench-forms:65`, Turso `attention-surfaces:228`(첫 실행만), 12.25 게이트의 새 `overview-decision-usability:221`(PG 전체 실행 199번째, `attentionRead` 60 s)이 목록이다. 12.12가 만든 CI compose job(`e2e-compose`)은 재시도 없이 돌므로(DW :615) 이 플레이크는 13.8 hosted CI를 그대로 깨뜨린다. 12.25 측정은 한 가설을 줬다: 홈 attention 읽기가 보는 사람의 사안 수에 따라 초선형으로 늘고(tracer_consultant 약 20개 0.24 s → 150개 12.65 s), 홈 방문마다 두 번 돌며, 전체 실행에서는 같은 tracer persona가 앞선 스펙들의 사안을 쌓는다. 아직 이것이 15초 플레이크의 원인인지는 검증되지 않았다.

**Approach:** (A) 저장소를 바꾸지 않는 측정으로 백엔드마다 전체 실행 두 번 이상의 증거(시험별 시간·실행 순서, 시각이 붙은 출력, 앱 요청별 서버 시간, PG 잠금 대기·느린 문장 로그, persona별 사안 수, 호스트 부하)와 표적 실험(무거운 persona 재현, 결정 영역 `goto` 비용, 문서 적재당 읽기 수)을 모은다. (B) 목록의 각 시험을 시험 쪽 경쟁 / 제품 지연 / 환경·부하 / 콜드 스타트 / 공용 fixture로 증거와 함께 분류한다. **DP1**에서 오케스트레이터가 B 표를 보고 사용자 결정 S4·S5대로 C를 고른다(새 질문 없음). (C) 시험 쪽 경쟁은 같은 강도로 고치고, 제품 수정은 S4가 허락한 이중 첫 읽기 제거만 이 엔트리에서 하며 그 밖은 새 엔트리로 넘긴다(S5). (D) 같은 트리에서 PG·Turso 전체 e2e 연속 두 번 전부 통과(목록 스펙 시간 초과 0)와, 고친 시험마다 경쟁을 되살리면 실패하는 가드와 `--repeat-each 10` 입증으로 닫는다. 15초 한도를 늘리거나 단언을 약하게 하거나 재시도를 켜지 않는다.

## Boundaries & Constraints

**Always:**

- **증거 먼저.** C의 어떤 수정도 B 표의 그 행 증거와 DP1 결정 없이 시작하지 않는다. 시간 초과 한 건의 분류는 같은 백엔드에서 그 스펙을 **한 번** 단독 narrow로 재실행해 정한다(통과 = 부하·순서 의존, 실패 = 결함) — 12.24·12.25 계획 규칙 그대로.
- **경계.** A·B는 저장소 밖(`/tmp/ideapot-1313/`)과 이 계획의 Implementation Notes만 쓴다. C1(시험 쪽)은 `e2e/support.ts`의 `attentionRead`(`:2629-2639`)와 트레이스·실행이 시험 쪽으로 보인 항목의 스펙·helper만. C2(제품)는 결정 D1대로 `crates/web/src/attention.rs`(`use_home_attention`)와 그 시험, 회귀 e2e(E)만 — 다른 live 읽기 hook·`live_updates.rs`의 공용 동작·server·application·adapters는 바꾸지 않는다(D2, B10). 문서는 README·deferred-work·(필요할 때만) CONVENTIONS.
- **같은 강도.** 시험 쪽 수정은 기다리는 조건을 바르게 할 뿐 단언을 줄이지 않는다: 대기 등록은 그 응답을 일으키는 행동 **앞**, 고정 지연 + 한 번만 거는 `route`의 경쟁 금지(DW :672), 구조 선택자는 `support.ts` helper만(`check:helpers` R-규칙), Playwright로는 흘려 보낸 fetch 본문을 읽지 못하므로 AI 질문은 `askSession`/`askDirectly`로(14.1 B3).
- **결과·판정 불변.** 제품 수정은 읽기 횟수·순서·대기만 바꾸고 화면이 보이는 값, AD-8 판정, AD-13(재연결 때 권한·버전부터 다시 확인)과 AD-15(알림 cursor, 재전송) 의미를 바꾸지 않는다. 연결 직후 `Resync` 뒤 화면에 적용되는 읽기는 그 `Resync` cursor 이상을 반영해야 한다.
- **conformance.** adapter·application을 바꾸면(S4가 허락할 때만) memory·PG·Turso conformance transcript가 같아야 한다.
- **실행 규칙.** cargo는 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`로만, 한 checkout에 cargo·e2e·compose 실행은 한 번에 하나, e2e narrow는 `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<스펙 하나>"`(인자 문자열 안에 스펙 **하나**와 그 플래그 — 12.25 `repeat.sh`가 `"<spec> --repeat-each N"`을 썼다), 전체는 `/tmp/ideapot-32-gates.sh`와 `STAGES`, 짧은 마감 없음(전체 e2e PG 약 55분, Turso 약 30분). PG ignored·conformance 단계의 DB는 `ideapot-32-pg186`. 측정·검증 실행 중 호스트에서 다른 docker build·cargo를 돌리지 않는다(work-mode:41 선례, 12.13 refactor-sweep 계획 :173). 끝에 저장소 루트에 `target`이 없다.
- **배치 순서.** A0 → A1(PG ×2) → A1b(계측 PG ×1) → B(완료) → **DP1(결정 D1·D2)** → C1 → C2 → C-M(PG 전체 1회 재측정) → D. A2·A3은 결정으로 건너뜀. 한 배치가 끝나야 다음으로 간다.

**Never:** `playwright.config.ts`의 `expect` 15 s·`timeout` 90 s, helper의 `signIn` 기본 15 s(`support.ts:420`)·`attentionRead` 60 s(`support.ts:2629`)·스펙의 `setTimeout` 값 올리기; Playwright `retries`, 격리(quarantine) 표식, `test.fixme`/`skip`으로 목록 스펙 빼기(S8); 단언 삭제·부분 일치로 풀기; 고정 `waitForTimeout`; 시험 순서 바꾸기·persona 분리·sign-in 뒤 대기 추가처럼 제품 지연을 피해 가는 시험 변경(S5); 사안별 읽기 병렬화(S4); 새 마이그레이션·`events` 인덱스·스키마·wire·이벤트·`#[server]` 서명·golden `.hex` 변경(B1); PG 읽기 barrier·pool 크기·adapter·application 질의 변경(S4·S5: 새 엔트리 몫); 경험 보고서의 "느린 읽기" 절(S7); `serde_json::Value`; 새 `#[allow(...)]`; 사용자 문장 추가(필요하면 카탈로그 경유 + B6); `tickets.toml`·epic Notes·EXPERIENCE 수정(오케스트레이터 몫); 측정 도구를 저장소에 커밋(S2).

## 사용자 결정(2026-11-24, 계획 STOP S1–S8, 모두 권장 기본값)

- **S1 범위.** 13.13 = A(PG·Turso 각 전체 2회 + 표적 실험) + B(분류) 항상, 시험 쪽 수정은 모두 이 엔트리, 제품 수정은 S4가 허락한 것만, 나머지(P2–P6, 보고 전용 예산)는 새 엔트리 후보로 deferred-work에. 실행 순서: 13.13을 끝까지(A → D) 수행하고 14.2는 그 뒤.
- **S2 증거 위치.** 저장소 밖만 — `/tmp/ideapot-1313/`의 실행 래퍼, PG 로깅 override(`log_lock_waits`·느린 문장), 호스트 부하 표본기, 분석기와 앱의 기존 `request served … duration_s` 로그. 저장소에 계측을 커밋하지 않는다.
- **S3 실행·통과·중단.** A: 백엔드마다 전체 2회(증거가 모자라면 1회 더). D: 같은 트리에서 백엔드마다 연속 2회, 각 실행이 전부 통과(목록 밖 실패도 분류해 고치거나 기록하고 그 실행은 세지 않음); 코드가 바뀌면 횟수를 처음부터; D 시도가 두 번 깨지면 멈춤(B8).
- **S4 제품 수정.** P1(이중 첫 읽기 제거)만, `crates/web` 안, 방식은 Design Notes P1 (a)(라이브 연결의 첫 프레임 뒤 그 cursor를 최소로 한 번 읽음; 연결 실패면 지금처럼 최소 없이 읽음). 범위는 홈 읽기(`use_home_attention`); A3(iii)가 사안 화면도 문서 적재당 두 번 읽음을 보이면 같은 방식을 `use_minimum`을 쓰는 모든 live 읽기로 넓히고 CONVENTIONS "App shell" 문장을 고친다. 사안별 읽기 병렬화(P2)는 하지 않는다.
- **S5 남는 PG 시간 초과(DP2).** P1과 시험 쪽 수정 뒤에도 무거운 persona 재현이나 D에서 PG 시간 초과가 남으면, 오케스트레이터가 제품 성능 새 엔트리(증거가 가리키는 P3/P4, 필요하면 P5·P6)를 만들고 13.13의 D와 13.8은 그 엔트리 뒤로 간다. persona 분리·13.13 안의 P3/P4는 하지 않는다.
- **S6 입증.** 시험 쪽 수정마다 가드 G-T(되돌림 + 강제 경쟁 → 실패) + 고친 시험(`<spec>:<line>`)을 실패했던 백엔드마다 `--repeat-each 10`. 제품 수정은 G-P1 + 무거운 persona 재현의 전후 수치 + 그 재현에서 목록 스펙 3회 연속 통과.
- **S7 느린 읽기 예산.** 지금 경험 보고서에 넣지 않는다 — 후보로 deferred-work에만 적는다.
- **S8 격리·재시도.** 쓰지 않는다(격리 표식·`retries`·`fixme`/`skip` 없음).
- **결정 D1(2026-11-24, 증거 뒤 DP1) — 제품 수정 = 홈 목록 읽기만.** `use_home_attention`(`crates/web/src/attention.rs:994-1022`)을 single-flight + trailing 1로: 한 페이지에서 홈 읽기 요청은 동시에 하나를 넘지 않고, 읽기 중 온 live 변경·`revision`·`Read again`은 진행 중인 읽기를 버리지 않고 "다시 읽기 필요"(가장 새 최소 cursor)로 합쳐져 그 읽기가 끝난 뒤 한 번만 다시 읽는다; 이중 첫 읽기는 없앤다. 회귀 e2e 단언(페이지당 동시에 걸려 있는 `read_attention_reflected` POST 최대 1, 그 상태에서 `goto`·로그아웃이 막히지 않음)과 가드를 둔다. 다른 live 읽기 hook(`home.rs:151-161` 사안 목록, `expert_records.rs:770/1011`, 사안 프레임 읽기 등 `use_resource`·`use_minimum` 기반)은 후보로 기록만 한다. 이로써 S4의 "사안 화면도 두 번 읽으면 모든 live 읽기로 넓힘"은 적용하지 않는다.
- **결정 D2(2026-11-24) — 서버 쪽 홈 읽기 비용은 13.13에서 건드리지 않는다.** 사안별 순차 스냅샷, PG 전역 배타 advisory lock, pool 5(Design Notes P2–P6)는 제품 성능 새 엔트리 후보다. D1 뒤에도 PG 시간 초과가 남으면 S5대로 그 엔트리가 13.13의 최종 확인(D)과 13.8을 막는다.
- **결정(2026-11-24) — A2(Turso ×2)와 A3(표적 실험)은 건너뜀.** A1b 트레이스가 메커니즘을 줬다; Turso는 D의 연속 전체 통과 두 번으로 확인하고, PG는 수정 뒤 C-M에서 다시 잰다.

## I/O & Edge-Case Matrix

분류 규칙이다(B 배치가 시험마다 한 행을 고른다).

| 상황 | 증거 | 분류 | 처리 |
|---|---|---|---|
| 단독 1회 재실행도 실패 | narrow 로그 | 결함(시험 또는 제품) | 원인 수정, 없으면 B3 |
| 단독 통과, 실패 시각에 그 시험의 요청(문서·자산·`read_*`)이 PG 잠금 대기·느린 문장·긴 `duration_s`와 겹치고, 실행 위치가 늦거나 persona 사안이 많고, 같은 시험이 Turso 전체 실행에서 통과 | 시각 붙은 출력 + 앱 로그 + PG 로그 + 사안 수 | 제품 지연(H1/H2) | DP1 → C2(S4) 또는 새 엔트리(S5) |
| 단독 통과, 시험 코드에 고정 지연·한 번만 거는 `route`·행동 뒤 대기 등록·기록기 사각(예: `recordAnnouncements`)이 있고 강제로 그 순서를 만들면 실패 | 코드 + 강제 재현 로그 | 시험 쪽 경쟁(H3) | C1, 가드 G-T |
| 단독 통과, 실패 시각 호스트 부하 높음 또는 다른 docker·cargo 동작, 서버 쪽 지연 없음 | loadavg 표본 + `ps` | 환경·부하(H4) | B2(운영 규칙만, 코드 없음) |
| 실행 첫 몇 시험·스택 시작 직후에만 | 순번 + 앱 시작 시각 | 콜드 스타트(H5) | 기록, 필요하면 C1(준비 대기) |
| 앞선 시험이 바꾼 공용 persona 상태(질문 한도·알림 설정·공유 기본값)에 기대 | 코드 + 순번 | 공용 fixture 경합(H6) | C1(그 시험이 필요한 상태를 스스로 세움) |
| 위 어느 것도 증거가 모자람 | — | 미규명 | S3의 추가 전체 실행 1회, 그래도 없으면 B3 |
| 목록 밖 새 시간 초과 | 같은 증거 | 같은 규칙 | 같은 표에 행을 더함(B5) |

</frozen-after-approval>

## Code Map

**근본 가설의 코드 근거(확인(HEAD), 모두 다시 읽음).**

| 사실 | 근거(파일:줄) | 판정 |
|---|---|---|
| 15 s의 출처 | `e2e/playwright.config.ts:13-16`(`timeout: 90_000`, `expect: { timeout: 15_000 }`, `fullyParallel: false`, `workers: 1`); `support.ts:419-424` `signIn`이 `page.setDefaultTimeout(15_000)` — 그래서 `page.goto`·`waitForURL`·행동도 15 s; `invariant-impact.spec.ts:19` `expect.configure({ timeout: 15_000 })` | 확인 |
| 모든 sign-in은 홈을 연다 | `support.ts:411-417` `submitLogin` → `waitForURL("**/")` → `homeReady`(`:232-234`, `waitHydrated: false`면 건너뛰지만 홈 문서와 그 읽기는 이미 시작됨) | 확인 |
| 목록 시험이 공용 persona를 씀 | `invariant-impact.spec.ts:16`(`tracer_owner`·`tracer_observer`), `work-mode.spec.ts:24-26`(셋), `expert-request.spec.ts:10`(셋), `workbench-forms.spec.ts:33,42`(`tracer_owner`) | 확인 |
| 홈 읽기 = 보는 사람의 모든 사안을 차례로 | `crates/application/src/services/attention/mod.rs:268` `read_reflected`, 목록 `:283`(`list_topics`), 사안마다 `:295` → `read_topic` `:370`(충돌이면 최대 `TOPIC_READ_ATTEMPTS = 4`, `:60`) → `read_topic_once` `:403`: 전체 스냅샷 `:414`(`member_snapshot` `:386`), 세션 사실 `:519`, 마지막 권한 재확인 `:551`(`topic_access_snapshot`) | 확인 |
| PG 읽기는 전역 **배타** barrier 아래 | `crates/adapters/src/pg/topic_store.rs:1624` `begin_topic_projection_read`가 `pg_advisory_xact_lock(LEDGER_NS, LEDGER_BARRIER)`(`:1633`, 공유판 `_shared`는 저장소 어디에도 없음)를 트랜잭션 끝까지 쥔다; commit도 같은 잠금(`:435`, `:450`). 이 함수를 쓰는 읽기 8곳: `list_topics :1764`, `workbench_snapshot :1863-1879`, `topic_access_snapshot :1807`, `topic_access_snapshots :1833`, `notification_policy_snapshot :1955`(SSE 인가), `session_content :914`, `topic_content :1107`, `expert_exchanges_for :1219` | 확인 — 홈 읽기 하나가 사안당 barrier 트랜잭션 둘 이상 |
| PG 앱 pool은 5개이고 모든 요청이 쓴다 | `crates/server/src/main.rs:184-186` `max_connections(5)`; `compose_pg`(`:73-`)가 같은 pool을 ledger·topic store·계정·세션에 나눔; `crates/server/src/auth.rs:122-127` 모든 요청(문서·자산·API)이 쿠키로 `sessions.resolve`, 실패(`Err`)는 로그인 안 됨으로 처리; HTML 문서는 `accounts.handle`(`:166`)도 | 확인. barrier를 기다리는 트랜잭션은 pool 연결을 쥔 채 기다리므로 홈 읽기·SSE 인가가 쌓이면 문서·자산 요청의 세션 확인이 pool을 기다려 `page.goto`가 늦어진다 **[INFERENCE — A1이 PG 잠금 대기 로그로 확인]** |
| Turso 읽기는 barrier를 잡지 않음 | `crates/adapters/src/turso/topic_store.rs:889-896` `workbench_snapshot`: `catch_up_topic_projections`(`:71`, barrier는 따라잡을 것이 있을 때만) 뒤 `Deferred` 읽기 트랜잭션 | 확인 — 같은 시드·같은 persona 크기에서 PG만 느린 이유 후보 |
| 홈 방문마다 읽기 두 번 | `crates/web/src/attention.rs:994-1011` `use_home_attention`(`use_minimum(None, ATTENTION_KINDS)` `:997`, `minimum`이 있으면 300 ms 대기 `:1006`); `crates/web/src/live_updates.rs:18-32` `LiveState::minimum`이 `Resync`·`AccessRecheck`·`Unknown`을 모든 읽기에 적용(`:23`), `use_minimum` `:52-`; 서버 SSE는 연결마다 첫 프레임으로 `Resync`(머리 cursor)를 보냄(`crates/server/src/sse/mod.rs:271-274`, `:303`) | 확인 — 첫 읽기(최소 없음)가 끝나기 전 `Resync`가 와서 다시 시작하고, 서버는 버려진 첫 읽기도 끝낸다(12.25 측정 (a)(b)) |
| 같은 이중 읽기가 사안 화면에도 | `use_minimum`을 쓰는 모든 live 읽기가 같은 규칙(CONVENTIONS :256-262 "reset … each of them reads again once") | **[INFERENCE — A3(iii)가 문서 적재당 `read_*` 요청 수로 확인]** |
| 클라이언트는 cursor를 비교할 수 없음 | `crates/adapters/src/cursor.rs:1-2` "CURSOR_KEY AEAD format" — 불투명 토큰 | 확인 — 이중 읽기 제거는 "끝난 읽기가 Resync 이상인지 클라이언트가 비교"로는 못 하고 읽기 시작 시점·서버 판정으로 해야 함(Design Notes) |
| 12.25가 잰 SQL 비용은 작다 | 12.25 계획 :715 (c): `workbench_snapshot` 질의 EXPLAIN 1.6천 건 0.67 ms, 10만 건 더해 31 ms; 반면 사안당 서버 시간은 150개에서 약 84 ms | 확인(보고 수치) — `events` 인덱스는 지금 크기에서 주된 비용이 아닐 가능성이 크다 |
| 실행 순서는 파일 이름순 | `--list`·Playwright 기본 [INFERENCE]: `^test(` 수로 센 파일 이름순 누적 위치가 `overview-decision-usability`(약 192–196)와 12.25가 본 "199번째"와 맞음; 같은 셈으로 `expert-request` 약 133–135, `invariant-impact` 약 172, `work-mode` 약 249–253, `workbench-forms` 약 254–257(전체 마지막 무리) | A0가 `--list` 순서로 확정 |

**목록 시험(확인(HEAD) 위치와 지난 증거).**

| 시험 | HEAD 위치 | 지난 증거 | 첫 가설 |
|---|---|---|---|
| invariant-impact | `invariant-impact.spec.ts:34`(12.25 전 `:33`), `open()` `:221-231`이 먼저 `openDecision`(`support.ts:453-456`) | PG `page.goto` 15 s, 19곳 중 14곳(RETRO RF-10 :144-145); 같은 게이트 Turso 통과(12.13 refactor-sweep 계획 :182-185 B) | H1/H2 |
| work-mode ×5 | `work-mode.spec.ts:41,94,172,231,303` | :41 `signOut`(`support.ts:254-259`) 뒤 `waitForURL` 15 s, 그때 호스트에서 docker build 동작, 16.7 s(refactor-sweep :173); :94–:303은 티켓 본문의 목록뿐(로그 없음) | H1(마지막 무리) 또는 H4 |
| expert-request | `expert-request.spec.ts:254`(질문 한도·`admin session-limit`) | 12.22 U1(고친 회귀); 14.1 narrow PG 1차 `sendExpertRequest`의 `toBeInViewport` 비율 0(착지 요소는 포커스), 단독 통과(progress-tracer 계획 :364) | H3 또는 H6 |
| workbench-forms | `workbench-forms.spec.ts:65` | 티켓 본문의 목록뿐(로그 없음) | H1(마지막 무리) |
| attention-surfaces(Turso) | 시험 `:195`, 실패 단언 `:228`(`announced` poll), 기록기 `:84` `addInitScript(recordAnnouncements)` | Turso K4 첫 실행 1 failed, 단독 3/3, 기준선과 같은 줄(12.25 계획 :644, DW :716 (k)); 기록기는 처음 본 요소의 글을 알림으로 치지 않음(`support.ts:2663-2680`) | H3 |
| overview-decision-usability | `overview-decision-usability.spec.ts:221`, `attentionRead` `support.ts:2629-2639`(`goto` 전 등록) | PG 전체 199번째 60 s 초과, 단독 5.2 s, Turso 전체 11.3 s(DW :724, 12.25 계획 :715); 시험 쪽 경쟁 아님 확인됨 | H1/H2 |
| (참고) live-updates | `live-updates.spec.ts:27`, 고침 `:84-86` | 12.24에서 시험 쪽 경쟁으로 고침(DW :672) | 기준 사례 |

목록 밖 알려진 플레이크(RETRO RF-10 :145): `epic-facilitation-depth:394`, Turso `answer-reuse:117/192`, `connector-failures:84/86`, Turso `client-relay-acceptance:288`, `client-relay-result-review:325`. A에서 나오면 같은 규칙으로 분류한다(B5).

**바꿀 수 있는 곳(DP1 뒤, 결정에 따라).**

- C1: `e2e/support.ts` `attentionRead` `:2629-2639`(술어 안에서 이미 읽은 본문을 쓰지 않고 내비게이션 뒤 `:2636` `response.text()`를 다시 부름); 그 밖은 트레이스가 시험 쪽으로 보인 항목의 스펙·helper만(예: Turso `attention-surfaces:228`이 D에서 다시 나오면 `recordAnnouncements` `:2668-2680`).
- C2(D1): `crates/web/src/attention.rs` `use_home_attention` `:994-1022`와 그 `#[cfg(test)]` 시험만(필요하면 같은 파일의 작은 비공개 도우미); `live_updates.rs`의 `read_reflected`·`use_minimum`은 그대로 부른다. 회귀 e2e는 E가 `attention-list.spec.ts`에 새 시험 하나(또는 새 스펙 — 그러면 `testMatch` 맨 앞·README 등록).
- 문서: `README.md` e2e 단락(`:1314-1321`, 수치 `265 tests in 85 spec files` — 새 시험으로 바뀜), `deferred-work.md` 끝, CONVENTIONS "App shell" `:256-262` 근처(홈 목록 읽기 한 문장 — Design Notes "문서").

## Tasks & Acceptance

**Execution:** (소유 = 그 배치의 파일만; 한 checkout에 cargo·compose 하나; 배치 중 다른 배치 파일을 건드리지 않음. 역할: 측정·분석 M, e2e 작업자 E, 제품 빌더 W, 문서 D, 검증 V(메인), 리뷰 R — R은 구현자와 다른 모델(13.6 선례: 구현 sonnet-5.5, 리뷰 gpt-6.1-sol edge·gpt-6.1-terra 감사; 실제 배정은 오케스트레이터))

- [x] **A0 도구 준비** (소유: M — `/tmp/ideapot-1313/`만) -- `run-full.sh`, `sampler.sh`, `pg-measure.yml`, `analyze.mjs`, `order.txt`, `list-raw.txt`, `pgact.sh`; smoke `smoke-pg/table.md`. 실행 순서 = 파일 이름순 확정(Implementation Notes).
- [x] **A1 PG 전체 ×2** (소유: M) -- `a1-pg/`, `a2-pg/`, 단독 재실행 `standalone/`. 결과 `/tmp/ideapot-1313/A1-results.md`, `A1-followup.md`.
- [x] **A1b 계측 PG 전체 ×1** (소유: M, 계획 밖 추가 — 오케스트레이터 지시) -- Playwright `--trace retain-on-failure`(출력 저장소 밖), `pg_stat_activity` 질의문 표본 `pgq.sh`, 앱 소켓 표본 `tcpq.sh`, 트레이스 분석 `trace-net.mjs`; `a3-pg/`(트레이스 `a3-pg/pw-out/`). 결과 `A3-instrumented.md`.
- [-] **A2 Turso 전체 ×2** -- 결정으로 건너뜀(사용자 결정 2026-11-24): Turso는 D에서 확인.
- [-] **A3 표적 실험** -- 결정으로 건너뜀(같은 결정): A1b가 메커니즘을 줬고, 수정 뒤 PG 재측정은 C-M.
- [x] **B 분류와 DP1** (소유: M; 오케스트레이터 확인) -- 분류표와 가설 최종 판정은 Implementation Notes. DP1 = 결정 D1·D2.
- [x] **C1 시험 쪽 수정** (소유: E — `e2e/support.ts`(`attentionRead`), 그리고 트레이스·D가 시험 쪽으로 보인 항목의 스펙·helper만) -- (1) `client-relay-attention:84`(#60)의 경쟁: `attentionRead`가 `waitForResponse` 술어에서 본문을 한 번 읽어(`candidate.text()` → 파싱) 그 텍스트를 돌려주고, 술어가 받아들인 뒤 `response.text()`를 다시 부르지 않는다 — 고정 지연 없음, 같은 술어(범위·ok·`ready`·`accept`)·같은 반환 모양 `{ list, text, request }`; (2) 그 밖에 트레이스·C-M·D가 보인 시험 쪽 항목은 같은 규칙(같은 강도, 대기 등록은 행동 앞, `support.ts` helper만). 고칠 때마다 가드 G-T. (끝: Implementation Notes "C1 시험 쪽 수정 / 회귀 e2e" — 같은 꼴의 helper 전부와 Turso `experience-tracer:154`도.)
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`·`report:self-test` 통과; 바꾼 파일 `tsc --noEmit` 0; G-T(#60: 술어가 받아들인 직후 페이지를 다른 주소로 옮기는 가드 전용 순서 → 수정 전 helper에서 `No resource with given identifier` 실패, 수정 뒤 통과) 관찰·복원 sha256; `client-relay-attention.spec.ts:84 --repeat-each 10` PG 통과(S6: 실패한 백엔드).
- [x] **C2 제품 수정 — 홈 읽기 single-flight + trailing 1(D1)** (소유: W — `crates/web/src/attention.rs`와 그 시험; 회귀 e2e는 E — `e2e/attention-list.spec.ts`(새 시험 하나)와 필요한 `support.ts` helper) -- Design Notes "P1 = D1". 시험 G-P1. (W 몫 끝 — Implementation Notes "C2"; 회귀 e2e·narrow·`--list`·README는 E·D 몫으로 남음.)
  - 받아들임: Verification "C2 배치" 명령 통과(새 단위 시험 이름이 `running` 목록에); 새 e2e 시험 PG·Turso narrow 통과와 `--repeat-each 10`(PG); G-P1 실패 관찰·복원 sha256; e2e narrow 넓게(위험 (4)) PG·Turso 각각 `exit=0`; `--list` 수와 README 수치 갱신.
- [x] **C-M 재측정** (소유: M — 저장소 밖) -- 수정 뒤 계측 PG 전체 1회(`a4-pg`, 결과 `/tmp/ideapot-1313/C-M-results.md`): #177·#199·#255·#60 통과, 홈 읽기 ≥5 s 12→2건, 락 대기자 ≥3 표본 66→40 %. 새 실패 둘(`attention-list:330` 새 시험의 `route.fetch` 정리 경합, `facilitation-mode:251`의 `response.text()`)은 C1b에서 고침.
- [x] **D 검증** (소유: V) -- 같은 트리에서 PG·Turso 각각 연속 두 번 전부 통과(S3): `final2-summary.tsv` 267 passed ×4(Turso 24.8분 ×2, PG 30.3·34.7분). 첫 시도(`final-*`)에서 Turso 2회가 `attention-surfaces:228` 알림 경합으로 실패해 시험 쪽에서 고치고(Investigate1313Announce) 횟수를 다시 시작했다.
- [x] **문서** (소유: D) -- README(응답 본문 규칙·홈 읽기 보장), CONVENTIONS("App shell" 두 항목), `deferred-work.md` 13.13 절(후보 i–ix).
- [x] 각 배치 — Implementation Notes에 기록했다.

**Acceptance Criteria:**

- Given 목록의 각 시험, when 이 엔트리가 닫히면, then Implementation Notes의 B 표에 원인 분류·증거 로그 경로·처리(수정 커밋 위치, 또는 "제품 지연 — 새 엔트리 <id>")가 있다.
- Given 최종 트리, when PG와 Turso 전체 compose e2e를 같은 트리에서 차례로 두 번씩 돌리면, then 목록 스펙의 시간 초과 실패(15 s 기본·60 s `attentionRead`·시험 시간 한도)가 0이고 각 실행이 전부 통과(S3: `265 passed` 또는 바뀐 `--list` 수)이며, 다른 시간 초과가 나오면 같은 표에 분류돼 있다.
- Given 각 시험 쪽 수정, when 그 수정을 되돌리고 그 경쟁을 강제하면, then 그 시험이 실패하고, 수정이 있으면 `--repeat-each`(S6)에서 모두 통과한다.
- Given 수정 D1, when 홈을 열고 다른 구성원이 연달아 기록하는 동안(홈 읽기 응답을 시험이 붙잡았다 놓는 동안 포함), then 그 페이지에서 동시에 걸린 `read_attention_reflected`(범위 null) POST가 1을 넘지 않고, 응답이 풀리면 마지막 변경을 반영하는 다시 읽기가 정확히 한 번 나가며 목록이 그 변경을 보이고, 그동안 같은 페이지의 `goto`·로그아웃이 막히지 않는다; 변경 없는 홈 방문은 읽기 하나다; 수정을 되돌리면 단위 시험과 이 e2e 단언이 실패한다.
- Given 전체 게이트(코드를 바꾼 경우), when `fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license`를 돌리면, then 모두 통과하고 conformance 세 backend transcript가 같다.
- Given 끝난 트리, then `target`이 없고, `git diff --name-only <baseline_revision>`가 각 배치 소유 목록과 이 계획뿐이며, `crates/{domain,wire,server,adapters,kernel,application}`·`migrations`·golden `.hex` 변경이 0이고 `crates/web`의 변경은 `src/attention.rs`뿐이다(D1·D2).

## Implementation Notes

### A0·A1·A1b 증거와 B 분류 (측정 M, 오케스트레이터 확인, 2026-11-24)

원본: `/tmp/ideapot-1313/A1-results.md`, `A1-followup.md`, `A3-instrumented.md`; 실행 디렉터리 `a1-pg/`, `a2-pg/`, `a3-pg/`(트레이스 `a3-pg/pw-out/`), 단독 재실행 `standalone/`. 모든 시각 UTC. 저장소 변경 없음.

**실행 합계(PG, 측정 override 켬; `sharing-defaults` 두 시험은 앞 프로젝트 실패로 "did not run").**

| 실행 | 시각 | 통과 / 실패 / 미실행 | Playwright 시간 | 최대 load1(32 CPU) |
|---|---|---|---|---|
| A1 1 (`a1-pg`) | 03:36:58–04:29:14 | 260 / 3 / 2 | 52.3분 | 5.35 |
| A1 2 (`a2-pg`) | 04:29:42–05:23:12 | 261 / 2 / 2 | 53.5분 | 9.69 |
| A1b 계측 (`a3-pg`) | 05:38:42–06:35:28 | 259 / 4 / 2 | 56.5분(트레이스·표본기 +6–8 %) | 9.8(#60 시각) |

실행 순서는 `--list`(파일 이름순, `existing` 다음 `sharing-defaults`)와 세 실행 모두 일치(불일치 0): `expert-request:254` = #137, `invariant-impact:34` = #177, `live-updates:27` = #179, `overview-decision-usability:221` = #199, `work-mode` #255–259, `workbench-forms` #260–263. persona 사안 수(owner/observer/consultant)는 결정적이며 끝에 352/268/185(사건 4,926). 실행 중 다른 cargo·docker build 없음.

**B 분류표(목록 + 새 항목).**

| 시험 | 순번 | 3회 결과 | 실패 단계 | 증거 | 분류 | 처리 |
|---|---|---|---|---|---|---|
| invariant-impact:34 | #177 | 실패 3/3 | observer 페이지의 `page.goto(/topics/…/decision)` 15 s | A1b 트레이스: 그 페이지(홈에 있던)에서 홈 `read_attention_reflected` POST 5개(06:14:23.0–26.6, live 변경마다 약 0.3 s 뒤 새로 보냄)가 응답 없이 걸려 있고 `/api/events` 1개가 열려 있어 live 요청 6개; 7번째인 문서 요청은 status −1로 끝내 나가지 않음(서버 로그에 없음). 서버 소켓 수신·송신 큐 0, PG 잠금 대기 줄·1 s 넘는 트랜잭션 없음, 배리어 대기자 ≥3인 표본 87 %. 단독 PASS | 제품: 끝나지 않는 홈 읽기들이 브라우저의 호스트당 연결을 다 씀(H1 + H2) | C2(D1) |
| work-mode:41 | #255 | 실패 2/3 | `signOut` 클릭 뒤 `POST /api/logout` 15 s | 같은 꼴: 홈 읽기 POST 4개 + SSE 2개 = live 6개, 로그아웃 폼 POST가 7번째로 status −1, 서버에 도착 안 함. 단독 PASS | 제품(같음) | C2(D1) |
| overview-decision-usability:221 | #199 | 실패 3/3 | 홈 `read_attention_reflected`(범위 null) 응답 대기 60 s | 읽기 요청이 두 번 나감(06:19:07.060, 07.564 = 이중 첫 읽기, 300 ms 묶음) 그리고 60 s 동안 응답 없음; 그 페이지의 live 요청은 2–3개라 연결 한도는 아님; 그 1분 동안 앱 완료 로그 0, PG 연결 5개 중 평균 3.9 활동·배리어 대기자 ≥3인 표본 91 %, 1 s 넘는 트랜잭션 없음. 한 번의 읽기(약 205–276 사안)는 추정 5–7 s라 60 s는 **수치로 설명되지 않음** — 버려진 읽기를 서버가 계속 계산할 가능성 [INFERENCE, 확인 안 됨: 요청 시작 로그 없음]. 단독 PASS | 제품(H2 관찰 + 서버 쪽 미설명 부분) | C2(D1) 뒤 C-M; 남으면 B11 |
| client-relay-attention:84(새) | #60 | 실패 1/3(A1b만) | `support.ts:2636` `response.text()` → `Network.getResponseBody: No resource with given identifier … navigated away` | 술어가 `candidate.json()`으로 받아들인 뒤 페이지가 다른 주소로 옮겨 본문이 사라짐; 서버 오류·PG 활동 없음; load1 9.8; 단독 PASS. 트레이싱이 끼어 생겼을 수도 있음 [INFERENCE] | 시험 쪽 경쟁(H3) | C1 |
| expert-request:254 | #137 | 통과 3/3(A1 1에서 12.4 s) | — | — | 재현 안 됨 | D가 확인 |
| work-mode:94/172/231/303 | #256–259 | 통과 3/3 | — | — | 재현 안 됨 | D가 확인 |
| workbench-forms:65 | #260 | 통과 3/3 | — | — | 재현 안 됨 | D가 확인 |
| attention-surfaces:228(Turso) | — | 측정 안 함(A2 건너뜀) | — | 12.25 게이트 Turso 265/265(오케스트레이터 보고) | 미측정 | D의 Turso 실행에서 나오면 B5로 분류(기록기 후보) |

**메커니즘(관찰).** (1) 클라이언트: `use_home_attention`의 `use_resource`가 live 최소 cursor가 바뀔 때마다 다시 시작해 300 ms 뒤(`attention.rs:1006`) 새 POST를 보내고, 앞의 POST는 응답을 기다린 채 남는다(#177 4 s에 5개, #255 1 s에 4개, #199 첫 방문에 2개). (2) 서버: 홈 읽기는 보는 사람의 모든 사안을 차례로 읽고(`application/src/services/attention/mod.rs:268-306`) 사안마다 전역 배타 `pg_advisory_xact_lock` 트랜잭션을 셋 이상 연다(`pg/topic_store.rs:1624-1640`) — 하나의 읽기는 pool 연결을 한 번에 하나만 쥐고 짧은 트랜잭션을 여럿 이어 붙이므로 PG 로그의 잠금 대기·느린 문장으로는 거의 보이지 않으며(1 s 넘는 트랜잭션 0, 실패 구간에 잠금 대기 줄 0), 수백 사안에서 8–13 s가 걸린다(동시에 셋일 때 12.6–13.4 s). (3) 둘이 겹치면 한 페이지에 끝나지 않는 홈 읽기가 쌓이고, SSE와 함께 HTTP/1.1 호스트당 6개를 채우면 다음 문서·폼 요청이 나가지 못한다(Chromium 한도 6 — 트레이스의 "live 6 + 7번째 대기"로 일관되나 브라우저 소켓 풀을 직접 보지는 않음 [INFERENCE]). 실행 뒤쪽에서만 나는 이유는 persona 사안 수(#177 241/175/137, #255 340/258/179).

**가설 최종 판정.**

| 가설 | 판정 | 근거 |
|---|---|---|
| H1 PG 직렬화로 홈 읽기가 느림 | 받쳐짐(#177·#255), #199와 맞지만 증명 안 됨. "PG 문장이 느림"이 아니라 짧은 배리어 트랜잭션이 끊임없이 줄 섬 | A1b 트레이스·`pgq.psv`·코드 |
| H1의 "pool 굶김으로 서버가 문서·세션을 늦게 줌" | 반박됨 — 막힌 요청은 서버에 도착하지 않았다(브라우저 쪽 대기); 30 s pool 획득 오류 로그 없음 | A1-followup, A1b |
| H2 이중 첫 읽기 | 확인, 그보다 나쁨 — 첫 방문 2개 + live 변경마다 1개, 모두 응답 전까지 남음 | 트레이스 |
| H3 시험 쪽 경쟁 | #177·#199·#255의 원인 아님; 별도의 실제 경쟁 #60 발견 | 트레이스, `list.log` |
| H4 환경 | 반박(단독 원인 아님) — 같은 위치가 다른 부하(load1 2.8–5.3)에서 반복, 다른 빌드 없음 | `load.tsv` |
| H5 콜드 스타트 | 반박 — 실패는 #177·#199·#255 | 순번 |
| H6 공용 fixture | 단독으로는 반박 — 순서 의존은 persona 사안 누적(H1)으로 설명됨 | 사안 수 |
| 새 H7 호스트당 연결 한도 | A1에서 SSE만 세어 반박했던 판단을 A1b가 뒤집음: SSE + 대기 중 홈 읽기 = 6 (#177·#255), #199에는 해당 없음 | 트레이스 |

**계획과 다른 점.** (1) 표본기가 persona 사안 수를 30 s마다 기록(계획: 끝에만), A1 2에 `pg_stat_activity` 5 s 표본(`pgact.sh`) — 같은 compose 프로젝트 안 읽기 전용 `exec`. (2) A1b는 계획 밖 추가 실행(트레이스·질의문·소켓 표본). `pgq.sh`의 정규식 따옴표 결함으로 저장된 질의문에서 글자 `s`가 공백으로 바뀌었으나 읽을 수 있음. (3) 요청 시작 로그는 앱에 없고(`server/src/otel.rs` `observe_request`는 완료 때만 기록) 저장소·빌드 변경 없이는 만들 수 없어 건너뜀 — 그래서 "서버가 버려진 읽기를 계속 계산하는가"는 보이지 못했다. (4) 단독 재실행은 파일 전체(`/tmp/ideapot-e2e-narrow.sh pg "<file>"`). 끝 상태: compose 프로젝트 없음, `ideapot-32-pg186`만 동작, `target` 없음.

### C2 제품 수정 — 홈 읽기 single-flight + trailing 1 (제품 빌더 W, 2026-11-24)

**바꾼 파일.** `crates/web/src/attention.rs`만(+551/−21, 시험 포함). 다른 live 읽기 hook·`live_updates.rs`·server·application·wire·adapters 변경 없음 — B10에 걸리지 않았다(`live_updates`의 `use_minimum`·`read_reflected`·`LiveState`는 그대로 부름). 사용자 문장·카탈로그·`serde_json::Value`·새 `#[allow]` 없음(추가 줄 `rg` 0).

**설계.**

- 상태 기계 `HomeReads`(비공개, 같은 파일, 브라우저 없이 시험): `live`(라이브 연결이 말했음 — 첫 프레임 또는 reset — 또는 기다릴 연결이 없음), `busy`(읽기 하나가 진행 중: 300 ms 묶음 + 요청, 응답이 올 때까지; 응답이 성공·실패·`unauthenticated` 어느 것이든), `due`(마지막으로 보낸 뒤 온 읽기 이유가 있음), `minimum`(가장 새로 요청된 최소 cursor), `started`(이 페이지에서 읽기를 시작했음). 사건 `requested(minimum, live)`·`settled()` → 단계 `HomeReadStep::Start { pause }` 또는 `Idle`; `send()`가 보내는 순간의 가장 새 최소를 돌려준다(묶음 동안 온 이유는 그 읽기에 합쳐짐). `busy`면 새 읽기를 시작하지 않고 `due`만 세우며, `settled()`가 `due`를 보고 정확히 하나를 다시 시작한다.
- hook: `use_home_attention`은 `use_home_attention_from(revision, marks, connected, fetch)`를 부른다(시험 seam — `use_attention_read_from`과 같은 꼴). `use_resource` 대신 `use_effect`가 `minimum()`(memo: cursor와 reset), `revision()`, `again()`(Read again 카운터)을 구독해 `requested`를 부르고, `Start`면 홈 컴포넌트 scope에 `spawn(read_home_list(…))` 하나를 띄운다. 그 루프: 묶음(웹 빌드만 300 ms) → `send()` → `read_reflected`(`Pending` 250 ms 재시도 그대로, 한 비행 안) → 최소가 있을 때만 `live.applied` 설정(그대로) → 응답 signal → `settled()`가 `Start`면 다시. 화면 쪽(`applied`·`seen`·`announcement`·`snapshot`, `hidden`, `failed`, "새 읽기만 목록과 알림을 바꿈")은 그대로이고 resource 대신 응답 signal을 읽는다. 홈을 떠나면 task(scope 소유)와 상태가 함께 버려진다; 이미 보낸 HTTP 요청은 지금처럼 서버가 답할 때까지 브라우저에 남는다.
- 이중 첫 읽기 제거: `connected = cfg!(feature = "web") && 로그인됨`(셸은 브라우저에서 로그인한 사람에게만 `LiveConnection`을 붙인다, `app_shell.rs:77-79`; `Option<SignedInWire>` context). 연결이 있으면 첫 읽기는 첫 프레임(`Resync`, 재개면 `AccessRecheck`) 또는 reset(닫힌 연결·읽을 수 없는 프레임 → epoch)을 기다렸다가 그 cursor를 최소로 **한 번** 읽는다 — Design Notes P1의 "첫 프레임을 기다렸다 그 cursor로 한 번, 연결이 실패·끊기면 최소 없이 한 번". "이미 말함" = `live.notification`이 Some 또는 `live.epoch > 0`(다른 화면에서 홈으로 옮기면 기다리지 않음). 연결이 없으면(로그아웃 상태의 404 → Go home, server 빌드) 지금처럼 바로 읽는다.
- cursor 비교는 하지 않는다: `adapters/src/cursor.rs`는 매번 새 nonce로 암호화해 같은 위치도 다른 토큰이므로, "진행 중 읽기가 그 cursor를 이미 반영"을 클라이언트가 판정할 수 없다. 그래서 과제의 (c)는 구현하지 않았다 — 같은 최소로 오는 요청은 reset·`revision`·Read again뿐이고 모두 다시 읽어야 하며, 값이 같은 memo는 이미 걸러진다. 연결 직후 `Resync`는 첫 읽기 자신의 최소가 되므로 두 번째 읽기가 생기지 않는다(Boundaries "Resync 뒤 적용되는 읽기는 그 cursor 이상" 유지).
- Read again: 진행 중이면 삼키지 않고 trailing 하나로 합친다(`again` 카운터 → effect → `requested`). reset(epoch)·mark 확인(`revision`)도 같다.
- 받아들인 비용(리뷰 F3, 문서만): `busy`는 `read_reflected`가 돌아올 때(응답·실패)에만 풀린다. 그래서 끝내 답하지 않는 요청 하나는 그 페이지의 뒤 홈 읽기(변경·reset·Read again 모두 `due`로만 쌓임)를 그 요청이 끝날 때까지 막는다 — 연결을 하나만 쓰겠다는 D1의 값이다. 브라우저·서버가 요청을 끝내면(실패 포함) `settled()`가 뒤따르는 읽기 하나를 시작한다. 시간 제한·취소는 넣지 않았다(새 요청을 보내면 막힌 연결 위에 또 하나를 쌓는 것이라 D1과 반대).

**e2e 작업자(E)가 볼 동작(정확한 의미).**

1. 한 홈 페이지에서 `read_attention_reflected`(본문 `topic_id: null`) POST는 동시에 최대 1개다. "걸려 있음" = `request`부터 `requestfinished`/`requestfailed`까지. 서버가 `Pending`을 답하면 250 ms 뒤 같은 최소로 다시 POST하지만 앞의 것이 끝난 뒤라 동시 수는 여전히 1이다(시험에서 "다시 읽기 1번"을 셀 때는 `status: "ready"` 응답 기준이 안전).
2. 새 문서 적재(`goto("/")`, sign-in 뒤 홈): 첫 POST는 `/api/events`가 첫 프레임을 준 **뒤**에 나가고 본문 `minimum`은 null이 아니다(그 프레임의 cursor). 변경 없는 방문 = POST 1개. 첫 표시는 SSE 첫 프레임만큼 늦다(위험 (4)) [INFERENCE: 브라우저에서 재지 않음]. SSE가 401 등으로 닫히면 최소 null로 1개.
3. 읽기가 걸려 있는 동안 온 live 변경(몇 번이든)·mark 확인·Read again·reset은 새 POST를 만들지 않는다. 그 읽기가 끝나면(성공·실패 무관) **300 ms 뒤** 정확히 1개의 다시 읽기 POST가 나가며 `minimum` = 그때까지 받은 가장 새 cursor(마지막 변경). 그 사이 더 온 이유가 없으면 그 뒤 POST 0. 다시 읽기가 걸려 있는 동안 또 변경이 오면 같은 규칙으로 하나 더.
4. 아무 읽기도 걸려 있지 않을 때의 변경: 300 ms 뒤 POST 1개, 그 300 ms 안의 변경은 같은 POST에 합쳐진다(옛 묶음과 같은 "폭주 하나 = 읽기 하나").
5. `holdNextResponse`(`route.fetch` 뒤 붙잡음)로 홈 읽기를 붙잡으면 브라우저 쪽에서 그 요청이 끝나지 않으므로 hook은 기다린다: 붙잡는 동안 그 페이지의 추가 홈 읽기 POST 0, live 요청은 SSE 1 + 읽기 1이라 `goto`·로그아웃 폼은 막히지 않아야 한다. 풀어 주면 3번.
6. 선택자 변경 없음: 목록 `attention(page)`·`attentionItems`·`itemByKey`, 실패 줄 `#attention-load-failed`, Read again `#attention-read-again`.
7. e2e 쪽 G-P1(되돌림): 수정 전 파일 `/tmp/ideapot-1313/c2/backup/attention.rs.baseline`(sha256 `32fb8a503f7b…ac54b`)을 넣고 이미지를 다시 만들면 변경마다 POST가 쌓인다(A1b #177 꼴); 끝나면 `attention.rs.fixed`로 복원하고 `sha256sum -c /tmp/ideapot-1313/c2/backup/repo.sha256`.

**명령·결과**(모두 저장소 루트, `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, cargo는 한 번에 하나, 로그 `/tmp/ideapot-1313/c2/logs/`, 2026-11-24 약 15:00–15:28 UTC).

| 명령 | 종료 | 결과 |
|---|---|---|
| `cargo fmt` 뒤 `cargo fmt --check` | 0 | 출력 없음(`fmt.log`) |
| `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` | 0 | 경고 0(`clippy-server.log`) |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | 0 | 경고 0(`clippy-wasm.log`) |
| `cargo test -p ideapot-web --features server --lib -- attention live_updates home` | 0 | 75 passed, 새 시험 8개가 `running` 목록에(`test-subset.log`) |
| `cargo test -p ideapot-web --features server --lib` | 0 | 1306 passed, 0 failed(`test-full.log`) |
| `cargo xtask experience-check` | 0 | `0 violations in 2403 scoped items`(`xp.log`) |
| `cargo xtask experience-check --self-test` | 0 | `19 rules each found at their planted line, negative fixtures clean`(`xp-self.log`) |

새 단위 시험(`attention::tests::`): `a_change_after_the_read_reads_once_more`(a), `the_home_list_has_at_most_one_read_in_flight`(b), `the_changes_during_the_pause_go_with_the_read`(묶음), `the_first_home_read_waits_for_the_connect_resync`(d, 연결 실패·연결 없음 포함), `read_again_during_a_read_is_a_trailing_read`(e), `a_reset_during_a_read_reads_once_more_at_the_same_cursor`(f), `no_sequence_puts_two_home_reads_on_the_wire`(g: 씨앗 64개 × 200단계 고정 LCG 순서, 매 단계 걸린 수 ≤1, 끝에 마지막 POST의 최소 = 마지막 요청 최소, 이유 없는 POST 없음), 그리고 hook 수준 `the_home_read_waits_for_the_first_frame_and_keeps_one_request_on_the_wire`(server 빌드 VirtualDom, 가짜 read를 시험이 붙잡음: 첫 프레임 전 0개, `Resync` 뒤 `c0` 1개, 변경 3번·`revision`·Read again·reset 동안 1개 그대로, 답한 뒤 정확히 1개 `c3`, `live.applied` = `r0` → `r1`, 목록이 새 읽기로 바뀜).

**가드 G-P1**(백업 `/tmp/ideapot-1313/c2/backup/`: 수정 전 `attention.rs.baseline` sha256 `32fb8a503f7be2c045e35cc8d2ce2d33691236c933bd9468d4cab9ab995ac54b`, 수정본 `attention.rs.fixed`·`fixed.sha256`·`repo.sha256` = `359ce7c178b61b5cd93203bb5c234c3ba16837cd27ec8bd796337bd8206f9edf`).

- G-P1a single-flight 제거(`HomeReads::next`에서 `self.busy ||`를 지움 = 변경마다 새 읽기): 위 8개 시험 실행 exit 101, 3개 실패 — `the_home_list_has_at_most_one_read_in_flight`(`assertion failed: !home.pausing`), `no_sequence_puts_two_home_reads_on_the_wire`(`seed 1, step 8`), hook 시험(걸린 요청 `left: 2, right: 1`) — `guard-single-flight.log`. 복원 → sha256 `359ce7c1…` 일치.
- G-P1b 첫 프레임 기다림 제거(`!self.live`를 지움 = 옛 이중 첫 읽기): exit 101, 2개 실패 — `the_first_home_read_waits_for_the_connect_resync`(`assertion failed: home.sent().is_empty()`), hook 시험(`assertion failed: sent(&held).is_empty()`) — `guard-first-frame.log`. 복원 → `sha256sum -c repo.sha256` → `crates/web/src/attention.rs: OK`.
- e2e 쪽 G-P1은 E 몫(위 7번).

**검증하지 못한 것.** 이 환경에는 브라우저가 없어 wasm 경로(웹 빌드의 300 ms 묶음, `connected = true`, EventSource 첫 프레임 뒤의 첫 읽기, 브라우저의 실제 동시 요청 수)는 wasm32 clippy로 **타입 검사만** 했다. hook 수준 단위 시험은 server 빌드에서 `connected = true`와 가짜 read로 같은 hook 코드(effect·spawn·signal·상태 기계)를 돌렸고, server 빌드에서 묶음은 0 ms다. 그래서 E의 새 e2e(PG·Turso narrow, `--repeat-each 10`)와 넓은 narrow 목록(위험 (4) 첫 표시 지연, `attention-surfaces`의 붙잡기·실패 시험)이 남은 확인이다. SSE 첫 프레임이 늦거나 오지 않는 경우(연결이 CONNECTING에서 재시도만 하거나 프록시가 버퍼링) 홈 목록은 첫 프레임까지 "Loading attention items…"로 남는다 — 연결이 닫히면(epoch) 바로 읽는다 [INFERENCE: 브라우저에서 보지 않음].

**계획 밖 결정.** (1) 묶음 모양: 옛 trailing-edge 300 ms(변경마다 다시 시작, 계속 이어지는 변경이면 읽기가 굶음)를 "읽기를 시작하면 300 ms 기다린 뒤 그때의 가장 새 최소로 보냄"으로 바꿨다 — 폭주 하나 = 읽기 하나는 같다. (2) 페이지의 첫 읽기는 묶음 없이 보낸다(옛 코드는 최소가 있을 때만 기다렸으므로 다른 화면에서 홈으로 옮긴 첫 읽기가 300 ms 빨라짐). (3) `connected`에 로그인 여부를 쓴다(셸 규칙에 기댐) — 로그아웃 상태로 클라이언트 이동한 홈이 프레임을 영원히 기다리지 않도록. (4) 옛 `use_resource`는 server 빌드(SSR)에서도 읽기 task를 만들었고 이제는 effect에서 시작한다; SSR 출력은 둘 다 읽기 결과를 담지 않는다(기존 SSR·hydration 시험 통과로만 확인, [INFERENCE] 그 밖은 보지 않음). (5) 과제의 (c)(이미 반영한 cursor면 다시 읽지 않음)는 위 cursor 이유로 하지 않았다.

**환경.** preflight: `RUST_LOG=debug`(→ `env -u RUST_LOG`), `RUST_BACKTRACE=1`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*`·`RUSTFLAGS` 없음, 다른 cargo/rustc 없음, `/mnt/build` 60G 남음, `target` 없음, HEAD `cd83ccb379`. 각 cargo 실행 약 1–2.5분. 끝 표본 load1 13.57(32 CPU; 이 배치의 cargo는 끝난 뒤, 다른 프로세스 몫 — 확인 안 함). docker·e2e 실행 없음, 커밋 없음. 끝: `ls target` 실패(없음), `git status`는 이 계획·`crates/web/src/attention.rs`·이전부터의 사용자 변경 `docs/devcontainer-host-browser.md`뿐.

### Review-fix W — 첫 프레임 대체 읽기(F1)와 reset 뒤 답 버림(F2) (제품 빌더 W, 2026-11-24)

**바꾼 파일.** `crates/web/src/attention.rs`만(C2 수정본 `359ce7c1…f9edf` 대비 추가 219줄·삭제 35줄, 대부분 시험) + 이 계획 notes. `live_updates.rs`·`read_reflected`·`use_minimum`·server·application·wire·다른 hook·e2e·문서 변경 없음. 사용자 문장·`serde_json::Value`·새 `#[allow]` 없음(추가 줄 `rg` 0).

**F1 설계(P2).** C2는 연결이 있으면 첫 읽기가 첫 프레임 또는 reset까지 기다렸다 — `EventSource::new`·`add_event_listener` 실패(`live_updates.rs:176-221`, epoch 안 바뀜), CONNECTING 중 네트워크 실패(`ready_state() == CLOSED`일 때만 epoch), 열려 있되 프레임이 없는 스트림(`handoff-delivery.spec.ts`의 `route("**/api/events", () => {})`)에서는 목록이 영원히 "Loading…"였다. 이제:

- 상태 기계: `HomeReads::spoken()` = `live = true` 뒤 `next()`(순수, `#[cfg(any(feature = "web", test))]` — `live_updates.rs`의 `classify_notification`과 같은 꼴, server lib 빌드에서 쓰이지 않으므로). 읽기가 이미 시작됐거나(바쁨 또는 끝남) 연결이 이미 말했으면 아무것도 시작하지 않는다(`busy` 또는 `!due`라 `Idle`). single-flight 불변식(`next`의 `busy`)은 그대로.
- 타이머: 웹 빌드만. `use_home_attention_from`의 effect가 **첫 실행에서 아직 말하지 않았으면** 한 번(`use_hook`의 `Rc<Cell<bool>>` 깃발 `waiting`, 훅 인스턴스당 한 번) `spawn(read_home_list_without_first_frame(…))` — `gloo_timers` `TimeoutFuture::new(FIRST_FRAME_WAIT_MS)` 뒤 `spoken()`, `Start`면 같은 task에서 `read_home_list`를 돈다(최소 = `HomeReads.minimum`, 즉 그때까지 요청된 가장 새 것 — 프레임이 없었으면 `None`). task는 홈 컴포넌트 scope 소유라 떠나면(unmount) 읽기 루프처럼 취소된다. 연결이 없는 페이지(`connected = false`)·첫 실행에서 이미 말한 페이지는 타이머를 만들지 않는다. server 빌드(SSR·시험)는 타이머 코드 자체가 없다.
- 상수: `FIRST_FRAME_WAIT_MS: u32 = 3_000`(이유를 적은 doc 주석), 바로 위에 300 ms 묶음을 이름 붙인 `HOME_READ_PAUSE_MS: u32 = 300`(`pause_before_read`가 씀; 사안 프레임의 `read_topic_attention` 300은 손대지 않음). 둘 다 `#[cfg(feature = "web")]`.
- 뒤에 온 프레임: 대체 읽기가 걸려 있는 동안 오면 보통 변경과 같다 — `due`만 서고 답 뒤 300 ms에 정확히 1개(그 프레임의 cursor). 대체 읽기가 끝난 뒤 오면 300 ms 뒤 1개.

**F2 설계(P3).** `read_home_list`가 보내기 직전 `*live.epoch.peek()`를 적고, 답이 오면 다시 본다. 바뀌었으면(그 사이 `AccessRecheck`·알 수 없는 프레임·닫힌 연결) `live.applied.set`과 응답 signal 교체(= 목록·알림·실패 줄)를 둘 다 건너뛴다. reset은 `use_minimum` memo의 `reset`을 바꿔 effect → `requested`라 뒤따르는 읽기는 이미 `due`이고, `settled()`가 그것을 시작한다(답이 effect보다 먼저 와도 effect가 뒤에 시작). 답이 성공이든 실패든 버린다 — 뒤따르는 읽기가 reset 뒤 상태로 다시 답한다. `ViewRefreshed` 알림은 응답 signal이 바뀔 때만 나므로 reset 전 답으로는 나지 않는다.

**F3(받아들임, 문서만).** C2 설계 목록의 "받아들인 비용" 항목. `deferred-work.md`는 건드리지 않았다.

**e2e 작업자가 볼 새 의미(C2 "e2e 작업자(E)가 볼 동작" 2번·"검증하지 못한 것"의 영원히 Loading 문장을 대신함).**

1. 새 문서 적재에서 `/api/events`가 3 s 안에 첫 프레임을 주면 그대로: 첫 POST는 그 프레임 뒤, `minimum` = 그 cursor, 변경 없는 방문 = POST 1개. 3 s가 지나도 대체 읽기는 POST를 만들지 않는다.
2. 스트림이 프레임을 주지 않으면(열 수 없음, CONNECTING에서 재시도만, `route(…, () => {})`로 붙잡힘) 페이지가 붙은 지 **약 3 s 뒤**(hydration 뒤 effect 시각 + 3000 ms) 홈 읽기 POST 1개, 본문 `minimum: null`. 그 뒤 프레임이 오지 않으면 POST 더 없음. 스트림이 닫혀 epoch가 오르면(401 등) C2처럼 바로 1개(최소 null)이고 3 s 타이머는 아무것도 하지 않는다.
3. 그 3 s 동안 Read again·mark 확인은 POST를 만들지 않고 대체 읽기에 합쳐진다(POST 1개).
4. 대체 읽기가 걸려 있는 동안 첫 프레임이 오면 그 답 뒤 300 ms에 정확히 1개 더(`minimum` = 그 프레임 cursor). 동시 POST는 여전히 최대 1.
5. reset(`AccessRecheck` 등)이 읽기가 걸려 있는 동안 오면 그 답은 목록·알림·실패 줄을 바꾸지 않고(화면은 앞 상태 그대로 — 첫 읽기였다면 "Loading…"), 300 ms 뒤 다시 읽기 1개의 답이 목록을 바꾼다. 네트워크 쪽 POST 수는 C2와 같다.

**시험.** 새 `attention::tests::` 셋: `the_first_home_read_does_not_wait_for_a_frame_that_never_comes`(프레임 없이 대체 → 최소 `None` 읽기 정확히 1개, 그 뒤 0; 대체 읽기가 걸린 동안 프레임 → 뒤따르는 읽기 정확히 1개 `resync`, 동시 최대 1), `the_wait_for_the_first_frame_ends_without_a_read_once_one_started`(프레임이 먼저 → 대체는 걸린 동안·끝난 뒤 모두 무동작; 연결 없음·reset으로 먼저 시작한 읽기 뒤 대체도 무동작), hook 수준 `a_home_read_answered_after_a_reset_is_neither_applied_nor_shown`(server 빌드 VirtualDom: `Resync c0` 읽기가 걸린 동안 `applied = None`·`epoch += 1`·`AccessRecheck c1` → 답 `r0`은 `applied` `None`·목록에 `a` 없음, 다시 읽기 `c1` 정확히 1개 → 답 `r1` 적용·`b` 표시). 바꾼 시험: 퍼즈 `no_sequence_puts_two_home_reads_on_the_wire`에 "대체가 한 번 옴" 단계를 넣음(`% 4` → `% 5`, 씨앗·단계 수 같음); C2 hook 시험 `the_home_read_waits_for_the_first_frame_and_keeps_one_request_on_the_wire`에서 걸린 동안의 `epoch += 1`을 뺌(F2로 그 답은 이제 버려지므로 — reset 경우는 새 hook 시험이 맡음), 마운트·프레임 도우미 `home_harness`·`notify_home`으로 뽑음.

**명령·결과**(저장소 루트, `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, cargo 한 번에 하나, 로그 `/tmp/ideapot-1313/w2/logs/`, 마지막 실행 끝 19:19 UTC; 시작 `df` `/mnt/build` 128G 남음(87 %)).

| 명령 | 종료 | 결과 |
|---|---|---|
| `cargo fmt` 뒤 `cargo fmt --check` | 0 | 출력 없음(`fmt.log`, 마지막 다시 `fmt2.log`) |
| `cargo test -p ideapot-web --features server --lib -- attention live_updates home` | 0 | 78 passed(C2 75 + 새 3), 새 시험 이름이 `running` 목록에(`test-subset.log`) |
| `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` | 0 | 경고 0(`clippy-server.log`) |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | 0 | 경고 0(`clippy-wasm.log`) — 타이머 경로는 여기서 타입 검사만 |
| `cargo test -p ideapot-web --features server --lib` | 0 | 1309 passed, 0 failed(`test-full.log`) |
| `cargo xtask experience-check` | 0 | `0 violations in 2406 scoped items`(`xp.log`) |
| `cargo xtask experience-check --self-test` | 0 | `19 rules each found at their planted line, negative fixtures clean`(`xp-self.log`) |

**가드**(백업 `/tmp/ideapot-1313/w2/backup/`: 시작 전 `attention.rs.before` sha256 `359ce7c178b61b5cd93203bb5c234c3ba16837cd27ec8bd796337bd8206f9edf`(= C2 `repo.sha256`), 수정본 `attention.rs.fixed`·`repo.sha256` = `258695a305db56711c7d49351493c8a58a3020770dd7969b7cb543babdc6d661`).

- G-F1 대체 제거(`spoken()`에서 `self.live = true;`를 지움, `guard-fallback.diff`): 부분 시험 exit 101, 1 실패 — `the_first_home_read_does_not_wait_for_a_frame_that_never_comes`(`left: [] right: [None]`), 77 passed(`guard-fallback.log`). 복원 `cp -p` + `touch` → `sha256sum -c repo.sha256` OK.
- G-F2 reset 확인 제거(조건을 늘 참으로, `guard-reset.diff`): exit 101, 1 실패 — `a_home_read_answered_after_a_reset_is_neither_applied_nor_shown`(`left: Some("r0") right: None`), 77 passed(`guard-reset.log`). 복원 → `sha256sum -c repo.sha256` OK.

**검증하지 못한 것.** 브라우저가 없어 3 s 타이머·effect 첫 실행 시각·실제 POST 시각은 보지 않았다(wasm32 clippy 타입 검사만). 퍼즈는 G-F1에서 실패하지 않았다(대체가 마지막 사건이 되는 순서가 드묾) — 판별은 전용 시험. C2의 e2e 회귀 시험(`attention-list.spec.ts:330`)은 프레임이 오는 경로라 의미가 바뀌지 않는다 [INFERENCE: 다시 돌리지 않음]. 끝: `ls target` 실패(없음), `attention.rs` sha256 `258695a3…d661`, 커밋 없음.

### C1 시험 쪽 수정 / 회귀 e2e (e2e 작업자 E, 2026-11-24)

**바꾼 파일.** `e2e/support.ts`(+`readyResponse`, `incomingRead`·`attentionRead`·`executionsRead`·`settledRead`·`handoffNotificationRead`가 그것을 씀), `e2e/expert-response.spec.ts`(`sentRead`), `e2e/partial-perspective.spec.ts`(:164-167), `e2e/experience-tracer.spec.ts`(:189-192, 아래 B5 항목), `e2e/attention-list.spec.ts`(새 시험 하나 `:330`과 그 비공개 도우미), `README.md`(수치 `266 tests in 85 spec files`와 `attention-list.spec.ts` 설명 한 구절). 제품 코드 변경 없음(가드 동안의 일시 변경은 복원, 아래).

**C1 메커니즘(#60).** 옛 `attentionRead`는 `waitForResponse` 술어 안에서 `candidate.json()`으로 본문을 한 번 읽어 받아들이고, 돌아온 뒤 `response.text()`로 **다시** 읽었다. Playwright 1.64.1은 본문을 캐시하지 않는다(`playwright-core/lib/coreBundle.js` `Response.internalBody` → 매번 `Network.getResponseBody`, `_responseBodyOverride`는 route로 채운 응답에만). 그래서 두 읽기 사이에 페이지가 다른 문서로 옮기면 Chromium이 앞 문서의 본문을 버려 `No resource with given identifier found … navigated away from`이 난다(A1b #60과 같은 글). 같은 "술어에서 읽고 뒤에 다시 읽음" 꼴이 `incomingRead`·`executionsRead`·`settledRead`(impact·relay summary·client relay·workbench·artifacts·concepts·handoff 읽기)·`handoffNotificationRead`·스펙 안 `sentRead`·`partial-perspective` 상세 읽기에도 있었다.

**C1 수정.** 새 `readyResponse(page, matches, accept, timeout?)`: 술어가 본문을 `text()`로 한 번 읽어 파싱하고, 받아들인 응답의 텍스트를 `Map<Response, string>`에 넣어 `waitForResponse`가 돌려준 바로 그 응답의 텍스트를 돌려준다(동시에 둘이 받아들여져도 섞이지 않음). 같은 술어(범위·`ok`·`status: "ready"`·`accept`)와 같은 반환 모양(`attentionRead` = `{ list, text, request }`, `settledRead`의 `text` = `JSON.stringify(dto)` 그대로), 고정 지연·한도 변경 없음. 읽을 수 없는 본문은 옛 `json().catch(() => null)`처럼 그 후보를 건너뜀(`partial-perspective`는 전에 예외로 대기 자체를 깨뜨렸음).

**G-T(#60) 가드**(저장소 밖 `/tmp/ideapot-1313/c1/guard/gt.mjs`: 진짜 HTTP 서버 — route로 채운 응답은 override라 재현 안 됨 — 와 홈 읽기 POST 하나를 하는 페이지, 가드 전용 순서 "술어가 받아들인 직후 `page.goto(/other)`"): HEAD의 `attentionRead` 사본 → exit 1 `response.text: Protocol error (Network.getResponseBody): No resource with given identifier found | Response body is not available for a response that was navigated away from`(`gt-old.log`); 작업 트리의 `readyResponse`+`attentionRead` 사본, 같은 순서 → exit 0, 목록·요청 그대로(`gt-new.log`). 저장소 파일은 건드리지 않아 복원할 것이 없다.

**`recordAnnouncements`(Turso `attention-surfaces:228`).** 코드로 메커니즘을 보이지 못해 바꾸지 않았다. 확인한 것: 알림 줄 `p#attention-announcement`는 attention 절과 함께 늘 그려지고(`crates/web/src/attention.rs:789`), impact 쪽 절은 impact 읽기가 처음 적용된 뒤 계속 붙어 있으며(`impact_review.rs:656`, `topic_frame.rs:294-301` 마지막 읽기 유지), 프레임의 첫 읽기는 알리지 않는다(`attention.rs:321-356`) — 그래서 "처음 본 요소가 이미 글을 가짐" 사각은 이 시험 순서에서 생길 경로를 찾지 못했다. 같은 렌더 안의 X→""→X(알림을 지웠다 같은 글로 다시)는 기록기가 못 보지만, 이 시험의 `newest`는 앞 읽기의 알림 글과 다르다. D의 Turso 실행에서 다시 나오면 B5로 분류한다.

**회귀 e2e** `attention-list.spec.ts:330` "the home list keeps one read on the wire …"(observer 페이지, owner의 CLI 기록 = 다른 구성원의 live 변경, 제품의 EventSource 그대로 — `captureSources`는 앱 자신의 리스너가 받은 프레임을 기록만 함). 시험 쪽 장치: `followRequests`(문서마다 홈 읽기 POST — `topic_id: null` — 를 `request`에서 세고 `requestfinished`/`requestfailed`에서 빼서 동시 최대 `most`, 답의 `status`는 `response` 이벤트에서 도착 즉시 읽음, 그 문서의 아직 끝나지 않은 요청 목록), `holdHomeRead`(다음 홈 읽기 하나만 route로 붙잡음: 서버는 `route.fetch`로 답하고 페이지는 `finally`의 `release`까지 못 받음, 고정 지연·한 번만 거는 route 없음), `homeReadsOf`(`pending` 답은 같은 최소로 다시 보내므로 "읽기 하나" = 같은 최소의 `pending`* 뒤 `ready` 하나). 단언: (a) 새 문서 적재 = 읽기 1개, 그 최소 = 연결의 첫 프레임(`resync`) cursor, 동시 최대 1; (b) 변경 1 → 붙잡힌 읽기가 그 문서의 두 번째 읽기(그 사이 읽기 0 = 변경 없는 방문은 더 읽지 않음)이고 최소는 그 변경이 가져온 프레임의 cursor, 그 페이지에서 끝나지 않은 요청은 `["events", "home read"]`뿐; 붙잡은 동안 변경 3개(기록·`Disputes` 관계·기록) → 프레임이 도착한 뒤에도 새 홈 읽기 없음, 여전히 `["events", "home read"]`; 풀면 정확히 읽기 하나가 더(최소 = `share`가 아닌 마지막 프레임 cursor), 목록에 그 사안의 dispute 항목 1개, 전체 읽기 최소 `[resync, 변경 1, 마지막]`, `most` 1; (c) 다시 붙잡은 동안 `openTopic`(같은 페이지 `goto`)이 페이지 기본 15 s 안에 끝남; (d) 새 홈 방문이 다시 읽기 1개, 붙잡은 동안 `signOut`(로그아웃 폼 POST)이 15 s 안에 `/login`에 닿음; 끝에 observer 다시 로그인(fixture 복원용).

- 첫 PG 실행에서 시험 자신의 결함 하나를 고쳤다: 붙잡힌 읽기가 `pending`으로 답해지면 풀린 뒤 같은 최소의 재시도가 그때의 상태(이미 dispute 포함)를 읽으므로 "dispute를 처음 담은 읽기 = 뒤따르는 읽기"는 틀렸다(`[resync, 변경 1]`만 보고 실패, `pg-attention-list.log`). 뒤따르는 읽기를 내용이 아니라 최소(마지막 프레임 cursor)로 기다리게 바꿈 — 단언은 그대로.
- 하나의 한계: 붙잡은 동안의 "새 POST 없음" 즉시 확인(`:356`)은 프레임 도착 직후라 옛 300 ms 묶음보다 먼저 볼 수 있다 — 고정 대기를 넣지 않았고, 대신 끝의 읽기 수·최소 목록과 문서 전체의 `most`가 붙잡은 구간 전체를 덮는다(가드가 그 단언으로 실패). Chromium은 route로 멈춘 요청을 소켓에 올리지 않을 수 있어 [INFERENCE] (c)(d)의 "막히지 않음"은 수정 전 제품에서도 이 작은 fixture로는 통과할 수 있다 — 판별 단언은 동시 수·읽기 수다.

**G-P1 e2e 가드**(백업 `/tmp/ideapot-1313/c1/backup/attention.rs.fixed`, `repo.sha256` = `359ce7c1…f9edf`, 변경 diff `guard-single-flight.diff`): `HomeReads::next`에서 `self.busy ||`를 지움(C2 W의 G-P1a와 같은 변경) → `/tmp/ideapot-e2e-narrow.sh pg "attention-list.spec.ts:330"` exit 1, 16:19:48–16:34:08, `:365` `toEqual` 실패: 기대 `[resync, 변경 1, 마지막]`, 실제는 마지막 cursor 아래 읽기가 **4개**(붙잡은 동안 변경 3개가 각자 읽기를 하나씩 시작 + 뒤따름) — `logs/guard-pg-attention-list-330.log`. 복원 `cp -p` + `touch` → `sha256sum -c /tmp/ideapot-1313/c2/backup/repo.sha256` `crates/web/src/attention.rs: OK`(그리고 `c1/backup/repo.sha256` OK).

**정적**(마지막 e2e 변경 뒤 다시). `npm --prefix e2e run check:helpers` → `0 violations in 85 spec files`; `check:helpers:self-test` → `self-test ok: R1-R8 …`; `report:self-test` → `self-test ok`; `tsc --noEmit`(12.25 설정) `support.ts attention-list.spec.ts expert-response.spec.ts partial-perspective.spec.ts experience-tracer.spec.ts` → exit 0; dummy env `--list` → `Total: 266 tests in 85 files`(`c1/logs/list.log`, `--output=/tmp/ideapot-1313/c1/pw-list`). README 두 곳만(수치 265→266, `attention-list.spec.ts` 설명 끝 구절).

**narrow(각 스펙 단독, `/tmp/ideapot-1313/c1/run-list.sh` = `/tmp/ideapot-e2e-narrow.sh` 하나씩 차례로, 요약 `c1/logs/summary.tsv`, 로그 `c1/logs/<backend>-<spec>.log`).** 고른 스펙: 위험 (4)의 홈 첫 표시·live 홈 읽기(`rg`: `openHome`·`homeReady`·범위 null `attentionRead` 사용 스펙 14개 + 계획 Verification 목록)와 바꾼 helper를 쓰는 대표(`expert-request`·`expert-response` = `incomingRead`/`sentRead`, `partial-perspective`, `handoff-delivery` = `handoffNotificationRead`, `execution-records` = `executionsRead`, `attention-surfaces` = `impactRead`(`settledRead`), `client-relay-attention` = `relaySummaryRead`).

| 스펙 | PG | Turso |
|---|---|---|
| attention-list | 4 passed (40.2s) — 새 시험 5.2 s | 4 passed (27.8s) |
| client-relay-attention | 3 passed (37.1s) | 3 passed (39.7s) |
| attention-surfaces | 3 passed (31.0s) | 3 passed (31.5s) |
| app-shell | 4 passed (6.9s) | 4 passed (6.9s) |
| live-updates | 1 passed (6.7s) | 1 passed (6.7s) |
| work-mode | 5 passed (28.1s) | 5 passed (25.9s) |
| invariant-impact | 1 passed (22.9s) | 1 passed (17.7s) |
| overview-decision-usability | 5 passed (24.9s) | 5 passed (23.9s) |
| expert-request | 3 passed (21.0s) | 3 passed (12.3s) |
| topic-screen | 5 passed (18.5s) | 5 passed (15.0s) |
| experience-gate | 6 passed (1.3m) | 6 passed (1.2m) |
| expert-response | 3 passed (23.3s) | 3 passed (20.5s) |
| partial-perspective | 2 passed (12.6s) | 2 passed (11.2s) |
| handoff-delivery | 4 passed (27.3s) | 4 passed (26.2s) |
| execution-records | 3 passed (24.8s) | 3 passed (24.2s) |
| experience-tracer | 4 passed (8.5s); 고친 뒤 4 passed (8.1s) | **1 failed** `:154`(`:189`) 3 passed — 아래; 고친 뒤 4 passed (8.6s) |
| artifact-attention | 3 passed (36.4s) | 3 passed (33.0s) |
| epic-client-relay | 2 passed (47.2s) | 2 passed (37.8s) |
| residual-cleanup | 2 passed (5.8s) | 2 passed (6.8s) |
| client-relay-settings | 5 passed (30.8s) | 5 passed (35.4s) |
| correctness-fixes | 2 passed (6.0s) | 2 passed (5.6s) |
| tracer(인자가 `experience-tracer`·`progress-tracer`도 고름) | 12 passed (1.1m) | **1 failed**(같은 `experience-tracer:154`) 11 passed |
| artifact-area | 4 passed (30.5s) | 4 passed (28.5s) |
| `client-relay-attention.spec.ts:84 --repeat-each 10` | 10 passed (1.9m) | — |
| `attention-list.spec.ts:330 --repeat-each 10` | 10 passed (1.5m) | — |
| `experience-tracer.spec.ts:154 --repeat-each 10`(고친 뒤) | — | 10 passed (19.2s) |

`experience-tracer` 외에는 두 backend 모두 `exit=0`, 15 s 시간 초과·`Loading attention items…` 남음·알림 회귀 0(위험 (4)의 첫 표시 지연은 이 실행들에서 단언을 깨지 않음 — 시간은 따로 재지 않음).

**B5 새 실패 — Turso `experience-tracer.spec.ts:154`("switching the language changes only the language") = 시험 쪽 경쟁(C1과 같은 꼴).** Turso narrow 두 번(`experience-tracer`, `tracer` 인자) 모두 `:189` `response.text: Protocol error (Network.getResponseBody): No resource with given identifier found … navigated away from`; PG 두 번 통과. 단독 1회 재실행(트레이스 `--trace on`, `/tmp/ideapot-1313/c1/trace-turso/`)은 시험 하나만·파일 전체 둘 다 통과. 트레이스(`tr*/3-trace.network`)가 보인 순서: `:187` `openHome` 문서에서 `list_topics_reflected`가 적재 때 한 번, 그리고 live 연결 첫 프레임 뒤 한 번 더(홈 사안 목록 `home.rs:151-161`의 `use_minimum`, D1이 바꾸지 않은 코드) — 두 번째가 `:189`의 대기 등록과 `한국어로 보기` 클릭(POST `/api/locale` 303 → 새 문서) 사이에 걸려 있다. 옛 `:189`는 "첫 ok `list_topics` 응답"을 받으므로 영어 문서의 그 읽기를 잡을 수 있고, `.then(text)`가 새 문서로 옮긴 뒤면 본문이 없다(잡히고 본문이 읽혀도 영어 문서의 읽기라 비교가 공허). 수정: `readyResponse`로 **한국어 문서가 보낸**(요청 `Cookie`에 `ip_locale=ko`) 목록 읽기만 받고 본문은 술어에서 읽음 — 비교 단언 그대로. G-T(저장소 밖 `c1/guard/gt2.mjs`, 진짜 HTTP 서버, 영어 문서의 느린 목록 읽기를 전환 직전에 답하게 하는 가드 전용 순서): 옛 줄 3/3 실패(2회 `No resource with given identifier` 처리 안 된 거부, 1회 "영어 문서의 목록 읽기를 잡음"), 새 줄 3/3 통과(`gt2-*.log`). 고친 뒤 Turso 파일 4 passed, `:154 --repeat-each 10` 10 passed, PG 파일 4 passed. 왜 이제 Turso에서 드러났는지는 [INFERENCE] D1로 첫 프레임 전후의 요청 순서가 달라진 타이밍 차이로 보이며 제품 잘못은 아니다(경쟁하는 읽기는 바뀌지 않은 홈 사안 목록의 것).
- 관찰만: 실패한 Turso `tracer` 실행의 브라우저 로그에 `Uncaught RuntimeError: unreachable`(wasm 패닉) 한 줄이 실패 시각(17:49:04, `:154`가 실패하고 context를 닫는 때)에 있다(`c1/logs/turso-tracer.spec.ts.log`). Playwright는 실패한 시험의 브라우저 로그만 보여 주므로 통과한 실행에 있었는지는 모른다; 트레이스를 켠 두 Turso 실행(통과)의 console에는 0건. 어느 페이지·코드인지 가리지 못했다 — 제품 결함으로 단정하지 않고 기록만 한다(재현되면 새 항목).

**실행 중 막힘(B9)과 처리.** PG 배치 뒤 Turso 배치 첫 빌드부터 `/mnt/build`와 `/var/lib/docker`(같은 SSD)가 100 %(921.2G/931.5G, 64K 남음)라 23개 모두 이미지 빌드에서 `No space left on device`로 끝났다(시험은 돌지 않음). `build-pressure report`: 자동 후보 약 325G(다른 프로젝트), host docker 빌드 캐시 89.4G(85.5G 회수 가능). 오케스트레이터 결정(이 docker의 우리 빌드 캐시만 `docker builder prune -af`, 이미지·볼륨·다른 target 손대지 않음, `build-pressure clean` 금지)대로: 빌드·compose 없음 확인 → 17:08 `df` 870G/52G(95 %, 그 사이 누군가 일부 비움) → `docker builder prune -af`(Total 89.38GB) → 713G/206G(78 %). Turso 배치를 처음부터 다시(17:10–17:50), 끝에 757G/163G, experience-tracer 재빌드 뒤 781G/139G(> 40G라 추가 prune 안 함). 그 전 첫 PG 빌드 한 번은 빌드 안 DNS 실패(`static.rust-lang.org` 이름 풀이 실패 — rustup이 `rust-toolchain.toml` 1.99.0 구성 요소를 받는 단계)로 끝났고 바로 다시 돌려 통과(일시 장애).

**끝 상태.** compose 프로젝트 없음(`docker compose ls -a` 빈 목록), `ideapot-32-pg186`만 동작, `ls target` 실패, `crates/web/src/attention.rs` sha256 `359ce7c1…f9edf`(C2 `repo.sha256` OK), 커밋 없음.

### C1b 시험 쪽 후속 — route 정리 경쟁, 본문 늦게 읽기 전수 조사, 첫 프레임 대체 e2e (e2e 작업자 E, 2026-11-24)

**바꾼 파일.** `e2e/attention-list.spec.ts`(`holdHomeRead`의 route 호출 정리, 새 시험 하나 `:391`, `HomePost.at`), `e2e/support.ts`(새 `responseText`, `readyResponse`가 그 위에 섬 — 술어·반환 모양 그대로), `e2e/facilitation-mode.spec.ts`(:288-292), `e2e/breadth-depth.spec.ts`(:172-175), `e2e/experience-tracer.spec.ts`(:166-180), `README.md`(수치 266→267, `attention-list.spec.ts` 설명에 한 구절). 제품 코드 변경 없음(가드 동안의 일시 변경은 복원, 아래). 로그·백업 `/tmp/ideapot-1313/c1b/`.

**(1) `attention-list.spec.ts:330`의 `route.fetch: Request context disposed`(C-M #51).** `holdHomeRead`의 `release`는 gate를 풀고 `page.unroute(pattern, handler)`를 부르지만, Playwright 1.64.1의 `unroute`는 behavior `"default"`라 진행 중인 handler를 기다리지 않는다(`playwright-core/lib/coreBundle.js` `_unrouteInternal`: `default`가 아닐 때만 `RouteHandler.stop`). 그래서 마지막 붙잡기(로그아웃 동안)의 `route.fetch()`가 서버 답을 아직 기다리는 중에 `fixture.close()`가 context를 닫으면 그 fetch가 거부되고 `RouteHandler._handleImpl`이 그것을 시험 오류로 올린다 — `route.fulfill`만 `.catch`로 감싸져 있었다. 수정: 그 handler의 route 호출을 모두 같은 방식으로 감쌈 — `route.fetch().catch(() => undefined)`, gate 뒤 응답이 있으면 `route.fulfill(...).catch`, 없으면 `route.abort().catch`. gate는 그대로 각 붙잡기의 `finally`(`release`)가 푼다. 고정 대기 없음. 강도 그대로: 페이지가 살아 있는 동안 fetch가 실패하면 `abort`로 페이지가 실패를 받고 `followRequests`에 답이 남지 않아 `answered`가 실패한다(숨기지 않음).

**(2) 본문 늦게 읽기 — `facilitation-mode.spec.ts:251`(C-M #149) 수정과 전수 조사.** #149는 `waitForResponse`를 걸고 `member.reload(); await ready(member)` 뒤에야 `(await receivedResponse).text()`로 본문을 읽었다: 술어가 받아들인 응답이 떠나는 문서의 것(공유가 보낸 live 알림의 received-shares 다시 읽기)이면 reload가 그 본문을 버려 `No resource with given identifier found … navigated away from`. 판정 규칙: 페이지 응답(`Response`)의 본문을 `waitForResponse` 술어 밖에서 읽고, 응답이 온 때부터 읽을 때까지 그 페이지에 **문서 이동**(`goto`·`reload`·sign-in/out·언어 전환·폼 POST)이 있을 수 있으면 위험(G) → 술어 안에서 한 번 읽음. 같은 문서 안의 클릭·입력·영역 이동(router)만 사이에 있으면 본문은 남는다(F, 그대로). route의 `route.fetch()`가 준 `APIResponse`(D)·`page.request`/Node `fetch`/페이지 안 `fetch`(E)는 문서 본문이 아니라 이동과 무관하다; D 중 close에 걸릴 수 있는 것은 handler가 시험 단계보다 오래 사는 경우뿐이고 그것이 (1)이다(나머지는 fetch 직후 바로 읽고, 시험이 결과를 기다린 뒤 진행).

새 `responseText(page, matches, accept?, timeout?)`(`support.ts:2218`): 술어가 `text()`로 한 번 읽어 `accept`에 넘기고, 받아들인 응답의 텍스트를 `Map<Response, string>`으로 돌려준다; 읽을 수 없는 본문(떠난 문서)은 받지 않는다. `readyResponse`는 이제 `responseText` 위에서 `status: "ready"`·`accept(value)`를 보는 같은 술어(반환 모양·한도 그대로) — 같은 규약 하나.

전수(`rg -n "\.text\(\)|\.json\(\)|\.body\(\)" e2e/*.ts e2e/**/*.ts`; 수정 전 202곳, 수정 뒤 198곳 + 바꾼 4곳은 `responseText`로; 줄은 작업 트리 기준, 괄호는 수정 전 줄):

| 분류 | 꼴 | 처리 | 곳(file:line) |
|---|---|---|---|
| G 문서 이동을 사이에 둔 늦은 읽기 | `waitForResponse` 뒤 `reload`/`goto`(+`ready`) 다음 읽기, 또는 이동 단계와 동시에 `.then(text)` | **`responseText`로 바꿈**(받는 조건·반환 텍스트 그대로) | facilitation-mode:289-292 (was 288-291, C-M #149); breadth-depth:173-175 (was 172-174, 같은 꼴 — reload 뒤); experience-tracer:171,177 (was 170,176, `openHome`/`openTopic`과 동시 `.then(text)` — 받는 응답이 이동 뒤 새 문서 것이라 실제 위험은 낮으나 같은 꼴을 없앰) |
| B 술어 안에서 한 번 읽음 | `waitForResponse(async r => … await r.text()/json() …)` | 그대로 | support.ts:2224(`responseText`),3742,5414,5978; client-relay-settings:526,531; attention-list:276; sharing-defaults:126 |
| C 도착 즉시 읽음(listener, `.catch`) | `page.on("response", …)`에서 바로 `text()/json()` | 그대로 | support.ts:1685,2281,3075,3594,5725; attention-list:466 (was 417); attention-surfaces:254; handoff-preview:99; online-material:192 |
| D `route.fetch()`의 `APIResponse` | route handler 안 fetch 직후 읽음 | 그대로(문서 본문 아님; handler가 시험 단계 안에서 끝남) — 붙잡는 handler 중 단계보다 오래 사는 `holdHomeRead`만 (1)로 정리 | support.ts:3424,3425,4306,5299; alignment-stance:191; client-relay-context:468; client-relay-interpretation:517,568,650; client-relay-settings:412; client-relay:309; connector-failures:172,237; consensus:379; execution-freeze:325; execution-records:119,211; handoff-preview:386; officialization:271,272; online-material:410; reconsideration:224; scope-objection:363,541; wording-clarification:67; wording-refinement:215,388 |
| E 페이지 응답이 아님 | `page.request`·`request`(APIRequestContext), Node `fetch`, `page.evaluate` 안 `fetch` | 해당 없음 | support.ts:1860,2080,2095,5024,5625,5641,5647; attachments:63,203,210,273,334,337,501,569; ai-stale:240; private-revision:164 |
| F 같은 문서 안에서 읽음 | `Promise.all([waitForResponse, click])`·`await` 뒤 바로, 또는 같은 문서 안 단계(폼 닫힘 대기, `goToArea`, Read again, 붙잡은 답 풀기) 뒤 읽음 | 그대로(사이에 문서 이동 없음 — 이동은 시험만 일으키고 이 단계들은 router 이동·같은 문서) | support.ts:1198,1639,1643,2366,2491,2559,2588,2796,2842,3241,3242,4364,4365,5347,5378,5749,5758,5779; access-boundary:74; alignment-stance:169; answer-reuse:47,76,155,221; artifact-attention:90,180; artifact-impact:60,201,327; artifact-prd:136,251; artifact-templates:95,141; artifact-update:172,179,180,200,421; attention-list:688,708; breadth-depth:339; client-relay-acceptance:547,584; client-relay-attention:70,71; client-relay-context:78; client-relay-correction:123; client-relay-record:249,673; client-relay-result-review:524,526; client-relay:282; concept-correction:304; connector-failures:186,253,311,312,324; consensus:130; epic-artifacts-handoff:174,334,372,771,883; epic-facilitation-depth:141,211,509; epic-officialization:179,554,653,725; execution-freeze:458,459; experience-tracer:25(대상 사안만 받는 술어, 이동이 끝난 뒤 바로 읽음); expert-and-checks:557,561; expert-request:53,312; expert-response:209,302,327,353,367,454; form-conventions:301; handoff-delivery:171,690; handoff-preview:204,486; handoff-redelivery:59,123; impact-area:536; impact-review:635,636; invariant-impact:294; objection:204; officialization:76,79,202,290,293,325,326,356,358; online-material:182,457,459; overview-decision-usability:399; premise-links:385; reconsideration:123,124,379,380; relation-list:422; scope-objection:313,314; withdrawal:204; wording-clarification:79,84,143,165,182,202,211,215; wording-refinement:121,184,187,230,231,251,281,283,371,424,426 |

합: G 4(수정) + B 8 + C 9 + D 27 + E 17 + F 137 = 202. C1이 이미 고친 `readyResponse` 사용처(`attentionRead`·`incomingRead`·`executionsRead`·`settledRead`·`handoffNotificationRead`·expert-response `sentRead`·partial-perspective·experience-tracer:189)는 B(`responseText`)에 속한다.

**(3) 새 e2e `attention-list.spec.ts:391`** "without the live connection's first frame the home list still reads once, about three seconds after the visit starts and without a minimum, and the frame that comes later makes exactly one read after it"(Review-fix W 의미 2·4). 장치: 새 context 하나, observer(`tracer_observer`) 로그인 — 로그인이 도착한 홈(연결 안 붙잡음)의 읽기를 `attentionRead`로 기다린 뒤 따라가기 시작(`followRequests`, 앞 시험과 같은 장치; `HomePost.at` = POST가 나간 때의 시험 쪽 `performance.now()`); `captureSources`로 앱 자신의 EventSource 프레임 기록; `page.route("**/api/events", route => streams.push(route))`로 방문의 알림 stream을 프레임 없이 붙잡음(`handoff-delivery.spec.ts:520,621`의 `() => {}`와 같되 route를 보관해 풀 수 있음; `releaseStreams` = `unroute` 뒤 보관한 route `continue`(`.catch`), 둘째 절에서 한 번, `finally`에서 한 번 더 — 두 번째는 무동작). 단언(앞 절): `openHome` 뒤 목록이 보이고 web-first로 `"Loading attention items…"`를 벗어남(`not.toContainText`, 한도 60 s — `homeAttention`의 같은 목록 한도), 그 읽기(`attentionRead`, 범위 null)의 설정 줄이 보임; stream이 붙잡혔고 앱 프레임 0개; 답이 모두 온 뒤 홈 읽기(`homeReadsOf`: 같은 최소의 `pending`* 뒤 `ready` 하나) = `[null]` 정확히 하나; 첫 POST가 방문 시작(`page.goto` 직전 `performance.now()`)에서 **≥ 2000 ms** 뒤(제품은 첫 렌더 effect + 3000 ms; 지터 여유를 둔 읽기 전용 시각 단언, 고정 대기 없음) — 관찰값은 로그의 `[home-read]` 줄; 동시 최대 1. 단언(둘째 절): stream을 풀면 첫 프레임 `resync`가 오고 그 cursor로 `ready` 홈 읽기가 오며, 답이 모두 온 뒤 홈 읽기 = `[null, resync cursor]` 정확히 둘(그 사이 다른 읽기 없음), 동시 최대 1.

**G-F1 e2e 가드**(백업 `/tmp/ideapot-1313/c1b/backup/attention.rs.fixed`, `repo.sha256` = `258695a3…d661` = W2 `repo.sha256`; 변경 diff `c1b/backup/guard-fallback.diff` — W2의 `guard-fallback.diff`와 바이트 같음: `HomeReads::spoken()`에서 `self.live = true;`를 지움): `/tmp/ideapot-e2e-narrow.sh pg "attention-list.spec.ts:391"` 두 번. 첫 번(19:49:50–20:00:08 UTC, `c1b/logs/guard-pg-attention-list-391.log`, 시험의 첫 판) exit 1: 첫 판의 `attentionRead`가 60 s 동안 `ready` 홈 읽기를 받지 못함(`page.waitForResponse: Timeout 60000ms exceeded`), 페이지 스냅샷은 남지 않음. 목록이 "Loading…"에 남는 것을 직접 보이도록 앞 절을 web-first 단언으로 바꾸고(위 (3)) 같은 가드로 다시(20:01:04–20:11:08, `c1b/logs/guard2-pg-attention-list-391.log`) exit 1: `:418` `expect(locator).not.toContainText` 실패, `Received string: "Needs your attention…Loading attention items…"`, 60 s 동안 123번 같은 값. 복원 `cp -p` + `touch` → `sha256sum -c /tmp/ideapot-1313/w2/backup/repo.sha256` → `crates/web/src/attention.rs: OK`(그리고 `c1b/backup/repo.sha256` OK). 가드·정상 빌드 로그 모두 `wasm-opt failed with status code signal: 6 (SIGABRT)`와 `dx and dioxus versions are incompatible`(dx 0.7.10 / dioxus 0.7.9)을 담는다 — C1 로그(`c1/logs/pg-attention-list.log` 등)에도 있는 기존 빌드 메시지이고 빌드·시험은 진행된다(관찰만).

**정적**(마지막 e2e 변경 뒤 다시, `c1b/logs/static-helpers2.log`·`tsc2.log`·`list2.log`). `npm --prefix e2e run check:helpers` → `0 violations in 85 spec files`; `check:helpers:self-test` → `self-test ok: R1-R8 …`; `report:self-test` → `self-test ok`(셋 다 exit 0); `tsc --noEmit`(C1과 같은 설정) `support.ts attention-list.spec.ts facilitation-mode.spec.ts breadth-depth.spec.ts experience-tracer.spec.ts` → exit 0; dummy env(`process.env.*` 12개 모두 `100`, `IDEAPOT_CLI=/bin/true`) `--list` → `Total: 267 tests in 85 files`(새 시험 `attention-list.spec.ts:391`). README 두 곳만(수치 266→267, `attention-list.spec.ts` 설명 끝 구절).

**narrow(각 스펙 단독, `/tmp/ideapot-1313/c1b/run-list.sh` = `/tmp/ideapot-e2e-narrow.sh <backend> "<spec>"` 하나씩, 요약 `c1b/logs/summary.tsv`, 로그 `c1b/logs/<backend>-<spec>.log`).** 첫 PG 묶음(19:29–19:49 UTC)은 새 시험의 첫 판; 그 뒤 `:391`의 앞 절만 web-first로 바꿔 바뀐 파일 `attention-list.spec.ts`를 PG에서 다시 돌림(첫 판 로그 `c1b/logs/batch1/`); Turso(20:22–20:36)는 모두 마지막 트리. 고른 스펙: 과제 목록 + 전수에서 바꾼 `breadth-depth`·`experience-tracer`(`facilitation-mode`는 목록에 있음).

| 스펙 | PG | Turso |
|---|---|---|
| attention-list | 첫 판 5 passed (42.9s); 마지막 트리 5 passed (42.5s) — `:330` 4.8 s, `:391` 4.1 s | 5 passed (30.2s) — `:391` 4.1 s |
| `attention-list.spec.ts:391 --repeat-each 10` | 첫 판 10 passed (44.1s); 마지막 트리 10 passed (45.6s) | — |
| `attention-list.spec.ts:330 --repeat-each 10` | 10 passed (58.2s)(`holdHomeRead` 수정 뒤; 그 뒤 이 시험·도우미 변경 없음) | — |
| facilitation-mode | 10 passed (22.9s) | 10 passed (14.5s) |
| breadth-depth | 3 passed (16.2s) | 3 passed (10.2s) |
| experience-tracer | 4 passed (8.1s) | 4 passed (7.7s) |
| handoff-delivery | 4 passed (27.1s) | 4 passed (26.6s) |
| client-relay-attention | 3 passed (35.4s) | 3 passed (30.5s) |
| attention-surfaces | 3 passed (31.0s) | 3 passed (27.6s) |
| app-shell | 4 passed (7.6s) | 4 passed (6.3s) |
| work-mode | 5 passed (26.9s) | 5 passed (23.4s) |
| invariant-impact | 1 passed (21.7s) | 1 passed (17.0s) |
| overview-decision-usability | 5 passed (23.6s) | 5 passed (21.9s) |

모두 `exit=0`; 실패·flaky·15 s 시간 초과 0이라 단독 재실행할 것이 없었다. 관찰한 대체 읽기 시각(`[home-read]`, 방문 시작 → 첫 홈 POST): PG 22번 3042–3090 ms(대부분 3045–3053), Turso 1번 3047 ms — 제품의 3000 ms에 첫 렌더까지 약 45 ms; 단언 하한 2000 ms와 약 1 s 여유.

**계획과 다른 점.** (1) 목록 표시 한도는 과제 예시의 15 s가 아니라 60 s(`homeAttention`·`attentionRead`의 같은 홈 목록 한도; 홈 읽기는 계정 사안 수에 따라 느려지며 C-M에서 최대 13.8 s) — 가드에서는 60 s 뒤 실패. (2) 가드를 두 번 돌림(첫 판은 응답 대기에서 실패해 "Loading…"을 직접 보이지 못함 → 앞 절을 web-first로 바꿔 다시). (3) `experience-tracer:171,177`은 위험이 낮으나 같은 꼴이라 함께 바꿈. (4) `responseText`를 새로 두고 `readyResponse`를 그 위로 옮김(두 규약을 두지 않으려고; `readyResponse`의 동작·반환은 그대로). (5) 시험이 관찰 시각 한 줄을 `console.log`로 남김(`progress-tracer`의 `[layout]` 줄과 같은 꼴, 보고 전용).

**제품 쪽 발견.** 없음. 대체 읽기는 Review-fix W 의미 2·4대로 동작했다(`crates/web/src/attention.rs:1125-1135` 타이머, `:1049-1052` `spoken`, `:1226` `FIRST_FRAME_WAIT_MS`): 프레임 없이 약 3.05 s 뒤 최소 null 읽기 1개, 그 뒤 온 프레임의 cursor로 정확히 1개, 동시 최대 1(300 ms 묶음 시간은 재지 않음).

**실행 환경·끝 상태.** 시작 `df -h /mnt/build` 128G 남음(87 %, ≥ 40G라 prune 안 함), 끝 100G(90 %). e2e·compose는 한 번에 하나, 매 실행 뒤 narrow 스크립트가 `down -v`; 끝: `docker compose ls -a` 빈 목록, `ideapot-32-pg186`만 동작, `ls target` 실패, `crates/web/src/attention.rs` sha256 `258695a3…d661`(`w2/backup/repo.sha256` OK), 커밋 없음.

### attention-surfaces:228 (Turso) — 시험 쪽 경쟁: 프레임이 처음 적용한 attention 읽기가 이미 변경을 담음 (e2e 작업자 E, 2026-11-24)

**바꾼 파일.** `e2e/attention-surfaces.spec.ts`만 — import에 `attentionText`, `surfacesFixture`에서 `officialTopic` 직후·첫 CLI 기록 앞에 `await attentionText(observer)`와 그 주석, fixture 문서 주석과 `SurfacesFixture.seenBefore` 주석. 단언·한도·시험 순서 그대로, 고정 대기 없음. 제품 코드·`support.ts`·README 변경 없음(시험 수 그대로 267; 시험 줄은 `:195` → `:201`). 로그·백업·가드 `/tmp/ideapot-1313/flake228/`.

**알림 줄이 생기는 조건(코드).** 사안 프레임은 새로 *적용한* attention 읽기마다 `announce`(`crates/web/src/attention.rs:321-356`)를 한 번 부른다(`use_topic_attention_from` `:1374-1386`): 프레임의 첫 적용 읽기(`seen == None`)는 아무것도 알리지 않고 그 키를 모두 본 것으로 두며, 뒤 읽기는 처음 보이는 즉시 알림 항목 중 가장 새 것 하나를 알린다(`seen`은 적용 때만 커짐). 읽기는 `use_panel_read_while`(`crates/web/src/topic_frame.rs:612-697`)의 `use_resource`라 적용 가능한 live 변경이 올 때마다(최소 cursor가 바뀜) 진행 중인 run을 버리고 다시 시작하고, `read_topic_attention`(`attention.rs:1283-1292`)은 최소가 있으면 매번 300 ms 기다린 뒤 묻는다(impact 첫 방문의 읽기도, 그 전에 그 사안의 알림이 있었으므로). 버려진 run의 답은 브라우저와 Playwright `waitForResponse`에는 오지만 프레임에 적용되지 않는다. Turso 조합은 changefeed가 없어 CLI(프로세스 밖) 기록의 알림이 250 ms reconcile 폴로 온다(`crates/server/src/sse/mod.rs:36`, `crates/server/src/main.rs:255-258`) — commit에서 브라우저 도착까지 최대 약 250 ms; PG는 changefeed로 곧바로.

**메커니즘.** fixture는 세 페이지를 impact 영역에 둔 뒤(프레임의 attention 읽기가 *시작*될 뿐) CLI로 material·claim 둘·dispute(`RelateClaim`)를 기록하고, `disputed`(observer의 `ready` 답 중 dispute를 담은 첫 것)를 기다린 다음 `ReviseMaterial`을 기록한다. 시험은 "그 답이 왔다"를 "프레임이 그 읽기를 적용했다"로 여겼다(`seenBefore`). 실패 순서: (1) observer 프레임은 impact 첫 방문 읽기의 300 ms 묶음 중에 첫 기록의 알림을 받아 다시 시작 — 적용한 읽기 없음; (2) 다시 시작한 run 하나가 `RelateClaim` commit 뒤·그 알림 도착 전에 나가 dispute를 담은 답을 받음 → `disputed` 풀림; (3) 곧 그 알림이 와서 run을 다시 시작 → 그 답은 버려짐; (4) 시험은 곧바로 `ReviseMaterial` → 그 알림들이 다시 시작을 이어감; (5) 프레임의 첫 적용 읽기 = dispute와 변경을 함께 담은 읽기 → 알림 없음, 그 뒤 읽기에는 새 항목 없음 → 이 문서의 알림 기록 `[]`(실패 출력 그대로 — dispute의 알림도 없음).

**증거 — 실패한 실행(13.13 final-turso2 #53).** 앱 로그 `/tmp/ideapot-1313/final-turso2/app.log`(ANSI 제거본 `flake228/t2.log`; 요청 완료 시각만 있고 주체는 SSE 줄에만 — observer `01a20fac-25bf-…`, owner `01a20fac-25a2-…`). 시험 53의 끝 = 22:32:11.6–26.5의 15 s 조용한 구간(`expect.poll` 15 s) 뒤 세 SSE disconnect. 그 앞(officialize 22:32:10.470 기준 +s): +0.208/+0.258/+0.308 세 페이지 impact 첫 읽기(`goToArea`) → +0.439 첫 알림 tick(workbench·own_shares 읽기 = material) → **+0.569 attention 답 1개** — 변경 전의 유일한 attention 답이므로 `disputed`를 푼 답이며, 같은 10 ms 안에 다음 tick의 impact·workbench·own_shares 읽기 8개가 끝남(그 알림이 attention 요청이 나간 때와 거의 같이 도착) → +0.69–0.73 tick(understanding·agreement 읽기 포함 = revision이 연 재고려·이해 확인 무효가 이미 알려짐)·+0.83 tick → +1.009·+1.013·+1.136 attention 답 3개 → 끝. 세 페이지 합 attention 답 4개, 기록과 revision이 **한 묶음**. 같은 순번의 통과 실행(final-turso1 21:31:07.882): attention 답 9개, 묶음 둘(+0.5–0.7 기록 → +0.9–1.0 attention 답 = dispute 읽기 적용 → +1.1–1.2 revision → +1.4… attention). 아래 수정 전 단독 60회도 모두 두 묶음 꼴, 창의 attention 답 7–12개(최소 7). 실패 실행만 `disputed`가 프레임이 버린 이른 답으로 풀려 revision이 첫 묶음에 붙었다 — 위 순서와만 맞는다. 분석 `flake228/windows.py <app.log> [시각]`(officialize마다 3 s 창: 마지막 impact 첫 읽기, workbench tick, attention 답 시각).

**질문별 판정.** (a) 맞음 — 단 "첫 읽기가 끝나기 전"이 아니라 "프레임이 *적용*한 첫 읽기가 변경 뒤"; 시험은 첫 읽기·첫 프레임 어느 것도 기다리지 않았다. (b) 아님 — impact 본문(`impact_review.rs:656`)은 +0.3 s에 붙어 떨어지지 않았고, 알림 줄이 빈 것은 첫 적용 읽기가 알리지 않아서다(기록기는 그대로). (c) 13.13의 single-flight·epoch 버림은 홈 hook(`attention.rs:990-1260`)뿐이고 사안 프레임은 restart 방식 그대로 — 버려진 답의 항목은 `seen`에 없으므로 다음 적용 읽기가 알린다; 알림을 잃는 것은 그 읽기가 프레임의 *첫* 적용일 때뿐이라 13.13 수정의 결과가 아니다(12.25 수정 전에도 남). (d) 위 증거.

**분류.** 시험 쪽 경쟁(H3) — I/O 행 "단독 통과 … 기록기 사각 … 강제로 그 순서를 만들면 실패". 제품 회귀 아님(13.13은 사안 프레임 코드를 바꾸지 않음).

**수정.** `surfacesFixture`(`attention-surfaces.spec.ts:91-96`): `officialTopic` 직후, 어떤 기록보다 앞에 `await attentionText(observer)` — observer의 impact attention 부분이 보이고 "Loading attention items…"가 없음 = 프레임이 첫 읽기를 적용함(`attention.rs:806-862`; 목록이 있으면 로딩 줄이 없음). 그 뒤로는 어느 답이 버려지거나 합쳐져도, 변경의 가장 새 알림 항목을 처음 담은 적용 읽기가 그것을 알린다: 가장 새 것은 그것을 담은 어느 부분집합에서도 가장 새 것이고, 버려진 dispute 답 때문에 프레임의 새 항목에 dispute가 더해져도 그것이 변경보다 오래라 시험의 `newest`는 같다. `attention-list.spec.ts`의 `topicAttention`(읽기 + 그려진 설정 줄)과 같은 "행동 전에 프레임이 목록을 적용함" 전제. 같은 꼴 조사(`rg -n "announced\(" e2e/*.spec.ts`): `attention-list.spec.ts:88-228`은 기록 전에 페이지마다 `topicAttention`(전제 있음), `attention-surfaces.spec.ts`의 `:545` 시험 끝 단언들은 프레임이 이미 여러 읽기를 적용한 뒤 — 고칠 곳 없음.

**G-T 가드**(백업 `flake228/backup/attention-surfaces.spec.ts.fixed`, `fixed.sha256` = `96716187…a1aa8`; 가드 사본 `flake228/guard/attention-surfaces.guard.spec.ts`, 수정 전 트리와의 diff `guard/guard.diff`): 수정 전 파일에 가드만 넣음 — observer 페이지의 사안 범위 attention 읽기 답을 route에 붙잡아(`route.fetch` 후 gate) 서버 답에 변경(재고려 사유)이 처음 보일 때 모두 놓고, dispute는 서버 답에 보이면 안다(`disputed` 대신); 고정 지연·한 번만 거는 route 없음. 모드 둘, 각각 :201 시험의 알림 단언까지: `unfixed` = 대기 없이 `officialTopic` 전부터 붙잡음(경쟁 강제), `fixed` = 수정의 `attentionText` 대기 뒤부터 붙잡음. 실행 `flake228/run.sh turso g1-turso "attention-surfaces.spec.ts -g GUARD --repeat-each 3"`(23:30–23:44 UTC, 앱 이미지 재빌드 약 12분 포함) exit 1 = `3 failed / 3 passed (1.5m)`: `unfixed` 3/3 실패, 모두 실패 실행과 같은 꼴 — 알림 단언에서 `Received array: []`, 가드 로그 `items drawn; announced so far []; line ""`(변경 항목은 impact에 그려졌고 알림 줄은 비어 있음; 붙잡힌 답 둘 `dispute=true change=false`, `dispute=true change=true`를 함께 놓음); `fixed` 3/3 통과, 놓은 직후 `announced so far ["New for you: Changes that affect you — …"]`. 로그 `flake228/g1-turso/run.log`, 실패 트레이스 `g1-turso/pw-out/attention-surfaces-GUARD-u-…`(풀어 둔 것 `flake228/tr-g1/`). 복원 `cp -p` → `sha256sum -c fixed.sha256` → `e2e/attention-surfaces.spec.ts: OK`.

**재현 수(`flake228/run.sh <pg|turso> <이름> "<인자>" [부하]` = narrow와 같은 compose + `--trace retain-on-failure --output /pwout`, 앱 로그 저장, 매번 `down -v`; 부하 = 호스트 `yes > /dev/null` 24개(32 CPU), 실행 뒤 kill).**

| 트리 | 백엔드 | 인자 | 부하 | 결과 | 시각(UTC) | 디렉터리 |
|---|---|---|---|---|---|---|
| 수정 전 | Turso | `:195 --repeat-each 15` | 24 | 15 passed (3.0m), exit 0 | 23:00–23:03 | `r1-turso-load/` |
| 수정 전 | Turso | `:195 --repeat-each 45` | 24 | 45 passed (9.8m), exit 0 | 23:04–23:14 | `r2-turso/` |
| 수정 전 | PG | `:195 --repeat-each 60` | 24 | 60 passed (14.2m), exit 0 | 23:15–23:29 | `r3-pg/` |
| 가드 | Turso | `-g GUARD --repeat-each 3` | 0 | unfixed 3/3 실패, fixed 3/3 통과, exit 1 | 23:30–23:44 | `g1-turso/` |
| 수정 뒤 | Turso | `:201 --repeat-each 20` | 24 | 20 passed (4.2m), exit 0 | 23:56–00:01 | `a1-turso/` |
| 수정 뒤 | Turso | 파일 전체 | 0 | 3 passed (37.2s), exit 0 | 00:01–00:02 | `a2-turso-file/` |
| 수정 뒤 | PG | `:201 --repeat-each 10` | 24 | 10 passed (2.5m), exit 0 | 00:02–00:05 | `a3-pg/` |
| 수정 뒤 | PG | 파일 전체 | 0 | 3 passed (40.6s), exit 0 | 00:05–00:06 | `a4-pg-file/` |

수정 전 단독에서는 Turso 0/60, PG 0/60 — 실패는 전체 실행의 타이밍(첫 기록 알림이 프레임의 첫 읽기 묶음 안에 오고, 이른 dispute 답 뒤 revision이 곧바로 이어짐)에서만 났고(Turso 전체 실행 중 12.25 게이트 첫 실행과 13.13 final 두 번째; final 첫 번째·A 배치는 통과, PG는 늘 통과), 트레이스는 가드의 강제 실패로 얻었다. 수정 뒤 Turso 창(`windows.py a1-turso/app.log`): 20회 모두 세 페이지의 attention 첫 답 셋이 +0.41–0.67에 끝난 뒤에야 첫 기록 tick(+0.8–0.9) — 프레임이 기록 전에 첫 읽기를 적용한다. (가드 실행의 테스트 구간은 23:42:18–23:43:54, 그 앞 23:30부터는 이미지 재빌드.)

**정적.** `npm --prefix e2e run check:helpers` exit 0 `0 violations in 85 spec files`; `check:helpers:self-test` exit 0 `self-test ok: R1-R8 …`; `report:self-test` exit 0 `self-test ok`(`flake228/static-helpers.log`); `tsc --noEmit`(C1과 같은 설정) `attention-surfaces.spec.ts` exit 0(가드 사본도 같은 설정으로 exit 0); dummy env `--list --output=/tmp/ideapot-1313/flake228/pw-list` exit 0 `Total: 267 tests in 85 files`(`flake228/list.log`; 이 시험은 `attention-surfaces.spec.ts:201:5`).

**제품 쪽 발견(바꾸지 않음 — B10, 새 엔트리 후보).** 사안 프레임의 attention 읽기는 홈의 D1 이전 꼴 그대로다: 적용 가능한 live 변경마다 진행 중인 run을 버리고(`topic_frame.rs:634-669`) 매번 300 ms 기다린 뒤 다시 묻는다(`attention.rs:1287-1290`, 프레임의 첫 읽기 포함 — `topic_frame.rs:711-728`의 사안 읽기는 "첫 읽기는 곧바로"인데 이것은 아님). 그래서 기록이 약 300 ms보다 촘촘히 이어지는 동안(Turso의 프로세스 밖 기록은 250 ms tick으로 옴) 프레임은 읽기를 하나도 적용하지 못해 "Loading attention items…"에 머물고(실패 실행: impact를 연 뒤 약 0.7 s 이상), 그동안 생긴 항목은 첫 적용 읽기에 들어가 알려지지 않는다(`announce`의 첫 읽기 규칙). 설계상 의미(첫 목록은 알리지 않음)와 어긋나지는 않으나 굶김은 D1 밖 live 읽기 hook 후보(Design Notes "문서"의 사안 프레임 읽기)에 측정 근거로 더할 만하다. 13.13 수정의 결과는 아니다.

**실행 환경·끝 상태.** 시작 `df -h /mnt/build` 311G 남음(67 %), 끝 264G(72 %) — prune 안 함. e2e·compose는 한 번에 하나(가드와 수정 뒤 첫 실행은 앱 이미지 재빌드 각 약 12분 — `e2e/`가 빌드 문맥에 들어감), 매 실행 뒤 `down -v`; 끝: `docker compose ls -a` 빈 목록, `ideapot-32-pg186`만 동작, `ls target` 실패, `e2e/attention-surfaces.spec.ts` sha256 `96716187…a1aa8`(`fixed.sha256` OK), `e2e/support.ts` 변경 없음(sha256 `6fb9f8b5…bc1` 그대로), 커밋 없음. `e2e/test-results/`(gitignore, 22:55 UTC 소유 root)는 이 작업 전 final-turso2 단독 실행의 것이라 그대로 둠.

### 문서 (D)

- 문서 (D): README/CONVENTIONS/deferred-work 갱신 — README e2e 규칙(본문은 술어 안에서만, 홈 목록 live 읽기, 알림 시험 전제), CONVENTIONS live 읽기·e2e 규칙, deferred-work 새 절(발견·변경·결과·후보 (i)–(ix)). 코드·e2e 변경 없음.

## Plan Change Log

- 2026-11-24 (계획 작성): `tickets.py find 13.13`의 `plan` 경로(`story-e2e-15-plan.md`) 대신 오케스트레이터 지시의 `story-e2e-timeout-flakes-plan.md`로 썼다(`ticket: '13'`). 상태 `draft`, STOP S1–S8 미결. 계획 작성은 빌드·시험·docker·e2e를 실행하지 않았고 코드·tickets.toml·epic Notes를 고치지 않았다.
- 2026-11-24 (사용자 결정): 계획 STOP S1–S8을 모두 권장 기본값으로 확정했다 — S1 범위(A+B 항상, 시험 쪽 수정 전부, 제품은 S4만, 13.13 끝까지 뒤 14.2), S2 저장소 밖 증거(`/tmp/ideapot-1313/`), S3 증거 전체 2회·최종 연속 2회 전부 통과·코드 변경 시 재시작·두 번 깨지면 멈춤, S4 `web`의 이중 첫 읽기 제거만(사안 화면도 두 번 읽으면 모든 live 읽기로; 병렬화 없음), S5 남는 PG 시간 초과는 새 제품 성능 엔트리와 그 뒤의 D·13.8, S6 가드 + `--repeat-each 10`·제품 수정 가드 + 무거운 persona 전후 수치 + 3회 연속 통과, S7 느린 읽기 예산은 후보만, S8 격리·재시도 없음. 결정을 frozen 블록 "사용자 결정"에 적고 STOP 절을 닫았으며 위험 (3)의 열린 판단을 S3 규칙으로 바꿨다. 상태 `ready-for-dev`.
- 2026-11-24 (증거 뒤 사용자 결정): A0·A1(PG ×2)과 계획 밖 A1b(계측 PG ×1, 트레이스)를 마쳤다 — #177·#199는 3/3, #255는 2/3 같은 위치에서 실패, 새 시험 쪽 경쟁 #60. 결정 D1(제품 수정 = `use_home_attention` single-flight + trailing 1, 이중 첫 읽기 제거, 회귀 e2e와 가드; 다른 live hook은 후보만 — S4의 "모든 live 읽기로 넓힘"은 쓰지 않음), D2(서버 쪽 홈 읽기 비용은 새 성능 엔트리 후보, PG 시간 초과가 남으면 S5), A2·A3 건너뜀을 frozen 블록 "사용자 결정"에 적었다. Implementation Notes에 증거 요약·B 분류표·가설 최종 판정을 적고 A0/A1/A1b/B를 완료, A2/A3을 건너뜀으로 표시했으며 C1(#60 `attentionRead`), C2(D1), C-M(계측 PG 1회), D, 경계·B-항목(B10·B11)·Design Notes·Verification을 고쳤다. 상태 `ready-for-dev` 유지.

## Review Triage Log

## Design Notes

**가설과 판별 예측.** A의 수집은 이 예측을 가르도록 짰다.

- **H1 제품 지연(PG 직렬화).** 홈 읽기가 사안 수 × barrier 트랜잭션이고, PG의 모든 projection 읽기와 commit이 배타 advisory 잠금 하나를 나누며, 기다리는 트랜잭션이 5개 pool 연결을 쥔다. 예측: 실패가 실행 뒤쪽(사안 많은 persona)에 몰림; PG에만(또는 PG가 훨씬 많이); 실패 구간에 PG 로그의 `still waiting for ExclusiveLock on advisory lock` 줄·느린 `pg_advisory_xact_lock`과 긴 `read_attention_reflected`가 겹침; 실패한 `goto`의 문서·자산 요청 `duration_s`가 15 s 근처이거나 아예 끝나지 않음; A3(i)에서 N이 크면 단독으로도 재현.
- **H2 이중 첫 읽기.** 문서 적재마다 `Resync`가 진행 중인 첫 읽기를 버리게 해 서버 일을 두 배로 만든다(홈은 측정됨, 사안 화면은 [INFERENCE]). 예측: A3(iii)에서 변경 없는 문서 하나당 같은 읽기 요청 2개.
- **H3 시험 쪽 경쟁.** 예측: 실패가 순번·백엔드·부하와 무관; 코드에 경쟁 모양; 강제 재현 가능. `attention-surfaces:228`은 기록기가 처음 본 요소의 글을 알림으로 치지 않는 사각이 후보(DW :716 [추정]).
- **H4 환경.** 예측: 실패 시각의 loadavg·다른 프로세스, 서버 쪽 지연 없음.
- **H5 콜드 스타트, H6 공용 fixture.** 예측: 순번 첫머리, 또는 앞선 스펙이 바꾼 공용 상태(질문 한도, 알림 설정, `sharing-defaults` 프로젝트 의존 — `playwright.config.ts` projects).
- 판별의 핵심: 시드가 결정적이라 Turso도 같은 persona 크기를 갖는다. 같은 순번에서 Turso가 통과하고 PG만 실패하면 "사안 수" 자체보다 PG 직렬화(barrier·pool)를 가리킨다.

**제품 수정 후보와 증거 문턱(DP1 입력).**

| 후보 | 어디 | 기대 | 문턱·위험 | 기본 |
|---|---|---|---|---|
| **P1 = D1 홈 읽기 single-flight + trailing 1** | `web`(`use_home_attention`만) | 페이지당 동시 홈 읽기 ≤1, 버려진 읽기 0, 이중 첫 읽기 없음 | 증거: A1b 트레이스(#177 5개·#255 4개·#199 2개 동시 대기). AD-13: 화면에 적용되는 읽기는 그 읽기가 요청한 최소 이상을 반영하고(서버 `reflected` 그대로), 마지막 live 변경 뒤에는 반드시 그 cursor를 최소로 하는 읽기가 한 번 나간다(변경 유실 없음). cursor가 불투명(`cursor.rs`)해 클라이언트 비교는 안 함. 첫 읽기: 라이브 연결의 첫 프레임(`Resync`)이 오기 전이면 그 프레임을 기다렸다 그 cursor로 한 번(연결이 실패·끊기면 최소 없이 한 번 — 지금 동작), 이미 진행 중이면 trailing으로 합침 | **13.13 안(D1)** |
| P2 사안별 읽기 병렬화 | `application` attention `:295` | Turso에서만 이득 | PG는 배타 barrier가 직렬화하므로 이득이 없고 동시에 쥐는 pool 연결만 늘려 H1을 악화 [INFERENCE] | **하지 않음** |
| P3 여러 사안 한 번에 읽는 스냅샷·사안별 범위 질의 | 새 port 메서드 + PG·Turso·memory adapter | barrier 획득 3N → 1 | 새 계약·conformance 세 backend, 긴 단일 barrier 구간이 commit을 막음 | 새 엔트리 후보 |
| P4 읽기에 공유 잠금(`pg_advisory_xact_lock_shared`, 따라잡기·commit만 배타) | PG adapter | 읽기끼리 동시 | AD-2 commit 경계·projection 따라잡기 정확성, 13.6 advisory-lock 설계와 겹침 — 아키텍처 결정 | 새 엔트리 후보 |
| P5 앱 pool 크기 설정화 | `server/main.rs:185` | 세션 확인 굶김 완화 | 직렬화는 그대로 — 지연 숨김에 가까움; 운영 envelope(엔트리 11)의 설정 | 새 엔트리 후보(엔트리 11과 함께) |
| P6 `events` 인덱스(`ArtifactLinkedToTopic`) | 마이그레이션 | 큰 원장에서 스캔 감소 | 12.25 EXPLAIN에서 지금 크기는 0.67 ms — A1 PG 느린 문장 로그가 이 질의를 보일 때만; 새 스키마 = B1 | 새 엔트리 후보 |

**P1 = D1 동작과 시험(이름은 plan-only).** 상태: 진행 중 여부 + "다시 읽기 필요"(가장 새 최소 cursor). 시작 조건(live 최소 변경, `revision`, `Read again`): 진행 중이 아니면 300 ms 묶음(`:1006` 그대로) 뒤 한 번 읽음; 진행 중이면 표시만 갱신. 읽기가 끝나면 결과를 적용하고(`live.applied`는 지금처럼), 표시가 있으면 그것을 지우고 그 최소로 한 번 더(다시 300 ms 묶음). `read_reflected`의 `Pending` 재시도(250 ms)는 한 비행 안이라 동시 수를 늘리지 않음. 홈을 떠나면 진행 상태는 버린다(다음 방문의 첫 읽기 규칙). 단위(`crates/web/src/attention.rs` `#[cfg(test)]`, 가짜 읽기·가짜 live로): `the_home_list_has_at_most_one_read_in_flight`(진행 중 변경 3번 → 추가 요청 0, 끝난 뒤 정확히 1번, 그 최소 = 마지막 cursor), `a_change_after_the_read_reads_once_more`(끝난 뒤 변경 → 1번), `the_first_home_read_waits_for_the_connect_resync`(첫 프레임 전 요청 0, 뒤 1번 그 cursor; 연결 실패 → 최소 없이 1번), `read_again_during_a_read_is_a_trailing_read`. e2e(`attention-list.spec.ts` 새 시험, `support.ts` helper로): 홈 읽기 응답을 시험이 붙잡은 채(`page.route`로 잡아 두고 시험이 명시적으로 풀어 줌 — 고정 지연 아님) 다른 구성원이 CLI로 세 번 기록 → `page.on("request"/"requestfinished"/"requestfailed")`로 센 대기 중 범위 null POST 최대 1, 같은 페이지에서 다른 주소로 `goto`가 15 s 안에 끝남(되돌린 코드에서는 대기가 쌓여 실패), 풀어 준 뒤 다시 읽기 정확히 1번·목록이 마지막 기록의 항목을 보임; 변경 없는 홈 방문 = 읽기 1번.

**분류 근거 수집 형식(A의 Notes 표).** 실행 | 백엔드 | 순번/전체 | 시험(파일:줄) | 결과·시간 | 실패 단계(오류 문맥의 줄) | 실패 구간 앱 요청 상위 3(`url.path`, `duration_s`) | PG 잠금 대기 줄 수·최장 | persona 사안 수(owner/observer/consultant) | loadavg 1분 | 단독 재실행 | 분류.

**범위(13.13 안 / 밖).** 안: A·B 전부, 시험 쪽 수정 전부(목록 + A에서 나온 새 시간 초과 중 시험 쪽인 것), S4가 허락한 제품 수정(P1), 그 가드·문서. 밖(새 엔트리 후보, deferred-work에 적고 엔트리 생성은 오케스트레이터): P2–P6, 홈 attention 읽기의 사안 수에 대한 성능 목표 자체, 보고 전용 "느린 읽기" 예산(S7), 목록 밖 플레이크 중 제품 결함으로 밝혀진 것.

**결정 지점.** DP1: 끝남(결정 D1·D2). DP2(C-M 뒤): #177·#199·#255 중 하나라도 PG에서 다시 실패하면 멈추고 질문(B11) — 기본 경로는 S5(D2의 새 성능 엔트리가 D와 13.8을 막음). DP3(D 실패): S3·B8.

**가드(제거 → 실패 → 복원).** 백업 `/tmp/ideapot-1313/backup/`, `fixed.sha256`, 복원 뒤 `sha256sum -c`. G-T(#60): `attentionRead`를 옛 모양(술어 뒤 `response.text()`)으로 되돌리고, 가드 실행 동안만 술어가 받아들인 직후 페이지를 다른 주소로 옮기는 순서를 넣은 시험 사본(저장소 밖)으로 실행 → `No resource with given identifier` 실패 관찰; 수정 복원 → 통과. G-P1: `use_home_attention`을 옛 `use_resource` 재시작으로 되돌림 → 단위 시험 넷 중 single-flight·trailing 시험과 e2e 새 시험(동시 대기 >1, `goto` 시간 초과 또는 단언 실패) 실패 관찰; 복원 → 통과.

**문서.** `deferred-work.md` 새 절 "Deferred from: epic-pilot-readiness 13 e2e timeout flakes (날짜)": 분류표 요약과 로그 위치(`/tmp/ideapot-1313/…`는 지워질 수 있으므로 수치를 본문에), 받쳐진·반박된 가설, 새 엔트리 후보 — D2의 서버 쪽 홈 읽기 비용(P3 여러 사안 한 번 읽기, P4 공유 잠금, P5 pool, P6 인덱스 — A1b 수치와 함께), D1 밖의 live 읽기 hook(`home.rs:151-161`, `expert_records.rs:770/1011`, 사안 프레임 읽기 — 같은 "끝나지 않은 요청을 남기고 다시 보냄" 꼴 여부는 미측정), 버려진 요청의 서버 계속 계산 여부(#199 미설명 부분)와 요청 시작 로그 부재, 보고 전용 느린 읽기 예산(S7); 그리고 DW :672 끝 문장, :716 (k), :724의 처리 결과를 가리키는 줄(원문은 지우지 않고 "→ 13.13: …"를 덧붙임); 회고 A5 처리 상태 한 줄. `README.md` e2e 단락(:1314-1321 근처): 시간 초과 분류 절차(단독 1회 재실행, 한도·재시도 금지)와 홈 목록 읽기 single-flight 한 문장, 새 시험으로 바뀐 `--list` 수치. CONVENTIONS: "App shell" :256-262 근처 live 읽기 문장 옆에 "홈 목록 읽기는 한 번에 하나, 진행 중 변경은 끝난 뒤 한 번 다시 읽음"을 한 문장으로(공용 규칙은 바꾸지 않음). 이 계획의 Notes·Plan Change Log. epic Notes의 Decision 줄과 tickets.toml(새 엔트리, `after` 변경)은 오케스트레이터 몫.

**규모.** `oversized` — 남은 전체 e2e: C-M 1 + D 4(실패 시 더); 코드 변경은 web 한 hook(약 100–200줄 + 시험), e2e helper 한 곳과 새 시험 하나.

## Verification

메인 검증자가 배치 끝마다 실행한다. A8 preflight(`RUST_LOG=debug` → `env -u RUST_LOG`, `RUST_BACKTRACE`, `RUSTFLAGS`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*` 없음, `df -h /mnt/build`(부족하면 `skill://mnt-build-maintenance`), `pgrep -a 'cargo|rustc'`·`docker ps`로 다른 실행 없음, `docker ps --filter name=ideapot-32-pg186`, `test ! -e target`)를 Notes에 적고, 첫 코드 변경 전 `git rev-parse HEAD`를 `baseline_revision`에 적는다. 로그는 `/tmp/ideapot-1313/<stage>/`, 파이프에는 `set -o pipefail`, 원래 명령의 종료 코드를 적는다.

**Commands:**

- A(끝남): `/tmp/ideapot-1313/run-full.sh pg <n>`, 계측 `/tmp/ideapot-1313/run-instr.sh` -- 산출물 `a1-pg/`, `a2-pg/`, `a3-pg/`.
- 분류 재실행(시간 초과 하나마다 한 번): `/tmp/ideapot-e2e-narrow.sh <backend> "<spec>"` -- `exit=` 값을 표에.
- C-M: `/tmp/ideapot-1313/run-instr.sh`(A1b와 같은 계측, 새 출력 디렉터리 `cm-pg/`) -- #177·#199·#255·#60 통과, 앱 로그 `read_attention_reflected` 완료 수·≥8 s 수의 A1·A1b 대비 표, 실패가 있으면 그 트레이스의 대기 요청 목록.
- C1 정적: `npm --prefix e2e run check:helpers`, `check:helpers:self-test`, `report:self-test` -- `0 violations in 85 spec files`, self-test ok; 바꾼 스펙 `tsc --noEmit`(12.25와 같은 설정) -- 오류 0; dummy env `--list` -- `Total: 265 tests in 85 files`(바뀌면 README와 함께).
- 반복 입증(S6): `/tmp/ideapot-e2e-narrow.sh <backend> "<spec>:<line> --repeat-each <N>"` -- 모두 통과.
- C2 배치(모두 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`): `cargo fmt --check`; `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`; `cargo test -p ideapot-web --features server --lib -- attention live_updates home`(새 시험 넷이 `running` 목록에), 그다음 `cargo test -p ideapot-web --features server --lib` 전체; `cargo xtask experience-check`와 `--self-test` -- 모두 0·경고 0. 그다음 e2e narrow(PG·Turso, 하나씩): `attention-list.spec`, `attention-surfaces.spec`, `live-updates.spec`, `topic-screen.spec`, `experience-gate.spec`, `work-mode.spec`, `overview-decision-usability.spec`, `invariant-impact.spec`, `client-relay-attention.spec`, `app-shell.spec` -- 각각 `exit=0`.
- 전체 게이트(코드를 바꾼 경우, 최종 트리): `LOG_DIR=/tmp/ideapot-1313/gates STAGES="fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license" /tmp/ideapot-32-gates.sh` -- `summary.tsv` 모두 0.
- D(같은 트리, 사이에 코드 변경 없음, 측정 override 없이): `LOG_DIR=/tmp/ideapot-1313/d1 STAGES="e2e_pg e2e_turso" /tmp/ideapot-32-gates.sh` 뒤 `LOG_DIR=/tmp/ideapot-1313/d2 STAGES="e2e_pg e2e_turso" /tmp/ideapot-32-gates.sh` -- 네 실행 모두 전부 통과(S3), 목록 스펙 시간 초과 0; 각 실행 동안 부하 표본(셸 루프) 저장.
- 가드: Design Notes "가드" -- 실패 관찰 로그와 `sha256sum -c` OK.
- 끝: `test ! -e target`; `git diff --name-only <baseline_revision>`와 추적 안 된 새 파일이 소유 목록과 이 계획뿐(작성 때 이미 있던 사용자 변경 `docs/devcontainer-host-browser.md`는 이 엔트리 것이 아니며 건드리지 않음); `git diff --name-only <baseline_revision> -- crates/domain crates/wire crates/server crates/adapters crates/kernel migrations` 빈 출력(S4가 넓히지 않은 한); golden `.hex` 변경 0; `rg -n 'serde_json::Value|#\[allow' $(git diff --name-only <baseline_revision> -- crates)`의 새 줄 0.

**Manual checks:**

- B 표의 각 행에서 로그 경로를 열어 분류 근거(실패 줄, 겹치는 서버·PG 줄)가 실제로 있는지 R이 대조한다.

## STOP 항목

**계획 단계: 닫힘**(사용자 결정 2026-11-24, Plan Change Log). S1–S8의 내용은 frozen 블록 "사용자 결정". 열린 사용자 질문은 없다.

**빌드 중 발견하면 멈추고 보고(괄호 안이 기본값):**

- **B1 — 수정에 wire·이벤트·스키마·마이그레이션·`#[server]` 서명·golden `.hex`, 또는 S4 밖의 crate 변경이 필요하다.** (멈춤 — 새 엔트리 후보.)
- **B2 — 원인이 환경뿐이다**(호스트 부하·동시 빌드·디스크·컨테이너 상태). (멈춤; 코드 변경 없이 실행 규칙과 13.8 runner 조건으로 보고. hosted runner의 부하는 13.8이 확인.)
- **B3 — 새 증거가 A1b 메커니즘과 맞지 않는다**(예: C-M의 실패 트레이스에 대기 중 홈 읽기가 ≤1인데도 같은 꼴로 막힘). (멈춤, 증거와 함께.)
- **B4 — 수정이 단언 약화, 한도·재시도 증가, 고정 대기, 시험 순서·persona 변경 없이는 안 된다.** (멈춤.)
- **B5 — 목록 밖 새 시간 초과.** (같은 규칙으로 분류해 표에 더함 — 기본; 시험 쪽이면 C1에서 고침; 제품 결함이고 S4 밖이면 멈춤.)
- **B6 — D1이 AD-13/AD-15 의미를 바꾼다**(적용되는 읽기가 그 최소보다 앞섬, 마지막 live 변경 뒤 다시 읽기가 없음(변경 유실), 연결 실패 때 첫 읽기가 안 됨, 첫 표시가 측정으로 크게 늦어짐). (멈춤.)
- **B7 — 수정을 입증할 수 없다**(가드로 경쟁을 되살릴 수 없고 `--repeat-each`가 수정 없이도 통과). (멈춤, 증거와 함께 — 그 수정을 넣을지 사용자 결정.)
- **B8 — D가 두 번 깨진다**(S3). (멈춤, 새 실패의 분류와 함께.)
- **B9 — 실행 규칙을 지킬 수 없다**(`/mnt/build` 부족, compose 프로젝트 겹침, `ideapot-32-pg186` 꺼짐). (멈춤; 디스크는 `mnt-build-maintenance`, 컨테이너는 재기동 뒤 그 단계만 다시 — 12.x 선례.)
- **B10 — D1을 하려면 다른 live 읽기 hook(`home.rs`, `expert_records.rs`, 사안 프레임), `live_updates.rs`의 공용 동작, server·application 변경이 필요하다.** (멈춤, 질문.)
- **B11 — 홈 수정 뒤에도 C-M 또는 D에서 #177·#199·#255가 실패한다**(특히 #199의 설명되지 않은 서버 쪽 부분). (멈춤, 질문 — 기본 경로는 S5: D2의 새 성능 엔트리가 13.13의 D와 13.8을 막음.)

**위험.** (1) 측정 비용: 남은 전체 e2e 최소 5번(C-M 1 + D 4), 실패하면 더 — 한 checkout 직렬 규칙 때문에 다른 엔트리의 e2e와 겹칠 수 없다. (2) C-M의 계측(트레이스·표본기)이 시간을 6–8 % 늘리고 #60 같은 경쟁을 만들 수 있다 — D는 계측 없이 돌린다. (3) 목록의 work-mode:94–303·expert-request:254·workbench-forms:65는 세 PG 실행에서 재현되지 않았고 Turso는 측정하지 않았다 — D에서 나오면 같은 규칙으로 분류한다(B5·B8). (4) D1은 홈 목록의 첫 표시를 라이브 연결의 첫 프레임까지 늦춘다(측정 약 0.3 s) — B6과 e2e narrow 넓게(PG·Turso). (5) #199의 60 s는 수치로 설명되지 않았다 — D1로 사라지지 않으면 B11 → S5로 13.13과 13.8이 새 엔트리를 기다린다. (6) 다른 live 읽기 hook도 같은 꼴일 수 있지만(D1 밖) 측정하지 않았다 — 거기서 비슷한 실패가 나오면 B10. (7) "호스트당 6 연결"은 트레이스의 요청 수로 일관될 뿐 브라우저 소켓 풀을 직접 보지 않았다 [INFERENCE] — e2e 새 시험의 `goto` 단언이 그 결과(막히지 않음)를 직접 확인한다.

**의존 이름(모두 확인(HEAD) `7b79782`; plan-only는 표시).**

- e2e: `playwright.config.ts:13-16`; `support.ts` `homeReady :232`, `signOut :254`, `submitLogin :411`, `signIn :419`, `openDecision :453`, `goToArea :465`, `attentionRead :2629`, `recordAnnouncements :2668`, `announced :2683`; 스펙 줄은 Code Map 표.
- application: `services::attention::{read_reflected :268, read_topic :370, member_snapshot :386, read_topic_once :403, TOPIC_READ_ATTEMPTS :60}`.
- adapters: `pg::topic_store::{begin_topic_projection_read :1624, commit :435, workbench_snapshot :1863, topic_access_snapshot :1807, notification_policy_snapshot :1955, list_topics :1760}`, `pg::ledger::PG_ADVISORY_LEDGER_BARRIER :102`, `turso::topic_store::{workbench_snapshot :889, catch_up_topic_projections(barrier :71)}`, `cursor.rs`.
- server: `main.rs:184-186`(pool 5), `compose_pg :73`, `auth::authenticate_request :106`(`sessions.resolve :123`), `sse/mod.rs:271-274`(첫 프레임 `Resync`).
- web: `attention::{read_attention_reflected :115, use_home_attention :994}`, `live_updates::{LiveState::minimum :18, use_minimum :52, reflected :87, read_reflected :107}`.
- 저장소 밖: `/tmp/ideapot-e2e-narrow.sh`, `/tmp/ideapot-32-gates.sh`, `/tmp/ideapot-125-measure/{repeat.sh, drive.sh, measure.spec.ts}`(본뜰 선례).
- plan-only: `/tmp/ideapot-1313/{run-full.sh, heavy.sh, pg-measure.yml, analyze.mjs, order.txt, backup/}`, `attention::tests::{a_home_visit_reads_once_across_the_connect_resync, …_a_later_change_still_reads_again}`.
