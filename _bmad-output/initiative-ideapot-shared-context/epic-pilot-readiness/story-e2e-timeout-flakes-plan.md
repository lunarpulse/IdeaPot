---
title: 'e2e 15초 타임아웃 플레이크 원인 조사와 수정'
type: 'bugfix'
ticket: '13'
created: '2026-11-24'
status: ready-for-dev
baseline_revision: ''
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
- **경계.** A·B는 저장소 밖(`/tmp/ideapot-1313/`)과 이 계획의 Implementation Notes만 쓴다. C1(시험 쪽)은 B가 시험 쪽으로 분류한 스펙 파일과 그 수정에 필요한 `e2e/support.ts` helper만. C2(제품)는 S4가 허락한 파일만(기본: `crates/web`의 live 읽기 두 곳과 그 시험). 문서는 README·deferred-work·(필요할 때만) CONVENTIONS.
- **같은 강도.** 시험 쪽 수정은 기다리는 조건을 바르게 할 뿐 단언을 줄이지 않는다: 대기 등록은 그 응답을 일으키는 행동 **앞**, 고정 지연 + 한 번만 거는 `route`의 경쟁 금지(DW :672), 구조 선택자는 `support.ts` helper만(`check:helpers` R-규칙), Playwright로는 흘려 보낸 fetch 본문을 읽지 못하므로 AI 질문은 `askSession`/`askDirectly`로(14.1 B3).
- **결과·판정 불변.** 제품 수정은 읽기 횟수·순서·대기만 바꾸고 화면이 보이는 값, AD-8 판정, AD-13(재연결 때 권한·버전부터 다시 확인)과 AD-15(알림 cursor, 재전송) 의미를 바꾸지 않는다. 연결 직후 `Resync` 뒤 화면에 적용되는 읽기는 그 `Resync` cursor 이상을 반영해야 한다.
- **conformance.** adapter·application을 바꾸면(S4가 허락할 때만) memory·PG·Turso conformance transcript가 같아야 한다.
- **실행 규칙.** cargo는 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`로만, 한 checkout에 cargo·e2e·compose 실행은 한 번에 하나, e2e narrow는 `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<스펙 하나>"`(인자 문자열 안에 스펙 **하나**와 그 플래그 — 12.25 `repeat.sh`가 `"<spec> --repeat-each N"`을 썼다), 전체는 `/tmp/ideapot-32-gates.sh`와 `STAGES`, 짧은 마감 없음(전체 e2e PG 약 55분, Turso 약 30분). PG ignored·conformance 단계의 DB는 `ideapot-32-pg186`. 측정·검증 실행 중 호스트에서 다른 docker build·cargo를 돌리지 않는다(work-mode:41 선례, 12.13 refactor-sweep 계획 :173). 끝에 저장소 루트에 `target`이 없다.
- **배치 순서.** A0 → A1(PG ×2) → A2(Turso ×2) → A3(표적 실험) → B → **DP1** → C1 → C2(승인된 것만) → C-M(재현 측정) → D. 한 배치가 끝나야 다음으로 간다.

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

- C1: B가 시험 쪽으로 분류한 스펙 파일, `e2e/support.ts`의 해당 helper(예: `recordAnnouncements` `:2663-2680`·`announced` `:2683-2685`, `signOut` `:254-259`).
- C2(S4 = P1만): `crates/web/src/attention.rs` `use_home_attention` `:994-1011`(과 A3(iii)가 사안 화면 이중 읽기를 보이면 `live_updates.rs` `use_minimum` `:52-`를 쓰는 모든 live 읽기), 그 `#[cfg(test)]` 시험; 회귀 e2e 단언은 홈을 여는 기존 스펙 하나(빌더가 `rg -l "openHome\(" e2e`로 고름).
- 문서: `README.md` e2e 단락(`:1314-1321`, 수치 `265 tests in 85 spec files`), `deferred-work.md` 끝, CONVENTIONS "App shell" `:256-262`(reset 문장 — C2가 범용 hook을 바꿀 때만).

## Tasks & Acceptance

**Execution:** (소유 = 그 배치의 파일만; 한 checkout에 cargo·compose 하나; 배치 중 다른 배치 파일을 건드리지 않음. 역할: 측정·분석 M, e2e 작업자 E, 제품 빌더 W, 문서 D, 검증 V(메인), 리뷰 R — R은 구현자와 다른 모델(13.6 선례: 구현 sonnet-5.5, 리뷰 gpt-6.1-sol edge·gpt-6.1-terra 감사; 실제 배정은 오케스트레이터))

- [ ] **A0 도구 준비** (소유: M — `/tmp/ideapot-1313/`만) -- 저장소 밖 스크립트: `run-full.sh <pg|turso> <n>`(게이트와 같은 명령 `docker compose --profile <p> down -v && docker compose --profile <p> run --rm --build <svc>`, 출력에 `ts '%Y-%m-%dT%H:%M:%.S'` 시각, 끝나면 `down` 전에 앱 로그(`app-e2e`/`app-e2e-turso`)와 PG면 postgres 로그·persona별 사안 수(12.25 `repeat.sh`의 질의를 세 tracer handle로)를 저장); PG 측정 override `pg-measure.yml`(`postgres` 서비스 `command`에 `log_lock_waits=on`, `deadlock_timeout=200ms`, `log_min_duration_statement=250`, `log_line_prefix='%m [%p] '` — 같은 프로젝트 안 설정이라 동시 compose 실행이 아님); 호스트 부하 표본기(`/proc/loadavg`와 `pgrep -a 'cargo|rustc|docker'` 10 s마다, 셸 루프); 분석기 `analyze.mjs`(list 출력의 시험 순번·이름·시간·결과, 실패 시험의 시작·끝 시각, 그 구간의 앱 요청 `duration_s` 상위·PG 대기 줄, 그 시각의 persona 사안 수를 한 표로). 더미 환경 `--list`(12.2 방법)로 실행 순서를 `order.txt`에 — "파일 이름순" [INFERENCE] 확정.
  - 받아들임: 스크립트가 narrow 스펙 하나(`smoke.spec`)로 한 번 돌아 표가 나옴; `order.txt` 265줄; 저장소 `git status` 변화 없음.
- [ ] **A1 PG 전체 ×2** (소유: M) -- `run-full.sh pg 1`, `run-full.sh pg 2`(측정 override 켬, 사이에 `down -v`). 실패한 시간 초과마다 같은 백엔드 단독 narrow 1회(분류 규칙). 결과표를 Notes에.
- [ ] **A2 Turso 전체 ×2** (소유: M) -- `run-full.sh turso 1`, `run-full.sh turso 2`; 같은 분류. PG의 persona 사안 수를 Turso 행에도 쓴다(시드가 결정적이라 같은 시험 순번의 사안 수는 같다 [INFERENCE — A1·A2 시험 수·순서가 같은지로 확인]).
- [ ] **A3 표적 실험** (소유: M — 저장소 밖 진단 스펙, 12.25 `measure.spec.ts` 방식) -- (i) **무거운 persona 재현**: 깨끗한 PG 스택에서 tracer 셋을 멤버로 하는 사안 N개(N = 20, 150, 250 — 250은 A1의 마지막 순번 사안 수에 맞춤) 시드 뒤 목록 스펙을 하나씩 narrow — 시간 초과가 재현되는지, 같은 N에서 Turso는? (ii) **결정 영역 `goto` 비용**: N마다 `goto /topics/<id>/decision`의 문서·자산 요청과 결정 영역 읽기(`read_*`)의 서버 시간을 (a) 한가할 때, (b) 같은 persona의 홈 읽기가 도는 동안 잰다 — "결정 읽기 자체가 커짐"과 "홈 읽기 뒤에 막힘"을 가른다; (iii) **문서 적재당 읽기 수**: 변경 없는 상태에서 홈과 결정 영역 문서 하나가 서버에 보내는 `read_attention_reflected`·`read_topic_*` 요청 수(H2); (iv) PG 로그에 느린 SQL이 보일 때만 그 문장의 `EXPLAIN (ANALYZE, BUFFERS)`.
- [ ] **B 분류와 결정 지점 DP1** (소유: M; 리뷰 R) -- I/O 표 규칙대로 목록 시험과 A에서 나온 새 시간 초과마다 한 행: 백엔드, 실행·순번, 실패 단계와 단언 줄, 실패 구간의 서버·PG·부하 증거, 단독 재실행 결과, 분류, 근거 로그 경로. 가설 H1–H6 각각 "받쳐짐 / 반박됨 / 모자람"과 그 증거. C 목록(시험 쪽 수정, P1의 범위 — 홈만 또는 모든 live 읽기, A3 수치로). R이 표를 로그와 대조한다(다른 모델). **DP1: 오케스트레이터가 표를 확인하고 S4·S5대로 C1·C2를 시작시킨다**(새 사용자 질문 없음; 결정 밖이 필요하면 B-항목으로 멈춤).
  - 받아들임: 목록 7항목(work-mode는 5시험) 모두 분류 또는 "미규명 + 근거"; H1 판정에 PG 잠금 대기·pool 증거가 있음.
- [ ] **C1 시험 쪽 수정** (소유: E — B가 시험 쪽·콜드 스타트·공용 fixture로 분류한 스펙 파일과 필요한 `e2e/support.ts` helper만) -- 같은 강도. 고칠 때마다 가드 G-T(Verification).
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`·`report:self-test` 통과; 바꾼 스펙 `tsc --noEmit` 0; 각 수정의 가드 실패 관찰·복원 sha256; 고친 시험 `--repeat-each`(S6) 통과 — 그 시험이 실패한 백엔드마다.
- [ ] **C2 제품 수정 — S4의 P1만** (소유: W — S4가 허락한 파일과 그 시험; e2e 회귀 단언은 E) -- P1(Design Notes "P1 이중 첫 읽기", 방식 (a)). 시험 G-P1.
  - 받아들임: Verification "C2 배치" 명령 통과; G-P1 실패 관찰·복원.
- [ ] **C-M 재현 측정** (소유: M — 저장소 밖) -- A3 (i)(ii)(iii)을 C 뒤 트리에서 다시: 홈 방문당 읽기 수, 서버 시간, 무거운 persona에서 목록 스펙 결과. 효과가 B의 기대에 못 미치면 **DP2**(S5).
- [ ] **D 검증** (소유: V) -- Verification "D". 연속 두 번이 깨지면 원인을 같은 규칙으로 분류하고 B8.
- [ ] **문서** (소유: D) -- Design Notes "문서".
- [ ] 각 배치 — Implementation Notes(한국어)에 바꾼 파일, 계획 밖 결정, 가드 결과(sha256), 명령·종료 코드·시간·로그 경로, 호스트 부하 상태를 적는다.

**Acceptance Criteria:**

- Given 목록의 각 시험, when 이 엔트리가 닫히면, then Implementation Notes의 B 표에 원인 분류·증거 로그 경로·처리(수정 커밋 위치, 또는 "제품 지연 — 새 엔트리 <id>")가 있다.
- Given 최종 트리, when PG와 Turso 전체 compose e2e를 같은 트리에서 차례로 두 번씩 돌리면, then 목록 스펙의 시간 초과 실패(15 s 기본·60 s `attentionRead`·시험 시간 한도)가 0이고 각 실행이 전부 통과(S3: `265 passed` 또는 바뀐 `--list` 수)이며, 다른 시간 초과가 나오면 같은 표에 분류돼 있다.
- Given 각 시험 쪽 수정, when 그 수정을 되돌리고 그 경쟁을 강제하면, then 그 시험이 실패하고, 수정이 있으면 `--repeat-each`(S6)에서 모두 통과한다.
- Given 승인된 제품 수정 P1, when 변경 없는 홈(과 S4 범위의 사안 화면)을 한 번 열면, then 그 문서가 서버에 보내는 해당 읽기 요청이 하나이고, 수정을 되돌리면 단위 시험과 e2e 단언이 실패하며, 무거운 persona 재현에서 홈 읽기 서버 시간이 줄어든 수치가 Notes에 있다.
- Given 전체 게이트(코드를 바꾼 경우), when `fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license`를 돌리면, then 모두 통과하고 conformance 세 backend transcript가 같다.
- Given 끝난 트리, then `target`이 없고, `git diff --name-only <baseline_revision>`가 각 배치 소유 목록과 이 계획뿐이며, `crates/{domain,wire,server,adapters,kernel}`·`migrations`·golden `.hex` 변경이 0이다(S4가 넓히지 않은 한).

## Implementation Notes

## Plan Change Log

- 2026-11-24 (계획 작성): `tickets.py find 13.13`의 `plan` 경로(`story-e2e-15-plan.md`) 대신 오케스트레이터 지시의 `story-e2e-timeout-flakes-plan.md`로 썼다(`ticket: '13'`). 상태 `draft`, STOP S1–S8 미결. 계획 작성은 빌드·시험·docker·e2e를 실행하지 않았고 코드·tickets.toml·epic Notes를 고치지 않았다.
- 2026-11-24 (사용자 결정): 계획 STOP S1–S8을 모두 권장 기본값으로 확정했다 — S1 범위(A+B 항상, 시험 쪽 수정 전부, 제품은 S4만, 13.13 끝까지 뒤 14.2), S2 저장소 밖 증거(`/tmp/ideapot-1313/`), S3 증거 전체 2회·최종 연속 2회 전부 통과·코드 변경 시 재시작·두 번 깨지면 멈춤, S4 `web`의 이중 첫 읽기 제거만(사안 화면도 두 번 읽으면 모든 live 읽기로; 병렬화 없음), S5 남는 PG 시간 초과는 새 제품 성능 엔트리와 그 뒤의 D·13.8, S6 가드 + `--repeat-each 10`·제품 수정 가드 + 무거운 persona 전후 수치 + 3회 연속 통과, S7 느린 읽기 예산은 후보만, S8 격리·재시도 없음. 결정을 frozen 블록 "사용자 결정"에 적고 STOP 절을 닫았으며 위험 (3)의 열린 판단을 S3 규칙으로 바꿨다. 상태 `ready-for-dev`.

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
| **P1 이중 첫 읽기 제거** | `web`(`use_home_attention`, S4가 넓히면 `use_minimum`을 쓰는 사안 화면 읽기) | 문서 적재당 서버 읽기 절반, 버려진 읽기 0 | A3(iii)가 2개를 보이고 A1이 홈·화면 읽기가 실패 구간에 걸림을 보일 때. AD-13: 적용되는 읽기는 `Resync` cursor 이상을 반영해야 함. cursor가 불투명(`cursor.rs`)하므로 클라이언트 비교는 불가 — 방식: (a) 라이브 연결의 첫 프레임을 받은 뒤 그 cursor를 최소로 첫 읽기를 한 번(첫 표시가 연결 시간만큼 늦음, 연결 실패 시 지금처럼 최소 없이 읽음), (b) 첫 읽기를 버리지 않고 끝낸 뒤 최소를 단 읽기를 한 번 더(동시 2개 → 순차 2개, 총량은 같음). 빌더가 (a)를 기본으로, 시험으로 의미를 굳힘 | **13.13 안(S4)** |
| P2 사안별 읽기 병렬화 | `application` attention `:295` | Turso에서만 이득 | PG는 배타 barrier가 직렬화하므로 이득이 없고 동시에 쥐는 pool 연결만 늘려 H1을 악화 [INFERENCE] | **하지 않음** |
| P3 여러 사안 한 번에 읽는 스냅샷·사안별 범위 질의 | 새 port 메서드 + PG·Turso·memory adapter | barrier 획득 3N → 1 | 새 계약·conformance 세 backend, 긴 단일 barrier 구간이 commit을 막음 | 새 엔트리 후보 |
| P4 읽기에 공유 잠금(`pg_advisory_xact_lock_shared`, 따라잡기·commit만 배타) | PG adapter | 읽기끼리 동시 | AD-2 commit 경계·projection 따라잡기 정확성, 13.6 advisory-lock 설계와 겹침 — 아키텍처 결정 | 새 엔트리 후보 |
| P5 앱 pool 크기 설정화 | `server/main.rs:185` | 세션 확인 굶김 완화 | 직렬화는 그대로 — 지연 숨김에 가까움; 운영 envelope(엔트리 11)의 설정 | 새 엔트리 후보(엔트리 11과 함께) |
| P6 `events` 인덱스(`ArtifactLinkedToTopic`) | 마이그레이션 | 큰 원장에서 스캔 감소 | 12.25 EXPLAIN에서 지금 크기는 0.67 ms — A1 PG 느린 문장 로그가 이 질의를 보일 때만; 새 스키마 = B1 | 새 엔트리 후보 |

**P1 시험(기본 방식 (a) 기준, 이름은 plan-only).** 단위: `attention::tests::a_home_visit_reads_once_across_the_connect_resync`(첫 프레임 전에는 요청 없음 또는 하나, `Resync` 뒤 정확히 하나, 그 요청의 최소가 `Resync` cursor; 연결 실패 → 최소 없이 하나), `…_a_later_change_still_reads_again`(첫 뒤 변경 알림은 지금처럼 다시 읽음, 300 ms 묶음 그대로). e2e: 홈을 여는 기존 스펙 하나에 "변경 없는 홈 방문 하나 = `read_attention_reflected`(범위 null) 요청 하나"를 `page.on("request")` 수로 단언(새 시험이 아니면 `--list` 수 그대로). S4가 사안 화면까지 넓히면 같은 꼴의 단언을 결정 영역에.

**분류 근거 수집 형식(A의 Notes 표).** 실행 | 백엔드 | 순번/전체 | 시험(파일:줄) | 결과·시간 | 실패 단계(오류 문맥의 줄) | 실패 구간 앱 요청 상위 3(`url.path`, `duration_s`) | PG 잠금 대기 줄 수·최장 | persona 사안 수(owner/observer/consultant) | loadavg 1분 | 단독 재실행 | 분류.

**범위(13.13 안 / 밖).** 안: A·B 전부, 시험 쪽 수정 전부(목록 + A에서 나온 새 시간 초과 중 시험 쪽인 것), S4가 허락한 제품 수정(P1), 그 가드·문서. 밖(새 엔트리 후보, deferred-work에 적고 엔트리 생성은 오케스트레이터): P2–P6, 홈 attention 읽기의 사안 수에 대한 성능 목표 자체, 보고 전용 "느린 읽기" 예산(S7), 목록 밖 플레이크 중 제품 결함으로 밝혀진 것.

**결정 지점.** DP1(B 뒤): 오케스트레이터가 분류표를 확인하고 S4·S5대로 C를 시작시킨다(P1 범위는 A3(iii) 결과로 홈만 또는 모든 live 읽기). DP2(C-M 뒤): P1(과 C1)로 무거운 persona 재현의 PG 시간 초과가 사라지지 않으면 S5(새 엔트리, 13.13의 D는 그 뒤). DP3(D 실패): S3·B8.

**가드(제거 → 실패 → 복원).** 백업 `/tmp/ideapot-1313/backup/`, `fixed.sha256`, 복원 뒤 `sha256sum -c`. G-T(시험 쪽 수정마다): 수정을 되돌리고 경쟁을 강제(가드 실행 동안만 그 응답을 붙잡는 임시 지연·순서 바꿈 — 커밋하지 않음) → 그 시험 실패 관찰; 수정 복원 → 통과. G-P1: P1 되돌림 → 두 단위 시험과 e2e 요청 수 단언 실패, C-M의 무거운 persona 측정에서 방문당 읽기 2개로 회귀.

**문서.** `deferred-work.md` 새 절 "Deferred from: epic-pilot-readiness 13 e2e timeout flakes (날짜)": 분류표 요약과 로그 위치, 받쳐진·반박된 가설, 새 엔트리 후보(P3–P6, 각 근거 수치), 그리고 DW :672 끝 문장("확인하지 않았다 — 담당 엔트리가 없다"), :716 (k), :724의 처리 결과를 가리키는 줄(원문은 지우지 않고 "→ 13.13: …"를 덧붙임); 회고 A5 처리 상태 한 줄. `README.md` e2e 단락(:1314-1321 근처): 시간 초과 분류 절차(단독 1회 재실행, 한도·재시도 금지)와, P1을 했다면 "문서 적재당 읽기 하나" 한 문장; `--list` 수가 바뀌면 수치. CONVENTIONS: P1이 범용 `use_minimum`을 바꾸면 "App shell" :256-262의 reset 문장에 연결 직후 `Resync`의 예외를 한 문장으로; 새 e2e 규칙(예: 알림 기록기)이 생기면 그 규칙 한 문장. 이 계획의 Notes·Plan Change Log. epic Notes의 Decision 줄과 tickets.toml(새 엔트리, `after` 변경)은 오케스트레이터 몫.

**규모.** `oversized` — 전체 e2e 최소 8번(A 4 + D 4, 실패 시 더), 실행 시간만 약 6시간 이상; 코드 변경은 증거에 따라 0–수백 줄. 계획 본문도 1600 토큰을 넘는다(조사 엔트리라 가설·후보·분류 규칙이 길다).

## Verification

메인 검증자가 배치 끝마다 실행한다. A8 preflight(`RUST_LOG=debug` → `env -u RUST_LOG`, `RUST_BACKTRACE`, `RUSTFLAGS`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*` 없음, `df -h /mnt/build`(부족하면 `skill://mnt-build-maintenance`), `pgrep -a 'cargo|rustc'`·`docker ps`로 다른 실행 없음, `docker ps --filter name=ideapot-32-pg186`, `test ! -e target`)를 Notes에 적고, 첫 코드 변경 전 `git rev-parse HEAD`를 `baseline_revision`에 적는다. 로그는 `/tmp/ideapot-1313/<stage>/`, 파이프에는 `set -o pipefail`, 원래 명령의 종료 코드를 적는다.

**Commands:**

- A: `/tmp/ideapot-1313/run-full.sh pg 1` → `pg 2` → `turso 1` → `turso 2`(하나씩, 사이에 그 프로필 `down -v`) -- 각 실행의 list 출력·앱 로그·(PG) postgres 로그·사안 수·부하 표본·`analyze.mjs` 표가 `/tmp/ideapot-1313/a<n>-<backend>/`에 있음.
- 분류 재실행(시간 초과 하나마다 한 번): `/tmp/ideapot-e2e-narrow.sh <backend> "<spec>"` -- `exit=` 값을 표에.
- 무거운 persona 재현: `/tmp/ideapot-1313/heavy.sh <backend> <N> "<spec>"`(A0가 12.25 `drive.sh`·`measure.spec.ts`를 본떠 만듦) -- N별 결과·요청 수·서버 시간.
- C1 정적: `npm --prefix e2e run check:helpers`, `check:helpers:self-test`, `report:self-test` -- `0 violations in 85 spec files`, self-test ok; 바꾼 스펙 `tsc --noEmit`(12.25와 같은 설정) -- 오류 0; dummy env `--list` -- `Total: 265 tests in 85 files`(바뀌면 README와 함께).
- 반복 입증(S6): `/tmp/ideapot-e2e-narrow.sh <backend> "<spec>:<line> --repeat-each <N>"` -- 모두 통과.
- C2 배치(모두 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`): `cargo fmt --check`; `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`; `cargo test -p ideapot-web --features server --lib -- attention live_updates`(새 시험 이름이 `running` 목록에), 그다음 `cargo test -p ideapot-web --features server --lib` 전체; `cargo xtask experience-check`와 `--self-test` -- 모두 0·경고 0.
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
- **B3 — 증거가 H1을 반박하거나 어떤 가설도 받치지 않는다**(실패가 순번·persona 크기·PG 대기와 무관, Turso에서도 같은 비율). (멈춤, 새 가설과 추가 측정안을 DP1에.)
- **B4 — 수정이 단언 약화, 한도·재시도 증가, 고정 대기, 시험 순서·persona 변경 없이는 안 된다.** (멈춤.)
- **B5 — 목록 밖 새 시간 초과.** (같은 규칙으로 분류해 표에 더함 — 기본; 시험 쪽이면 C1에서 고침; 제품 결함이고 S4 밖이면 멈춤.)
- **B6 — P1이 AD-13/AD-15 의미를 바꾼다**(적용되는 읽기가 `Resync` cursor보다 앞서거나, 연결 실패 때 첫 읽기가 안 됨, 첫 표시가 측정으로 크게 늦어짐), 또는 conformance transcript가 백엔드마다 다르다. (멈춤.)
- **B7 — 수정을 입증할 수 없다**(가드로 경쟁을 되살릴 수 없고 `--repeat-each`가 수정 없이도 통과). (멈춤, 증거와 함께 — 그 수정을 넣을지 사용자 결정.)
- **B8 — D가 두 번 깨진다**(S3). (멈춤, 새 실패의 분류와 함께.)
- **B9 — 실행 규칙을 지킬 수 없다**(`/mnt/build` 부족, compose 프로젝트 겹침, `ideapot-32-pg186` 꺼짐). (멈춤; 디스크는 `mnt-build-maintenance`, 컨테이너는 재기동 뒤 그 단계만 다시 — 12.x 선례.)

**위험.** (1) 측정 비용: 전체 e2e 최소 8번(약 6시간 이상), 실패하면 더 — 한 checkout 직렬 규칙 때문에 다른 엔트리의 e2e와 겹칠 수 없다. (2) 측정 override(PG 로깅)가 타이밍을 조금 바꾼다 — D는 override 없이 돌린다. (3) 플레이크는 드물어 두 번의 A 실행에서 목록 시험 일부가 안 나올 수 있다 — 그때는 무거운 persona 재현(A3(i))이 주 증거이고, S3대로 전체 1회를 더 돌려도 재현되지 않으면 그 행을 "미규명 + 근거"로 기록하고 D의 연속 전부 통과로 닫는다(D에서 나오면 같은 규칙으로 분류, B8). (4) P1은 모든 live 읽기의 첫 표시 시점을 바꿀 수 있다 — 범위를 홈으로 시작하고 e2e narrow를 넓게(`attention-list`, `attention-surfaces`, `live-updates`, `topic-screen`, `experience-gate`, `work-mode`, `overview-decision-usability`, PG·Turso 둘 다). (5) 제품 지연이 원인이면 13.13만으로 닫히지 않을 수 있고(S5) 13.8 hosted CI 일정이 밀린다. (6) "파일 이름순 실행"과 "pool 굶김"은 [INFERENCE]다 — A0·A1이 먼저 확인하고, 틀리면 Code Map을 고친다. (7) 시드가 결정적이라는 가정(같은 순번의 사안 수가 두 백엔드에서 같음)이 틀리면 Turso 행의 사안 수는 따로 재야 한다(Turso DB는 앱 컨테이너 안 파일 — 방법은 A0가 정함).

**의존 이름(모두 확인(HEAD) `7b79782`; plan-only는 표시).**

- e2e: `playwright.config.ts:13-16`; `support.ts` `homeReady :232`, `signOut :254`, `submitLogin :411`, `signIn :419`, `openDecision :453`, `goToArea :465`, `attentionRead :2629`, `recordAnnouncements :2668`, `announced :2683`; 스펙 줄은 Code Map 표.
- application: `services::attention::{read_reflected :268, read_topic :370, member_snapshot :386, read_topic_once :403, TOPIC_READ_ATTEMPTS :60}`.
- adapters: `pg::topic_store::{begin_topic_projection_read :1624, commit :435, workbench_snapshot :1863, topic_access_snapshot :1807, notification_policy_snapshot :1955, list_topics :1760}`, `pg::ledger::PG_ADVISORY_LEDGER_BARRIER :102`, `turso::topic_store::{workbench_snapshot :889, catch_up_topic_projections(barrier :71)}`, `cursor.rs`.
- server: `main.rs:184-186`(pool 5), `compose_pg :73`, `auth::authenticate_request :106`(`sessions.resolve :123`), `sse/mod.rs:271-274`(첫 프레임 `Resync`).
- web: `attention::{read_attention_reflected :115, use_home_attention :994}`, `live_updates::{LiveState::minimum :18, use_minimum :52, reflected :87, read_reflected :107}`.
- 저장소 밖: `/tmp/ideapot-e2e-narrow.sh`, `/tmp/ideapot-32-gates.sh`, `/tmp/ideapot-125-measure/{repeat.sh, drive.sh, measure.spec.ts}`(본뜰 선례).
- plan-only: `/tmp/ideapot-1313/{run-full.sh, heavy.sh, pg-measure.yml, analyze.mjs, order.txt, backup/}`, `attention::tests::{a_home_visit_reads_once_across_the_connect_resync, …_a_later_change_still_reads_again}`.
