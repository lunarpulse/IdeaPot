---
title: '홈 읽기 서버 비용과 라이브 읽기 훅의 단일 비행 정리'
type: 'bugfix'
ticket: '14'
created: '2026-11-26'
status: in-progress
baseline_revision: 'ca9f5ba5bc'
route: 'full'
route_source: 'auto'
risk: 'high'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/story-e2e-timeout-flakes-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/story-advisory-lock-bounding-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/CONVENTIONS.md'
warnings: ['oversized']
deferred: []
---

표기: **"확인(HEAD)"**는 커밋 `cfd7a18`(브랜치 `feat/epic3-inputs-and-change`, 14.2 닫힘)에서 `rg`·읽기로 확인한 이름과 줄이다. 줄 번호는 길잡이이고 찾을 때는 이름으로 찾는다. **"plan-only"**는 이 엔트리가 새로 만드는 이름이다. **[INFERENCE]**는 코드·기록 수치로 뒷받침되지만 실행으로 확인하지 않은 추론이다 — 남은 [INFERENCE]는 모두 측정 배치(M0·M1)나 빌드 배치의 B-항목으로 묶여 있다. 근거: tickets.toml 엔트리 14(`after = [13]`, 13.13은 `done`; `risk = "high"`, `plan_checkpoint = true`), epic Notes :85(엔트리 14 생성 결정, 범위 = 13.13 후보 (i)·(ii)·(iii), 순서 14.2 → 13.14 → 12.26 → 13.8), deferred-work(DW) :725(12.25 알려진 제한), :727-741(13.13 절: 후보 (i) :733, (ii) :734, (iii) :735), :757(14.2 (k) 연결 예산), :761(14.2 (o) 가드 풀). 저장소 밖 근거: `/tmp/ideapot-125-measure/`(12.25 측정: `drive.sh`·`repeat.sh`·`measure.spec.ts`·`drive.log`·`pg-measure.log`), `/tmp/ideapot-1313/`(`A3-instrumented.md`, `C-M-results.md`, `final2-summary.tsv`, `run-full.sh`, `final2-run.sh`, `analyze.mjs`, `cm-compare.mjs`). **주의(확인):** `final2-pg1/`·`final2-pg2/`에는 이제 `df-*.txt`·`e2e_pg.log`·`summary.tsv`만 있고 앱 로그(`app.log`)가 없다 — 최종 실행의 홈 읽기 수치(9.5·11.1초, ≥5초 2·5개)는 DW :731의 기록으로만 남아 있다(그래서 M0가 기준선을 다시 잰다). `tickets.py find 13.14`가 이 파일을 찾도록 frontmatter `ticket: '14'`(`join_plans` `tickets.py:408-432`). **계획 STOP S1–S8은 사용자 결정(2026-11-26, 모두 권장 기본값)으로 닫혔다** — frozen 블록 "사용자 결정". 계획 작성은 코드·시험·티켓을 바꾸지 않았고 cargo·docker·e2e를 돌리지 않았다(epic Notes에는 결정 한 줄만 더함).

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** 13.13은 홈 목록이 끝나지 않은 홈 읽기를 쌓던 클라이언트 쪽 배수만 없앴다(`HomeReads`, 커밋 `ddce7ff`). 홈 읽기 하나 자체의 서버 비용은 그대로다: 최종 PG 전체 실행 두 번에서 `read_attention_reflected` 최대 9.5·11.1초, ≥5초 2·5개(DW :731), 계측 실행 C-M에서는 한 홈 읽기가 13.84초 걸렸고 그 13.8초 동안 앱은 어떤 요청도 끝내지 못했으며 PG 연결 5개 중 3–4개가 매 표본마다 `Lock:advisory`에서 기다렸다(`C-M-results.md` §2·§4). 원인은 코드에 있다: 홈 읽기는 보는 사람의 모든 사안을 차례로 읽고(`application/src/services/attention/mod.rs:295`), 사안마다 PG 읽기 트랜잭션 둘 이상이 전역 **배타** advisory barrier를 잡으며(`pg/topic_store.rs:1624-1640`), 그 트랜잭션마다 따라잡을 것이 없어도 projection 버전 행을 UPDATE한다(`pg/projection_state.rs:83-110`, `:1744`) — 그래서 모든 읽기가 쓰기 트랜잭션(WAL flush)이 되어 한 잠금 아래 줄을 선다. 같은 꼴의 "live 변경마다 요청을 다시 보내고 앞 요청은 회선에 남김"이 다른 `use_resource` live 읽기에도 있고(DW :734, CONVENTIONS :280-283의 예외), `HomeReads`는 답하지 않는 요청 하나에 뒤 읽기가 무기한 막힌다(F3, DW :735).

**Approach:** 측정 먼저. M0가 기준선 트리에서 같은 정의의 수치(표적 harness와 PG 전체 1회)와 비용 분해(WAL flush 귀속, 사안당 트랜잭션 수)를 저장소 밖에 모은다. K1은 PG adapter 안에서만 읽기 barrier를 "따라잡힌 상태면 공유 잠금·읽기 전용, 아니면 지금 경로"로 바꾼다 — 포트·application·wire·Turso·memory·conformance transcript 무변경. M1이 S7 기준으로 다시 재고, 미달이면 K1b(여러 사안을 트랜잭션 하나로 읽는 스냅샷, S1)를 미리 정한 설계대로 한다. K2는 홈 읽기에 서버 쪽 시한을 둔다(S4). K3은 13.13의 single-flight 규칙을 공용 helper로 뽑아 S5의 hook에 적용한다. 매 수정마다 되돌리면 실패하는 시험(가드)을 두고, 같은 트리의 최종 PG 전체 2회 + Turso 1회(S8)로 S7 수치와 전부 통과를 확인한다.

## Boundaries & Constraints

**Always:**

- **결과 불변(AD-8·AD-13·AD-15).** 홈·사안 attention 목록의 항목 집합·순서·문장·`announce`·읽음 표시, 거절 분류, 반영 위치(`reflected` cursor = 읽은 모든 트랜잭션 위치의 최소, `mod.rs:276-278`)와 `Pending` 판정(`live_updates.rs:87-105`)은 바이트 단위로 같다. 사안마다 첫 스냅샷의 AD-8 판정(`member_snapshot` `mod.rs:386-401`)과 끝의 새 권한 재확인·버전 비교(`mod.rs:545-560`)는 K1b에서도 사안마다 남는다. 이전 13.13 규칙(reset 전에 보낸 읽기의 답은 적용 안 함, 마지막 live 변경 뒤 그 cursor로 반드시 한 번 읽음)은 모든 hook에서 지킨다.
- **원장 watermark 불변식.** ledger 쓰기(`PgTopicStore::commit` `:435-455`, `PgLedgerWriter::append` `pg/ledger.rs:157-182`)는 계속 배타 barrier를 먼저 잡는다. 읽기 트랜잭션은 barrier(공유든 배타든)를 잡은 **뒤에만** `MAX(sequence_number)`와 projection을 읽는다 — 그래야 BIGSERIAL 순서가 뒤바뀐 commit이 읽은 위치 아래로 끼어들지 않는다(`pg/ledger.rs:88-100` 문서). 잠금 없이 읽는 설계는 하지 않는다.
- **잠금 순서.** 한 트랜잭션은 barrier를 한 모드로만 잡는다(공유 → 배타 승격 없음). 빠른 길이 따라잡을 것을 보면 그 트랜잭션을 끝내고 지금 경로(배타)로 새로 시작한다. 명령 guard(13.6, 세션 단위, 다른 key·다른 pool) → barrier 순서는 그대로다.
- **conformance.** memory·PG·Turso 세 transcript가 같다(`cargo xtask conformance`, `xtask/src/main.rs:66-126`). K1은 transcript를 바꾸지 않는다. K1b가 생기면 새 시나리오 한 줄이 세 backend에서 같다.
- **측정의 정의.** "홈 읽기 수치" = 앱 로그 `request served … url.path=/api/read_attention_reflected … duration_s`의 n·최대·p50/p95/p99·≥1초·≥5초·비200·서버 쪽 최대 겹침(모든 범위·모든 사용자, `cm-compare.mjs`와 같은 정규식). 표적 harness 수치는 그 외에 클라이언트가 본 "홈 방문 → `status: ready` 홈 읽기 응답" 시간이다. 모든 원 수치는 Notes에 복사한다(S6).
- **web 규칙(CONVENTIONS "App shell" :270-286, 13.13).** single-flight: 한 hook의 같은 읽기는 회선에 동시에 하나, 진행 중 이유(live 변경·`Read again`·확인된 기록·reset)는 가장 새 최소로 뒤따르는 읽기 하나에 합침, 300 ms 묶음은 이유가 계속 와도 첫 이유에서 300 ms를 넘겨 미루지 않음(굶김 없음), 첫 읽기는 연결의 첫 프레임을 기다리되 시한(`FIRST_FRAME_WAIT_MS` 3초) 뒤 최소 없이 한 번. `HomeReads`(`attention.rs:1003-1069`)는 이미 그 규칙의 기준이며 동작을 바꾸지 않는다.
- **e2e.** 영어로 쓴다. 구조 선택자는 `e2e/support.ts` helper만, 대기는 행동 앞에 걸고 응답 본문은 술어 안에서 한 번만 읽는다(`readyResponse` `support.ts:2284`). 15초 `expect`·90초 시험·60초 `attentionRead` 한도를 올리지 않는다. 새 시험은 기존 스펙 안에 두고 README 수치(:1363, 지금 274 tests / 86 files)를 갱신한다.
- **cargo·e2e·디스크.** cargo는 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`로만, 한 checkout에 cargo·e2e·compose는 한 번에 하나, bare `cargo clean` 금지. e2e narrow는 `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<스펙 하나>"`(인자 하나에 스펙 하나). e2e·측정 배치마다 시작 전 `df -h /mnt/build`; 40G 미만이면 우리 내부 docker의 `docker builder prune -af`만(`skill://mnt-build-maintenance`). 측정 중에는 호스트에서 다른 docker build·cargo를 돌리지 않는다(13.13 H4). PG ignored·conformance DB는 `ideapot-32-pg186`(`/tmp/ideapot-32-gates.sh` `PG_URL`). 끝에 저장소 루트에 `target`이 없다.
- **배치 순서.** M0 → K1 → M1(DP-perf) → [K1b, S1이 요구할 때] → K2 → K3 → K3e → K4 → R → K5. 앞 배치의 받아들임 명령이 통과해야 다음으로 간다. 빌더는 다른 배치의 파일·시험을 고치지 않는다.

**Never:** wire 타입·`#[server]` 서명·이름·golden(`crates/domain/tests/golden/*.hex`, `crates/wire/tests/golden/wire_envelope.json`)·이벤트·도메인·권한 판정 규칙 변경(B1); 사용자 문장·카탈로그 키 추가(F3의 거절은 기존 `"unavailable"` → 기존 실패 줄); 잠금 없이 projection·원장 위치를 읽는 설계; 한 트랜잭션 안의 잠금 승격; commit·`PgLedgerWriter::append`·`load_events_after_global`(`pg/ledger.rs:425-450`)·명령 guard(13.6) 변경; S2·S3이 허락하지 않은 pool·migration·색인; 사안별 읽기의 병렬 실행(13.13 P2 — 배타 barrier 아래서는 이득 없이 pool만 더 잡음); 서버의 요청 취소 감지·요청 시작 로그 추가(브라우저가 요청을 끊지 않으므로 서버가 볼 수 없음 — Design Notes "하지 않는 것"); 클라이언트 fetch abort(Dioxus 클라이언트 우회); `HomeReads` 동작 변경; e2e 한도·재시도·격리·고정 대기; 단언 약화; `serde_json::Value`; 새 `#[allow(...)]`; `std::time::Instant`(시한은 `tokio::time`); 로그에 사안·사람·문서 id나 범위 추가(AD-8); 측정 원자료(트레이스·로그)를 저장소에 커밋(S6 (A)).

## 사용자 결정(2026-11-26, 계획 STOP S1–S8, 모두 권장 기본값)

- **S1 서버 쪽 범위.** PG 읽기 빠른 길(따라잡힌 상태면 공유 barrier·`READ ONLY`·쓰기 0, 아니면 지금 경로)을 K1로 먼저 한다. M1에서 N=350·동시 3의 최대 중앙값이 `min(0.5 × M0 값, 2.5초)`보다 크면(DP-perf) 여러 사안 한 번 읽기(K1b)를 Design Notes 설계대로 묻지 않고 이어서 한다; 그 이하이면 K1b는 하지 않고 그 설계·수치를 deferred-work에 남긴다.
- **S2 pool.** 앱 pool 5 그대로(`server/src/main.rs:185`). M0·최종 측정의 pool 대기 신호(sqlx 느린 acquire 경고, `PoolTimedOut`)만 기록해 엔트리 11에 넘긴다.
- **S3 색인·migration.** 만들지 않는다. M0 비용 분해와 12.25 EXPLAIN 수치를 deferred-work에 남긴다.
- **S4 F3.** 서버 쪽 시한: 범위 없는 `read_attention_reflected`가 20초 안에 끝나지 않으면 기존 `"unavailable"`로 답한다. 클라이언트·single-flight·문장 무변경.
- **S5 hook 범위.** 공용 helper 하나(`live_updates.rs`)를 홈 사안 목록(`home.rs:149-178`), `expert_records.rs` 두 목록(:760-790, :1001-1030), 프레임 panel 읽기 hook `use_panel_read_while`(`topic_frame.rs:612-697`)에 적용하고 프레임 attention의 300 ms 대기(`attention.rs:1283-1292`)를 helper로 옮긴다. 나머지(내비 목록, 프레임 사안·작업 공간 읽기, 자료 본문, 공식 기록, 공유 미리보기 셋)는 CONVENTIONS 예외와 deferred-work에 남긴다. `HomeReads` 무변경.
- **S6 측정 도구.** 시간 측정 harness는 저장소 밖 `/tmp/ideapot-1314/`, 원 수치는 Notes와 deferred-work에 복사. 시간과 무관한 구조 시험은 저장소 `adapters/tests/pg_workbench.rs`(로컬 `pg_ignored`·CI가 돌림).
- **S7 수용.** 최종 PG 전체 두 실행 각각 `read_attention_reflected` 최대 < 5.0초·≥5초 0개·≥1초 ≤ 12개, 그리고 표적 harness N=350·동시 3의 최대 중앙값 ≤ M0의 50 %.
- **S8 실행 횟수.** M0 = 표적 harness(N ∈ {50, 200, 350} × 동시 {1, 3} × 조용/쓰기 × 3회) + 귀속 실험(`synchronous_commit=off`) + 기준선 트리 PG 전체 1회(앱 로그 보관). 최종 = 같은 트리에서 PG 전체 연속 2회 + Turso 전체 1회, 그 사이 코드가 바뀌면 처음부터.

## I/O & Edge-Case Matrix

S1–S8 권장 기본값 기준이다. "빠른 길" = K1의 공유 barrier 읽기, "지금 경로" = HEAD의 `begin_topic_projection_read`.

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| PG 읽기, 따라잡힘 | `projection_state_versions.checkpoint` = `MAX(sequence_number)` | 빠른 길: `READ ONLY` 트랜잭션, `pg_advisory_xact_lock_shared`, 쓰기 0; 다른 빠른 길 읽기와 동시에 진행; 반환값·위치는 지금과 같음 | DB 오류는 지금처럼 `PortError::Unavailable` |
| PG 읽기, 원장이 앞섬 | 다른 경로의 append(예: `PgLedgerWriter`) 또는 commit 뒤 첫 읽기 | 빠른 길 트랜잭션을 끝내고 지금 경로(배타 + 따라잡기 + checkpoint 전진)로 그 읽기를 한다 | 지금과 같음 |
| 읽는 중 commit | 공유 보유 중 commit 시작 | commit은 공유 보유자가 끝날 때까지 기다림; 그 읽기는 commit 전 상태를 봄 | — |
| commit 중 읽기 | 배타 보유 중 읽기 | 읽기는 commit 뒤 시작하고 commit 전체를 봄(부분 없음) | — |
| projection 버전 행 없음 | 새 DB | 지금 경로(`ensure_projection_version_row`) | — |
| 사안이 목록과 읽기 사이에 빠짐 | `NotFound` | 그 사안만 목록에서 빠짐(`mod.rs:301-303`) | 지금과 같음 |
| 읽는 중 사안 변경 | 버전 다름 | 그 사안만 다시(최대 4회, `TOPIC_READ_ATTEMPTS`) → 넘으면 읽기 전체 `Conflict` | 지금과 같음 |
| 최소가 읽은 위치보다 앞섬 | `minimum` > 위치 | `Pending` → 클라이언트 250 ms 재시도(`live_updates.rs:128-144`) | 지금과 같음 |
| 홈 읽기 시한 초과(S4 A) | 범위 없음, 20초 | 기존 `"unavailable"` 거절, 트랜잭션은 drop으로 rollback, 연결 반납; 클라이언트는 기존 실패 줄·`Read again`, 그 뒤 single-flight의 뒤따르는 읽기 | 어떤 사안 집합이든 같은 응답(AD-8: 대상과 무관하게 부하에만 의존) |
| 사안 범위 읽기 | `topic_id` 있음 | 시한 없음(사안 하나) | 지금과 같음 |
| K1b: 여러 사안 스냅샷 | 목록이 AD-8로 거른 id들 | 트랜잭션 하나로 사안마다 지금의 `WorkbenchSnapshot`과 같은 값; 없는 id → `None`; 사안별 첫 판정·끝 재확인은 그대로 | 한 사안 충돌은 그 사안만 단건 경로로 다시 |
| hook: 읽기 중 live 변경 | 요청 하나가 회선에 있음 | 새 요청 0, 답 뒤 300 ms에 가장 새 최소로 정확히 하나 | — |
| hook: 300 ms보다 촘촘한 변경 | 프레임 attention, 변경 200 ms 간격 | 첫 변경 뒤 300 ms 안에 요청 하나(지금은 재시작으로 굶음 — DW :734), 그 뒤 변경은 뒤따르는 읽기 하나 | — |
| hook: reset·`Read again`·확인된 기록 | 진행 중 | 뒤따르는 읽기 하나로 합침; reset 전에 보낸 읽기의 답은 적용 안 함 | — |
| hook: 첫 프레임 없음 | 새 문서, SSE가 프레임을 안 줌 | 3초 뒤 최소 없이 한 번 | — |
| hook: 화면 떠남 | 진행 중 unmount | 아무것도 적용 안 함; 이미 보낸 HTTP는 서버가 답할 때까지 브라우저에 남음(abort 없음) | — |
| 프레임 latch | 진행 중 다른 run이 대체 | 대체된 run은 지금 `use_resource` 재시작과 같이 `done`을 부르지 않음; 거절 latch·recovery run 규칙 그대로 | — |

</frozen-after-approval>

## Code Map

**서버 홈 읽기 비용의 근거(확인(HEAD) `cfd7a18`, 모두 다시 읽음).**

| 사실 | 근거(파일:줄) | 판정 |
|---|---|---|
| 홈 읽기 = 목록 하나 + 보는 사람의 사안마다 차례로 | `application/src/services/attention/mod.rs:268-368` `read_reflected`; 목록 `:283` `list_topics`; 루프 `:295-306`; 사안마다 `read_topic` `:370-384`(충돌 재시도 `TOPIC_READ_ATTEMPTS = 4` `:60`) → `read_topic_once` `:403-696` | 확인 |
| 사안마다 barrier 트랜잭션 둘 이상 | 첫 스냅샷 `member_snapshot` `:386-401` → `workbench_snapshot` `pg/topic_store.rs:1863-1922`; 끝 재확인 `topic_access_snapshot` `mod.rs:549-560` → `pg/topic_store.rs:1803-1827`; AI 세션이 있는 사안은 `session_content`(`:910-914`)·`expert_exchanges_for`(`:1214-1219`)도 barrier(사안별 캐시 `attention/pinned.rs:126-142`); `session_facts_for_topic`(`:1082-1101`)·`ContentStorePort::get`(`:751-761`)은 barrier 없는 pool 읽기 | 확인 — A3의 "사안당 셋 이상"은 세션 있는 사안 기준 |
| barrier를 쓰는 PG 읽기 8곳 | `begin_topic_projection_read` 호출: `list_topics :1764`, `topic_access_snapshot :1807`, `topic_access_snapshots :1833`, `workbench_snapshot :1868`, `notification_policy_snapshot :1955`(SSE 인가), `session_content :914`, `topic_content :1107`, `expert_exchanges_for :1219` | 확인 — K1이 이 8곳 모두에 적용됨 |
| 모든 barrier 읽기가 쓰기 트랜잭션 | `begin_topic_projection_read` `:1624-1755`: `BEGIN` → `SET … READ COMMITTED` `:1629` → **배타** `pg_advisory_xact_lock` `:1633` → `INSERT … ON CONFLICT DO NOTHING` `:1642`(`projection_state.rs:42-56`) → 버전 읽기 `:1647` → `MAX(sequence_number)` `:1652` → 창의 사건 읽기 `:1656-1669`(+ 흐름마다 앞 해시 `:1701-1708`) → 적용 `:1730-1743` → **항상** `advance_projection_version` `:1744`(`projection_state.rs:83-110`: 따라잡을 것이 없어도 같은 값으로 `UPDATE`) → 호출자의 질의 → `COMMIT` | 확인 — 읽기마다 왕복 9회 이상 + 쓰기 commit(WAL flush)이 전역 배타 잠금 아래 [flush 비용 크기는 INFERENCE — M0 귀속 실험] |
| commit·원장 쓰기도 같은 배타 barrier | `commit` `:443-455`(사건 적용은 commit 안 `:714`, checkpoint는 안 올림), `PgLedgerWriter::append` `pg/ledger.rs:157-182`(SERIALIZABLE + barrier), replay 읽기 `load_events_after_global` `pg/ledger.rs:425-450`; 불변식 문서 `pg/ledger.rs:88-100`; 키 `PG_ADVISORY_LEDGER_NS = 0x1DEA`, `BARRIER = 1` `:101-102` | 확인 — commit 뒤 첫 읽기가 따라잡기를 함(commit은 checkpoint를 안 올림) |
| Turso는 이미 빠른 길이 있음 | `turso/topic_store.rs:53-85` `catch_up_topic_projections`: 따라잡혔으면 평범한 읽기 둘로 끝(`:60-69`), 아니면 프로세스 barrier + `BEGIN IMMEDIATE`(`:71-84`); 읽기는 `Deferred` 트랜잭션(`workbench_snapshot :889-974`) | 확인 — K1은 PG를 Turso 계약에 맞춤 |
| memory adapter | `application/src/testkit/commit_memory.rs:635`(`AccessReadPort`), `:713`(`WorkbenchReadPort`) | 확인 — K1 무관, K1b는 기본 메서드로 덮음 |
| 포트 | `WorkbenchReadPort::workbench_snapshot` `application/src/ports/workbench.rs:67-73`(메서드 하나; 구현 약 50곳 — 시험 wrapper 대부분), `TopicListPort` `ports/topic.rs:34-36`, `AccessReadPort` `ports/access.rs:23` | 확인 — K1b는 기본 구현 있는 메서드로만 넓힘 |
| 앱 pool 5, 같은 pool을 모두 씀 | `server/src/main.rs:183-188` `max_connections(5)`; `compose_pg` `:73-105`; guard pool 기본 = main × 4(`pg/topic_store.rs:45-56`, `:117-124`, README :173-188) | 확인 |
| `events` 스캔 | `workbench_snapshot`의 셋째 OR `:1878-1879`(`event_type = 'ArtifactLinkedToTopic' AND metadata->'event'->>'topic_id' = $1`) — 12.25 EXPLAIN: 1.6천 건 0.67 ms, 사건 101,615건 더해 Seq Scan 10.98 ms·전체 31.3 ms(`drive.log`) | 확인(기록 수치) |
| 마크 확인도 홈 읽기를 돎 | `mark_attention_read`(범위 없음) `attention/settings.rs:189` → `read_reflected` | 확인 — K1·K1b·시한의 영향권(시한은 읽기 서버 함수에만 — Design Notes) |
| 서버 함수 | `web/src/attention.rs:114-134` `read_attention_reflected`, `read_ports` `:81-94`, `attention_failure` `:76-78`(`AttentionError::Storage` → `"unavailable"` `mod.rs:80`) | 확인 |
| 요청 로그는 완료 때만 | `server/src/otel.rs:352-378` `observe_request`(시작 로그 없음; 끊긴 요청은 로그 없음) | 확인 — 측정 정의의 한계 |

**측정 증거(저장소 밖; "남음" = 지금 디스크에 있음).**

| 출처 | 수치 | 남음 |
|---|---|---|
| 12.25 단독 측정(`drive.log`, 사안 하나씩 늘림, `tracer_consultant`) | 1개 0.11–0.12초, 50개 0.56–0.84초, 100개 1.26–1.54초, 150개 1.91–2.23초, 200개 2.74–2.93초(스택 첫 측정 5.86초); 200개 + 1.5초마다 쓰기 3.20–3.49초 — 사안당 약 14 ms, 거의 선형 | `drive.log` 있음 |
| 12.25 전체 맥락(DW :725) | 20개 0.24초 → 55개 1.2초 → 100개 5.7초 → 150개 12.65초(같은 실행의 다른 읽기와 겹침) | 기록만 |
| 13.13 A1/A2/A3(수정 전) | `read_attention_reflected` 최대 13.09/13.82/13.39초, ≥5초 16/12/13, ≥1초 44/46/52, p95 약 0.76초; 셋이 동시면 12.6–13.4초; 표본의 66 %에서 대기자 ≥3; 1초 넘는 트랜잭션 0; 가장 긴 트랜잭션 0.836초 `COMMIT`(`IO:WalSync`) | `A3-instrumented.md` §3 있음, `a3-pg/` 원 로그 일부 |
| 13.13 C-M(수정 뒤 계측) | n 1792, 최대 13.84초, p50 0.046, p95 0.312, p99 0.856, ≥1초 12, ≥5초 2; 13.84초 읽기 동안 앱 완료 0, 연결 3–4개 `Lock:advisory`, 트랜잭션 나이 0.003–0.03초; 대기자 ≥3 표본 40 % | `C-M-results.md` 있음, `a4-pg/app.log` 없음 |
| 13.13 최종(final2) | PG 267 passed 30.3·34.7분, Turso 24.8·24.8분; PG 홈 읽기 최대 9.5·11.1초, ≥5초 2·5 | `final2-summary.tsv` 있음, **앱 로그 없음**(DW :731에만) |
| persona 사안 수(결정적 시드) | 실행 끝 owner/observer/consultant 352/268/185, 사건 4,926 | `A3-instrumented.md` §3 |

**live 읽기 hook 목록(확인(HEAD); ● = S5 결정 범위(이 엔트리에서 바꿈), ◐·○ = CONVENTIONS 예외로 남음 — ◐는 홈·프레임에 같이 있는 것).**

| hook | 자리 | 지금 꼴 | S5 |
|---|---|---|---|
| 홈 attention 목록 `use_home_attention` | `attention.rs:1078-1215`(`HomeReads` `:1003-1069`) | single-flight 기준(13.13) | 무변경(기준) |
| 홈 사안 목록 | `home.rs:149-178` | `use_effect`마다 `spawn` + generation으로 늦은 답만 버림 — 앞 요청은 회선에 남음 | ● |
| 보낸 전문가 요청 / 받은 요청 | `expert_records.rs:760-790` / `:1001-1030` | `use_resource` 재시작 | ● |
| 프레임 panel 읽기(attention·impact·executions·이해·합의·개념·산출물·인계·고객 전달·관계 목록 `relation_list.rs:85`) | `topic_frame.rs:612-697` `use_panel_read_while`(`use_resource` `:634`, latch `:644`/`:666`, recovery `:682-689`) | `use_resource` 재시작 | ● (hook 하나) |
| 프레임 attention 읽기의 300 ms | `attention.rs:1283-1292` `read_topic_attention`(최소가 있으면 300 ms 뒤 요청 — 재시작마다 다시 기다림 → 촘촘한 변경에 굶음) | 재시작 묶음 | ● |
| 내비 사안 목록 | `workspace_nav.rs:165-180` | `spawn` + generation | ◐ |
| 프레임 사안 읽기 | `topic_frame.rs:741-815`(자료 대기 `:785-788`) | `use_resource` 재시작 | ◐ |
| 프레임 작업 공간 읽기 | `workbench.rs:318-345`(`burst_woke` 대기) | `use_resource` 재시작 | ◐ |
| 자료 본문, 공식 기록, 공유 미리보기 셋 | `materials.rs:516`, `official.rs:178-186`, `sharing_preview.rs:969/1345/1482` | `use_resource` 재시작 | ○ |

- `PanelRead`는 `resource: Resource<…>`를 들고(`topic_frame.rs:347-397`), 시험 지원이 `use_resource`로 `PanelRead`를 만든다(`test_support.rs:375-573`). 그래서 K3의 helper는 `use_resource`를 없애지 않고 **그 미래 안에서** 요청을 단일 비행으로 만든다(Design Notes "web single-flight") — 타입·latch·recovery 무변경.
- 브라우저는 버려진 요청을 끊지 않는다: `dioxus-fullstack-0.7.9/src/client.rs:153-175` `new_gloo_request`에 abort signal 없음(확인, `~/.cargo/registry`); 13.13 트레이스의 "응답 없이 남은 POST 4–5개"와 일관(`A3-instrumented.md` §2).
- 규칙 문장: CONVENTIONS :270-286("A screen's live read puts at most one request …", 예외 목록 :280-283, F3 문장 :283-286).

**시험·도구 자리(확인(HEAD)).**

- application 홈 읽기 시험: `application/tests/attention.rs:2722-2918`(`a_removal_after_the_sub_reads_drops_that_topic_without_an_error` :2776 — 사안당 호출 2회 단언 `:2793-2796`, `reads_per_attempt` :2814, `a_topic_that_keeps_changing…` :2821, `a_changing_topic_is_read_again_up_to_three_times` :2853, `the_reflected_position_is_the_minimum_of_every_read` :2884). K1은 손대지 않고, K1b는 이 단언들이 그대로 통과해야 한다(G9).
- conformance: `testkit/conformance/persistence.rs` `run` :219-1201, `concurrent_reads` :3634, `in_flight_reads` :3729(ledger 읽기), attention은 범위 있는 읽기만(`artifact_attention.rs:135,187`, `client_relay_attention.rs:394`) — **범위 없는 홈 읽기는 conformance에 없음**(K1b가 시나리오를 더하는 이유).
- PG ignored 시험: `adapters/tests/pg_workbench.rs`(1,260줄, `#[ignore = "requires DATABASE_URL …"]` :93, :788) — 로컬 `pg_ignored` 단계(`/tmp/ideapot-32-gates.sh`: `pg_workbench pg_ledger pg_context_change pg_sharing pg_access_upgrade`)와 CI(`.github/workflows/ci.yml:132-133`)가 이미 돈다; 새 파일은 두 곳 모두 고쳐야 해서 쓰지 않는다. 기존 barrier 시험 `pg_ledger.rs:716` `pg_advisory_barrier_serializes_replay_against_writer`.
- 서버 시험: `server/tests/attention_access.rs`.
- web 단일 비행 기준 시험: `attention.rs` `#[cfg(test)]`(`no_sequence_puts_two_home_reads_on_the_wire`, hook 수준 `the_home_read_waits_for_the_first_frame_and_keeps_one_request_on_the_wire` 등, 13.13 Notes C2·Review-fix W).
- e2e: `attention-list.spec.ts:330`(한 페이지 한 읽기·붙잡은 동안의 변경), `:391`(첫 프레임 대체), helper `followRequests` :453, `holdHomeRead` :531; `support.ts` `readyResponse` :2284, `attentionText` :2697, `attentionRead` :2707, `countPosts` :4173; `playwright.config.ts:5` `testMatch`; README :1363(274 tests / 86 spec files).
- 측정 도구(본뜸): `/tmp/ideapot-125-measure/{measure.spec.ts, measure.config.ts, drive.sh, repeat.sh}`, `/tmp/ideapot-1313/{run-full.sh, final2-run.sh, final2-driver.sh, analyze.mjs, cm-compare.mjs, pg-measure.yml, pgq2.sh}`, `/tmp/ideapot-e2e-narrow.sh`, `/tmp/ideapot-32-gates.sh`, compose override `/tmp/e2e-gate-override.yml`·`/tmp/e2e-override.yml`·`/tmp/e2e-full-pg-override.yml`·`/tmp/e2e-turso-override.yml`.

**바꾸지 않는 곳(읽기만).** `commit`, `PgLedgerWriter`, `load_events_after_global`, 명령 guard(`acquire_command_guard` `:336-404`), Turso·memory adapter(K1b가 아니면), `HomeReads`, SSE(`server/src/sse/`), wire, 카탈로그, golden, migrations(S3 (A)).

## Tasks & Acceptance

**Execution:** (소유 = 그 배치의 파일만; 한 checkout에 cargo·compose 하나; 다른 배치의 파일·시험을 고치지 않음 — 고칠 것이 보이면 멈추고 오케스트레이터에. 역할: 측정 M, 빌더 A(server/adapter/application), 빌더 B(web·문서), e2e 작업자 E, 리뷰 R, 검증 V(메인). 빌더 A·B와 E는 구현 모델(coder/opus 계열)이고 차례로 돈다; R은 구현자와 **다른** 모델 — 실제 배정은 오케스트레이터.)

- [x] **M0 — 기준선 측정과 비용 분해** (소유: M, 저장소 밖 `/tmp/ideapot-1314/`만) Design Notes "측정 harness". (1) 표적 harness: `measure.spec.ts`를 본떠 N ∈ {50, 200, 350} 사안 × 동시 홈 방문 {1, 3} × 3회, 조용한 경우와 1.5초마다 쓰기 경우; 클라이언트 시간·앱 로그 수치·`pg_stat_database.xact_commit` 증가(단독 홈 읽기 하나당 트랜잭션 수). (2) 귀속 실험: 같은 harness N=200·350을 PG override `-c synchronous_commit=off`로 한 번 더(읽기마다의 WAL flush 몫). (3) 기준선 트리 PG 전체 1회(`final2-run.sh` 방식, 앱 로그·PG 로그 보관, `cm-compare.mjs` 표). 결과 표를 Notes "M0"에.
  - 받아들임: 표(N × 동시 × 조용/쓰기: 최대·중앙값), 단독 읽기 트랜잭션 수 ≈ 1 + 2N 이상(아니면 Code Map 재검토), 귀속 실험 비율, 기준선 전체 실행 표(S7 정의). 같은 조건 3회의 중앙값 편차 ±30 % 안(아니면 B4). 기준선 전체 실행의 최대가 5초 미만이면 B4(개선을 보일 수 없음).
- [x] **K1 — PG 읽기 빠른 길** (소유: 빌더 A — `crates/adapters/src/pg/topic_store.rs`(`begin_topic_projection_read`를 빠른 길 + 지금 경로로; 8개 호출자는 이름 그대로), `crates/adapters/src/pg/projection_state.rs`(읽기 전용 버전 조회가 필요하면 그 함수만), `crates/adapters/tests/pg_workbench.rs`(새 구조 시험 다섯)) Design Notes "K1". application·web·Turso·memory·conformance 무변경.
  - 받아들임: `cargo fmt --check`; `cargo clippy -p ideapot-adapters --features pg --all-targets -- -D warnings`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_workbench --test pg_ledger --test pg_context_change --test pg_sharing --test pg_access_upgrade --test pg_command_guard --test pg_projection -- --ignored`(새 시험 이름이 `running` 목록에); `DATABASE_URL=… cargo xtask conformance`(세 transcript가 memory와 같음) + Verification "conformance 바이트 비교"(기준선 memory transcript와 diff 0); `cargo test -p ideapot-application --test attention`. 가드 G1–G4 관찰.
- [x] **M1 — 수정 뒤 표적 측정과 DP-perf** (소유: M) M0 (1)·(2)를 K1 트리에서 같은 조건으로. **DP-perf(S1 (A)):** N=350·동시 3의 최대 중앙값이 `min(0.5 × M0 값, 2.5초)`보다 크면 K1b를 한다; 아니면 K1b를 건너뛴다(Plan Change Log에 수치와 함께). 쓰기 경우에 PG `deadlock detected`·1초 넘는 잠금 대기 로그가 하나라도 있으면 B3.
- [ ] **K1b — 여러 사안 한 번 읽기(조건부, DP-perf)** (소유: 빌더 A — `crates/application/src/ports/workbench.rs`(기본 구현 있는 메서드 하나), `crates/application/src/services/attention/mod.rs`(범위 없는 읽기만), `crates/adapters/src/pg/topic_store.rs`·`crates/adapters/src/turso/topic_store.rs`(덮어쓴 구현), `crates/application/src/testkit/conformance/persistence.rs`와 새 시나리오 파일 하나, `crates/application/tests/attention.rs`(새 시험만 — 기존 단언 무변경)) Design Notes "K1b".
  - 받아들임: K1 명령 전부 + `cargo test -p ideapot-application`(전체); `cargo xtask conformance` — 새 시나리오 줄 하나만 늘고 세 backend 같음; 기존 홈 읽기 시험(:2722-2918) 무변경 통과; 가드 G8·G9; M1 harness 재측정 표.
- [x] **K2 — 홈 읽기 서버 시한(S4 (A))** (소유: 빌더 B — `crates/web/src/attention.rs`의 `read_attention_reflected`(server cfg)와 그 근처 상수, `crates/server/tests/attention_access.rs`(새 시험 하나)) Design Notes "F3".
  - 받아들임: `cargo fmt --check`; `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`; wasm32 clippy; `cargo test -p ideapot-server --test attention_access`; `cargo test -p ideapot-web --features server --lib attention`; `cargo xtask experience-check`·`--self-test`. 가드 G7.
- [x] **K3 — web single-flight helper와 hook 적용(S5 (A))** (소유: 빌더 B — `crates/web/src/live_updates.rs`(helper와 단위 시험), `crates/web/src/home.rs`, `crates/web/src/expert_records.rs`, `crates/web/src/topic_frame.rs`(`use_panel_read_while`만), `crates/web/src/attention.rs`(`read_topic_attention`의 300 ms만), 각 파일의 `#[cfg(test)]`, 필요하면 `crates/web/src/test_support.rs`) Design Notes "web single-flight".
  - 받아들임: `cargo fmt --check`; 두 clippy; `cargo test -p ideapot-web --features server --lib -- live_updates attention home expert_records topic_frame relation_list`, 그다음 `--lib` 전체(수치 Notes); `cargo xtask experience-check`·`--self-test`; 찾기: S5 (A)의 hook 안에서 `crate::live_updates::read_reflected(` 직접 호출 0(helper 경유). 가드 G5·G6.
- [x] **K3e — e2e 회귀와 narrow** (소유: E — `e2e/attention-surfaces.spec.ts`(새 시험 하나), `e2e/attention-list.spec.ts`(`followRequests`·`holdHomeRead`를 일반화해 `support.ts`로 옮길 때만), `e2e/support.ts`, `README.md`(수치 줄만)) Design Notes "e2e". 그다음 Verification "narrow" 목록을 PG·Turso 둘 다.
  - 받아들임: `npm --prefix e2e run check:helpers`·`check:helpers:self-test`·`report:self-test`; 바꾼 TS `tsc --noEmit`(12.25 설정); dummy env `--list` = `Total: 275 tests in 86 files`(새 시험 수로 다시 셈)와 README 같은 값; narrow 전부 `exit=0`; 새 시험 `--repeat-each 10` PG 통과; e2e 쪽 G5(helper의 single-flight 제거 → 새 시험 실패) 관찰.
- [x] **K4 — 문서** (소유: 오케스트레이터 — `README.md` PG 운영 단락, `CONVENTIONS.md`, `deferred-work.md` 새 절) Design Notes "문서". 최종 전체 실행 수치는 K5 뒤 기록한다.
- [x] **R — 리뷰(구현자와 다른 모델, 렌즈: intent·성능/동시성·security/privacy(AD-8))** (소유: 오케스트레이터 배정) Design Notes "리뷰 초점". 수정은 해당 배치 소유자가, 가드와 함께. 결과는 Review Triage Log.
- [x] **K5 — 전체 게이트와 최종 측정** (소유: V) Verification "전체 게이트"·"최종 측정"·"가드". -- 완료 판정.
- [ ] 각 배치 — Implementation Notes(한국어)에 A8 preflight, 바꾼 파일, HEAD 이름과 다른 점, 계획 밖 결정, 가드 결과(백업 sha256), 명령·종료 코드·시간·로그 경로(`/tmp/ideapot-1314/<batch>/`)를 적는다.

**Acceptance Criteria:**

- Given 따라잡힌 PG 저장소, when 두 projection 읽기가 동시에 오면, then 둘 다 서로를 기다리지 않고 끝나고(배타로 되돌리면 실패하는 시험 G1), 그 읽기는 `projection_state_versions` 행을 쓰지 않으며(G3), 원장이 앞서 있으면 읽기 전에 따라잡아 그 사건을 반영한다(G4).
- Given 배타 barrier를 쥔 쓰기, when 읽기가 오면, then 읽기는 쓰기가 끝난 뒤 그 쓰기 전체를 보고 부분은 보지 않는다(G2).
- Given 세 backend, when `cargo xtask conformance`를 돌리면, then transcript 셋이 같고 K1b가 없으면 기준선 transcript와 바이트 동일하다.
- Given 홈 읽기가 20초 안에 끝나지 않는 저장소, when 범위 없는 `read_attention_reflected`를 부르면, then 기존 `"unavailable"`로 답하고 저장소 트랜잭션이 남지 않으며, 대상 사안 집합과 무관하게 같은 응답이다(G7).
- Given S5 (A)의 hook 각각, when 그 읽기가 회선에 있는 동안 live 변경·`Read again`·reset이 여러 번 오면, then 그 hook의 요청은 회선에 동시에 하나이고 답 뒤 가장 새 최소로 정확히 하나가 더 나가며, reset 전에 보낸 답은 적용되지 않는다; helper의 single-flight를 지우면 각 hook의 시험이 실패한다(G5).
- Given 사안 화면의 attention 목록, when 다른 구성원이 300 ms보다 촘촘히 기록하는 동안, then 첫 변경 뒤 300 ms 안에 읽기가 나가 목록이 `Loading attention items…`에 머물지 않는다(G6).
- Given 같은 트리, when PG 전체 compose e2e를 연속 두 번과 Turso 전체를 한 번 돌리면, then 셋 다 `--list` 수만큼 통과하고, 두 PG 실행 각각 `read_attention_reflected` 최대 < 5.0초·≥5초 0개·≥1초 ≤ 12개다(S7 (A)); 표적 harness N=350·동시 3의 최대 중앙값이 M0의 50 % 이하다.
- Given 끝난 트리, then golden·wire·카탈로그·migration 변경 0, `target` 없음, 바뀐 파일이 배치 소유 목록과 이 계획뿐이다.

## Implementation Notes

(빌드 중 배치마다 기록한다. M0의 표가 첫 절이다.)

### M0 — 기준선 측정과 비용 분해 (측정 M `Measure1314M0`, 2026-11-26, 트리 `ca9f5ba5bc` = baseline, 제품 트리는 14.2 `bd173b9` 뒤 무변경)

저장소 파일 변경 0(이 Notes 절만). 원자료·도구는 모두 `/tmp/ideapot-1314/`(지워질 수 있음 — 수치는 여기에 복사). 관찰한 사실이 기본이고 추론은 [INFERENCE]로 표시했다.

**A8 preflight** (`/tmp/ideapot-1314/preflight/m0-preflight.txt`, 2026-11-26T10:26:17Z): HEAD `ca9f5ba5bcac6f55af0abe3de9e541242b0952ee`; 셸 `RUST_LOG=debug`(모든 실행은 `env -u RUST_LOG`, 스크립트 안에서도 `unset RUST_LOG`), `RUST_BACKTRACE=1`, `RUSTFLAGS` 없음, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속; `IDEAPOT_*` 0개; `df -h /mnt/build` 396G 여유(40G 이상 → prune 안 함, 실행마다 다시 봄: 421G·413G·403G); `pgrep -a 'cargo|rustc'` 0; `docker ps`에는 `ideapot-32-pg186 Up 4 days`만, `docker compose ls -a` 0개; `test ! -e target` 참; `git status`: 이 계획 파일과 `docs/devcontainer-host-browser.md`(이 엔트리 것 아님, 건드리지 않음)만 수정 상태. 측정 중 이 컨테이너에서 cargo·다른 compose는 없었다(각 실행 스크립트가 시작 때 `pgrep`·`docker compose ls`를 확인). 호스트 전체 부하는 이 컨테이너 밖에서 왔다: 11:10Z 스택이 내려가 있을 때 `load 12.5/15.8/14.8`(32 CPU), `/proc/pressure/io` some avg10 = 20.0 %, full 17.7 %.

**harness 정의**(S6 (A), 저장소 밖; `/tmp/ideapot-1314/README.md`에 같은 설명):
- `harness/run.sh <label> [base|syncoff]`: compose e2e 스택 하나(`COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml:/tmp/e2e-override.yml:harness/pg-<variant>.yml`) → `docker compose --profile e2e build` → 호스트 sampler → `playwright` 서비스에서 `harness/measure.spec.ts`(`measure.config.ts`, `/measure` 읽기 전용 마운트, `NODE_PATH=/e2e/node_modules`) → app·PG 로그 → `down -v` → `harness/analyze.mjs` 표(`runs/<label>/summary.md`). cargo/rustc나 compose 프로젝트가 있으면 시작하지 않는다.
- spec(12.25 `measure.spec.ts`를 본뜸): CLI 시드로 N개 사안(owner `tracer_owner`, 구성원 `tracer_observer`·`tracer_consultant`, 사안마다 자료 1·주장 1) → `VACUUM (ANALYZE)` → **단독 홈 읽기 트랜잭션 수**: 같은 세션의 `POST /api/read_attention_reflected…`(`{topic_id:null, minimum:null}`, `Origin` 헤더) 1회를 12 s 유휴 구간(앞·뒤)과 비교, `pg_stat_database.xact_commit`과 `pg_stat_user_tables('projection_state_versions').n_tup_upd`의 증가, 그동안 sampler 정지·autovacuum 끔(셈 뒤 되돌림), 2회 → 측정하지 않는 warm-up 방문 1회(run 2부터) → 경우 {quiet, writing(tracer_owner가 CLI `admin workbench` RecordClaim을 1.5 s 간격으로 기록)} × 동시 c ∈ {1, 3} × 3회: 로그인해 둔 c개 브라우저 context가 같은 순간 `goto("/")`, **클라이언트 시간 = 방문 → 그 페이지의 첫 `status: "ready"` 홈 읽기 응답**(본문은 `waitForResponse` 술어 안에서 한 번 읽음, 고정 대기 없음), 반복의 "rep max" = c 페이지 중 최대; 끝나면 `about:blank`로, 다음 반복은 PG에서 실행 중인 클라이언트 문장이 1 s 동안 없을 때. `/api/events`는 건드리지 않음.
- `harness/pg-base.yml`(PG `log_lock_waits=on`, `deadlock_timeout=200ms`, `log_min_duration_statement=250` — 13.13 `pg-measure.yml`와 같음), `harness/pg-syncoff.yml`(+ `synchronous_commit=off`, compose의 일회용 PG만; `ideapot-32-pg186`은 건드리지 않음), `harness/sampler.mjs`(250 ms마다 barrier advisory `7658/1/2` 대기·보유, active, `Lock:advisory`, WAL 대기, 가장 오래 열린 트랜잭션; syncoff 실행부터 호스트 load1·PSI io), `harness/analyze.mjs`, `harness/combine.mjs`(여러 실행의 반복을 칸마다 모음).
- 앱 로그 수준은 기본 `info`(`otel.rs` `EnvFilter` 기본값)로 `request served … duration_s`가 보인다 — `RUST_LOG` override 없음.

**결과 1 — 클라이언트 시간(방문 → ready), 기준선 두 실행을 칸마다 모음**(`runs/m0-base` = run 1, warm-up 없음; `runs/m0-base2` = run 2; 칸마다 run 1의 3회 + run 2의 3회; `combine.mjs`, 단위 초):

| N | 경우 | c | rep max 6개(run 1 → run 2) | **중앙값** | 최소 | 최대 | run 1 / run 2 중앙값 |
|---|---|---|---|---|---|---|---|
| 50 | quiet | 1 | 0.75, 0.57, 0.48, 0.45, 0.55, 0.79 | **0.56** | 0.45 | 0.79 | 0.57 / 0.55 |
| 50 | quiet | 3 | 1.21, 1.25, 1.25, 1.20, 1.53, 1.63 | **1.25** | 1.20 | 1.63 | 1.25 / 1.53 |
| 50 | writing | 1 | 0.57, 0.48, 0.54, 1.19, 0.48, 0.51 | **0.52** | 0.48 | 1.19 | 0.54 / 0.51 |
| 50 | writing | 3 | 1.33, 1.42, 1.67, 1.14, 1.21, 1.18 | **1.27** | 1.14 | 1.67 | 1.42 / 1.18 |
| 200 | quiet | 1 | 2.41, 1.93, 1.81, 1.87, 1.95, 1.72 | **1.90** | 1.72 | 2.41 | 1.93 / 1.87 |
| 200 | quiet | 3 | 4.65, 5.10, 5.63, 4.83, 5.23, 4.35 | **4.96** | 4.35 | 5.63 | 5.10 / 4.83 |
| 200 | writing | 1 | 2.24, 2.01, 2.61, 1.60, 1.79, 1.69 | **1.90** | 1.60 | 2.61 | 2.24 / 1.69 |
| 200 | writing | 3 | 6.41, 5.94, 5.50, 4.37, 4.47, 4.77 | **5.13** | 4.37 | 6.41 | 5.94 / 4.47 |
| 350 | quiet | 1 | 5.07, 5.24, 6.31, 4.54, 4.08, 4.23 | **4.80** | 4.08 | 6.31 | 5.24 / 4.23 |
| **350** | **quiet** | **3** | 17.24, 17.73, 18.36, 24.96, 18.52, 16.86 | **18.04** | **16.86** | **24.96** | 17.73 / 18.52 |
| 350 | writing | 1 | 7.83, 8.50, 8.20, 6.83, 6.48, 6.00 | **7.33** | 6.00 | 8.50 | 8.20 / 6.48 |
| **350** | **writing** | **3** | 21.23, 18.10, 20.13, 17.57, 13.86, 10.99 | **17.84** | **10.99** | **21.23** | 20.13 / 13.86 |

**결과 2 — 같은 반복의 서버·잠금 쪽**(반복 창 안; `runs/m0-base*/summary.md`): 페이지마다 홈 읽기 POST는 언제나 1개(single-flight 확인), 첫 POST는 방문 뒤 0.04–0.45 s(칸별 중앙값; 첫 프레임 대기는 비용의 작은 몫). 앱 로그 `read_attention_reflected` 완료 시간은 클라이언트 시간과 거의 같다(예: run 2 350×3 quiet 서버 p50 17.77 s·최대 22.34 s, 350×1 quiet 4.12 s·4.31 s). barrier(advisory 7658/1/2) 대기자: c=1에서 표본의 0–10 %, c=3에서 **표본의 44–93 %가 대기자 ≥1, 최대 3–4명**; WAL 대기(`WalSync`/`WalWrite`/`WALWrite`) 중인 backend가 있는 표본 19–75 %(N과 c가 클수록 큼). PG 로그 advisory 잠금 대기 ≥200 ms: run 1 6건(최대 369 ms), run 2 2건(최대 280 ms), **>1 s 0건, `deadlock detected` 0**; ≥250 ms 문장은 `VACUUM (ANALYZE)`(harness 자신), 대기 중이던 `pg_advisory_xact_lock`, 그리고 barrier를 쥔 `COMMIT` 하나 270 ms(run 2 11:09:14Z). sampler가 본 가장 오래 열린 트랜잭션 0.32–0.60 s. 앱 pool 신호(S2): sqlx slow acquire·`PoolTimedOut` 로그 0건(두 실행·귀속 실행).

**결과 3 — 단독 홈 읽기 하나의 PG 트랜잭션**(유휴 구간 증가 4–10 / 12 s를 빼서; 측정 12개가 N마다 거의 같은 값):

| N | 클라이언트 시간(4회, run 1·2) | xact_commit 순증가 / 읽기 | 사안당 | `projection_state_versions` UPDATE / 읽기 |
|---|---|---|---|---|
| 50 | 0.43, 0.45, 0.95, 0.67 | 504–509 | 10.07–10.17 | **101** = 2N + 1 |
| 200 | 2.49, 2.13, 1.74, 1.68 | 2007–2011 | 10.04–10.06 | **401** = 2N + 1 |
| 350 | 6.53, 5.60, 3.67, 4.11 | 3523–3532 | 10.07–10.09 | **701** = 2N + 1 |

받아들임 "단독 읽기 트랜잭션 수 ≈ 1 + 2N 이상" 충족: barrier 쓰기 트랜잭션(버전 행 UPDATE)이 정확히 **1 + 2N**(목록 1 + 사안마다 첫 스냅샷·끝 재확인 2, 이 시드에는 AI 세션 없음 — Code Map과 같음), commit 전체는 **≈ 10.07 N**(나머지 ≈ 8N은 barrier 없는 autocommit 읽기 [INFERENCE: `session_facts_for_topic`·`ContentStorePort::get` 등; 읽기 전용 autocommit은 xid가 없어 WAL flush가 없다]). Code Map 재검토 필요 없음.

**결과 4 — 귀속 실험(`synchronous_commit=off`, `runs/m0-syncoff`, N ∈ {200, 350}, 두 경우 × c ∈ {1, 3} × 3회, 같은 harness·warm-up)**:

| N | 경우 | c | 기준선 중앙값(6회) | syncoff 중앙값(3회: rep max) | 줄어든 몫 |
|---|---|---|---|---|---|
| 200 | quiet | 1 | 1.90 | 0.53 (0.53, 0.68, 0.48) | −72 % |
| 200 | quiet | 3 | 4.96 | 0.92 (1.13, 0.92, 0.92) | −81 % |
| 200 | writing | 1 | 1.90 | 0.46 (0.46, 0.48, 0.45) | −76 % |
| 200 | writing | 3 | 5.13 | 0.91 (0.91, 1.38, 0.88) | −82 % |
| 350 | quiet | 1 | 4.80 | 1.65 (1.22, 2.12, 1.65) | −66 % |
| 350 | quiet | 3 | 18.04 | 1.77 (2.47, 1.77, 1.75) | −90 % |
| 350 | writing | 1 | 7.33 | 0.97 (0.90, 1.25, 0.97) | −87 % |
| 350 | writing | 3 | 17.84 | 1.93 (1.93, 1.93, 1.97) | −89 % |
| 단독 읽기 200 | — | — | 1.94(4회 중앙값) | 0.65 (0.60, 0.69) | −67 % |
| 단독 읽기 350 | — | — | 4.86(4회 중앙값) | 1.31 (1.56, 1.05) | −73 % |

syncoff에서도 트랜잭션 수는 같다(350: 3508–3513 / 읽기, UPDATE 701). WAL 대기 표본 0–6 %, ≥200 ms 잠금 대기 0건. 그 실행 동안 호스트 load1 16.9–19.9, PSI io some 5.8–13.8 %(N=350 반복 창 평균). **flush 몫 추정**: 홀로 도는 홈 읽기 비용의 **약 2/3–3/4이 읽기마다의 WAL flush**(조용한 c=1·단독 −66 %…−73 %; N=350 단독: (4.86 − 1.31) s / 701 flush ≈ **5 ms/flush**), 쓰기가 섞이면 c=1에서도 −76 %…−87 %, 동시 3이면 **약 9/10**(−81 %…−90 %) — 배타 barrier가 flush를 줄 세우므로 group commit이 모이지 않고 셋이 같은 줄에 선다 [INFERENCE: 기전은 Code Map·잠금 표본과 일관]. 남는 몫(N=350 c=1 ≈ 1.0–1.7 s, c=3 ≈ 1.8–1.9 s)이 flush 없는 비용(왕복·잠금 넘김·스냅샷)이다 — K1(공유·쓰기 0)이 노리는 것이 바로 flush와 직렬화이므로 K1 뒤 N=350·c=3이 2.5 s 아래로 내려갈 여지가 있다 [INFERENCE, M1이 확인]. 이 비율은 syncoff 한 실행(3회)과 기준선 두 실행(6회)의 비교이고, 기준선 실행에는 PSI 표본이 없다.

**잠금 대기 표본(350 × 3 실행 포함, sampler 전 구간)**: 위 결과 2. 기준선 350×3에서 표본의 86–93 %가 barrier 대기자 ≥1, 최대 4; syncoff 350×3에서 67–68 %, 최대 3.

**결과 5 — 기준선 트리 PG 전체 1회**(`full/full-run.sh m0-pg`: `STAGES=e2e_pg /tmp/ideapot-32-gates.sh`, `COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml:/tmp/e2e-full-pg-override.yml:/tmp/ideapot-1314/harness/pg-base.yml`, 시각 붙인 목록 로그·barrier sampler·app/PG 로그 보관, 끝에 `down -v`; 11:16:07Z–12:03:01Z): 게이트 `e2e_pg 0 2800s`, **`274 passed (46.1m)`**, 시험이 나온 spec 파일 86개(README :1363의 274 tests / 86 files와 같음; `--list`는 따로 돌리지 않음; 실패·flaky 0 → 단독 재실행 없음). 13.13 최종(30.3·34.7분)보다 길다 — 같은 시간대 호스트 PSI io some 평균 11.8 %, full 10.1 %, load1 평균 13.0(sampler 10 963 표본) [INFERENCE: 호스트 I/O + PG 로그 설정]. `full-summary.mjs`(`cm-compare.mjs`와 같은 정규식·통계):

| 실행 | n | 최대 s | p50 | p95 | p99 | ≥1 s | ≥5 s | 비200 | 서버 쪽 최대 겹침 |
|---|---|---|---|---|---|---|---|---|---|
| **M0 기준선(`ca9f5ba5bc`)** | 1720 | **12.45** | 0.063 | 0.419 | 1.875 | **33** | **5** | 13 | 6 |
| 13.13 C-M(계측, 수정 뒤) | 1792 | 13.84 | 0.046 | 0.312 | 0.856 | 12 | 2 | 12 | 5 |
| 13.13 최종 PG 1·2(DW :731) | — | 9.5 · 11.1 | — | — | — | — | 2 · 5 | — | — |
| 13.13 A1 r1/r2/A3(수정 전) | 1733/1727/1806 | 13.09/13.82/13.39 | 0.107/0.117/0.079 | 0.77/0.78/0.75 | 2.86/3.09/2.05 | 44/46/52 | 16/12/13 | 12/14/13 | 6/6/7 |

S7 (A)를 이 기준선은 넘지 못한다(최대 12.45 ≥ 5.0, ≥5 s 5개 > 0, ≥1 s 33개 > 12) — B4의 "기준선 최대 < 5 s(개선을 보일 수 없음)"에 걸리지 않는다. ≥5 s 읽기 5개: 12.45 s `overview-decision-usability.spec.ts:221`(11:50:59Z; C-M의 13.84 s와 같은 시험), 6.70 s `concept-meanings.spec.ts:430`, 6.14 s `concept-relations.spec.ts:584`, 6.14 s `concept-relations.spec.ts:442`, 5.73 s `concept-meanings.spec.ts:102`. PG 로그: advisory 잠금 대기 ≥200 ms 29건(최대 917 ms, **>1 s 0**), ≥250 ms 문장 23건(최대 917 ms), `deadlock detected` 0. barrier sampler: 표본의 55.4 %가 대기자 ≥1, 38.7 %가 ≥3, 최대 4; WAL 대기 표본 49.9 %; 가장 오래 열린 트랜잭션 0.869 s. 앱 pool 신호 0. 끝의 persona 사안 수 owner/observer/consultant 364/280/190, 사건 5 173. 원자료 `full/m0-pg/`(`e2e_pg.log`, `list.log`, `tests.tsv`, `table-1313.md`, `app.log`, `postgres.log`, `locks.tsv`, `summary.md`). `df -h /mnt/build` 전 395G·후 339G 여유.

**B4(재현성) — 기록하고 진행(오케스트레이터 결정 2026-11-26)**: 같은 조건 3회의 중앙값 편차 ±30 % 기준을 넘은 칸: run 1 — 50/quiet/1 r1 +33 %; run 2(warm-up을 넣어 조건을 고정한 뒤) — 50/quiet/1 +42 %, 50/writing/1 +135 %, **350/quiet/3 r1 +35 %**(24.96 vs 18.52); syncoff — 200/writing/3 +52 %, 350/quiet/3 +39 %. 두 실행의 350×3 중앙값은 quiet 17.73 / 18.52 s(4 % 차), writing 20.13 / 13.86 s(31 % 차). 트랜잭션 수는 모든 측정에서 같았다. 원인 [INFERENCE]: 이 컨테이너 밖의 호스트 I/O(PSI io some avg10 ≈ 6–20 %, load 12–20) — 비용의 대부분이 fsync라 호스트 I/O에 따라 흔들린다. run 1·2에는 PSI 표본이 없다(sampler에 PSI를 넣은 것은 syncoff 실행부터; 11:10Z 스냅숏만 위 preflight에). 오케스트레이터 결정: 세 번째 실행 없이 B4를 기록하고, M0 값 = 두 실행 6회의 칸별 중앙값(최소·최대와 함께), 아래 M1 계약의 두 규칙을 더함.

**M1 비교 계약(M1과 K5의 harness 비교가 이것을 따른다)**:
- 명령(같은 조건): `env -u RUST_LOG /tmp/ideapot-1314/harness/run.sh <label> base`(기본값 그대로: `MEASURE_STEPS=50,200,350`, `MEASURE_CONCURRENCY=1,3`, `MEASURE_CASES=quiet,writing`, `MEASURE_REPS=3`, `MEASURE_XACT_READS=2`) — 끝에 `runs/<label>/summary.md` 표를 찍는다. 같은 칸끼리 모으기: `node /tmp/ideapot-1314/harness/combine.mjs /tmp/ideapot-1314/runs/<a> /tmp/ideapot-1314/runs/<b> …`. 시작 전 A8 preflight·`df -h /mnt/build`, 한 번에 하나, 끝에 `docker compose ls -a` 0.
- **지표(K1b 판정·S7 harness)**: N=350·c=3에서 경우(quiet, writing)마다 "반복 3회의 rep max(동시 3 페이지 중 방문 → 첫 `ready` 응답의 최대)의 중앙값". M0 값 = 두 실행 6회의 중앙값과 띠: **quiet 18.04 s [16.86, 24.96], writing 17.84 s [10.99, 21.23]**.
- **DP-perf(S1)**: 어느 한 경우라도 M1 중앙값 > `min(0.5 × M0 중앙값, 2.5 s)` = **min(9.02, 2.5) = 2.5 s(quiet), min(8.92, 2.5) = 2.5 s(writing)**이면 K1b를 한다; 둘 다 그 이하이면 건너뛴다(Plan Change Log에 수치와 함께).
- **S7 harness(≤ M0의 50 %)**: 경우마다 M1 중앙값 ≤ 0.5 × M0 중앙값(quiet ≤ 9.02 s, writing ≤ 8.92 s) **그리고** M1 띠의 최대 ≤ 0.5 × M0 띠의 최소(quiet ≤ 8.43 s, writing ≤ 5.50 s) — 둘 다여야 "통과".
- **규칙 (1) 짝 비교**: M1과 K5의 harness 비교는 짝으로 한다 — 고친 트리에서 harness를 돌리고, 기준선 harness를 같은 호스트 상태에서 시간상 가능한 한 가깝게 다시 돈다(`MEASURE_REPO=<기준선 ca9f5ba5bc의 worktree> …/run.sh <label> base`; worktree에는 `.env` 복사본과 `e2e/node_modules`가 필요). 그때 기준선 트리를 쓸 수 없으면 M0 중앙값과 비교하되 두 실행의 PSI io some avg10과 load를 함께 적어(`summary.md` "Host noise" 표) 시끄러운 호스트가 보이게 한다. 50 % 규칙은 M0 중앙값과 그 최소·최대 띠 둘 다에 대해 성립할 때만 "통과"다(짝 기준선이 있으면 그것에 대해서도).
- **규칙 (2) 결정적 지표가 1차 증거**: 고침이 맞는지의 1차 증거는 결정적 지표다 — 단독 홈 읽기 하나의 `projection_state_versions` UPDATE 수(M0: 정확히 2N + 1 = 101/401/701; K1의 빠른 길은 따라잡힌 상태에서 0이어야 함 — 계획 G3)와 xact_commit / 사안(M0: 10.07; 읽기 전용 트랜잭션도 commit으로 세므로 K1 뒤에도 비슷할 수 있음 — 차이는 UPDATE 수와 WAL 대기 표본에서 본다). 시간은 2차다(비용이 fsync에 묶여 있고 호스트 I/O가 흔들림).
- **전체 실행(K5 최종 측정)**: `env -u RUST_LOG /tmp/ideapot-1314/full/full-run.sh <label>`(위 결과 5와 같은 compose 파일·PG 로그 설정·sampler) — `full/<label>/summary.md`에 S7 (A) 판정 줄(최대 < 5.0 s, ≥5 s 0, ≥1 s ≤ 12)과 같은 시간대 호스트 load1·PSI io 평균이 나온다. M0 기준 수치는 결과 5의 첫 줄.

**이상·발견**: (a) volta의 `node` shim은 `kill $!`로 자식 node가 죽지 않는다 — 초기 smoke/probe에서 sampler 6개가 남아 PG에 초당 24개의 트랜잭션을 더했다(PG `log_statement=all` 15 s로 확인; 발견 뒤 모두 종료; `run.sh`·`full-run.sh`는 실제 node 바이너리 + `trap`; 그 실행들의 수치는 쓰지 않음). 기준선 수치는 모두 그 뒤의 실행이다(각 실행 끝에 `pgrep -af sampler.mjs` 0 확인). (b) 홈 읽기의 서버 함수는 `Origin` 헤더 없는 POST를 403으로 거절한다(`server/src/auth.rs` `authenticate_request`) — 단독 읽기는 `Origin`을 붙여 보냄. (c) 나간 페이지의 SSE는 서버가 곧바로 끊는다(`sse disconnected`가 같은 순간) — 남는 SSE 루프 없음. (d) 셈 동안 autovacuum을 끈 것은 예방이다(autovacuum의 트랜잭션도 xact_commit에 들어감; 그 크기는 재지 않음). (e) 컨테이너가 쓴 `runs/*/results.jsonl`·`test-results/`는 root 소유(지우려면 컨테이너 안에서).

**남길 파일**(`/tmp/ideapot-1314/`): `README.md`, `preflight/`, `harness/`(`run.sh`, `measure.spec.ts`, `measure.config.ts`, `pg-base.yml`, `pg-syncoff.yml`, `sampler.mjs`, `analyze.mjs`, `combine.mjs`, `package.json`, `node_modules/`), `runs/m0-base/`, `runs/m0-base2/`, `runs/m0-syncoff/`, `m0-pooled.md`, `full/`(`full-run.sh`, `full-summary.mjs`, `m0-pg/`). 개발용(지워도 됨): `runs/smoke1–4`, `runs/probe1–3`, `smoke*.out`, `probe*.out`.

### K1 — PG 읽기 빠른 길 (빌더 A `Build1314A1`, 2026-11-26, 트리 `ca9f5ba5bc` + 이 배치의 작업 트리 변경, 커밋 없음)

**A8 preflight**: HEAD `ca9f5ba5bcac6f55af0abe3de9e541242b0952ee`(= `baseline_revision`); 모든 cargo는 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, 한 번에 하나; `pgrep -a 'cargo|rustc'` 0; `ideapot-32-pg186 Up 4 days`; `df -h /mnt/build` 337G 여유; `test ! -e target` 참(시작·끝). `git status`의 다른 수정은 이 계획 파일(M0 Notes·frontmatter)과 `docs/devcontainer-host-browser.md`(이 엔트리 것 아님, 건드리지 않음)뿐.

**바꾼 파일**: `crates/adapters/src/pg/topic_store.rs`, `crates/adapters/src/pg/projection_state.rs`, `crates/adapters/tests/pg_workbench.rs`, 이 계획(K1 체크·이 절). application·web·Turso·memory·conformance·commit·`PgLedgerWriter`·`load_events_after_global`·명령 guard 무변경(`git diff --quiet ca9f5ba5bc -- crates/application crates/domain crates/kernel crates/wire Cargo.lock` 종료 0).

**만든 모양**(Design Notes "K1" 그대로):
- `begin_topic_projection_read`(`pg/topic_store.rs:1630`, 이름·서명·8개 호출자 무변경)는 빠른 길을 먼저 열고, `None`이면 지금 경로를 새 트랜잭션으로 연다.
- 빠른 길 `begin_caught_up_topic_projection_read`(`:1645-1674`): `BEGIN` → `SET TRANSACTION ISOLATION LEVEL READ COMMITTED, READ ONLY` → `pg_advisory_xact_lock_shared(0x1DEA, 1)` → 버전 행 조회(`find_projection_version`, 쓰기 없음, 행 없으면 `None`) → `COALESCE(MAX(sequence_number), 0)` → `checkpoint >= head`(행이 있을 때만)이면 그 트랜잭션을 돌려줌; 아니면 `ROLLBACK` 후 `None`.
- 지금 경로 `begin_topic_projection_catch_up`(`:1676-`): HEAD 함수 본문 그대로(배타 `pg_advisory_xact_lock` + `ensure` + 창 읽기·해시 앵커·적용 + 무조건 `advance`). 한 트랜잭션은 한 모드만(승격 없음); 두 트랜잭션은 차례로 열리므로 한 읽기가 pool 연결을 둘 동시에 잡지 않는다.
- `projection_state.rs`: `find_projection_version`(`:72`, `fetch_optional`)을 더하고, 같은 질의·행 해석을 `read_projection_version`과 나누려고 `PROJECTION_VERSION_QUERY`·`projection_version_from_row`(`:86-99`)로 뽑음 — `read_projection_version`의 동작(문장·오류)은 같다.
- 8개 호출자 재확인: 모두 barrier 트랜잭션 안에서 SELECT만 하고(`READ ONLY`에서 새 시험이 8개 모두를 부름), 다른 barrier 트랜잭션을 열지 않는다(`self.` 호출은 `cursor_token`뿐). topic projection 표에 쓰는 곳은 `commit`(`:714`, 배타) 과 따라잡기(배타)뿐이고 barrier를 잡는 다른 곳은 `PgLedgerWriter::append`·`load_events_after_global`·`migrate_durable_identity`(모두 배타) — 공유 보유 중 어떤 쓰기도 sequence를 할당·commit하지 못한다.

**시험**(`pg_workbench.rs`, 모두 `#[ignore = "requires DATABASE_URL when run explicitly"]`, 공용 `BarrierFixture`: 새 DB·계정 셋·사안 하나·첫 읽기로 checkpoint = head 확인; 잠금 관찰은 `pg_locks`의 이 DB advisory `(7658, 1, 2)` 대기자 수, "끝나지 않음" 200 ms·"끝남" 5초 한도, 고정 대기 없음):
- `pg_caught_up_topic_reads_share_the_ledger_barrier` — 시험 연결이 공유를 쥔 동안 `workbench_snapshot`·`list_topics`·`topic_access_snapshots`가 동시에 끝남; 배타를 쥐면 읽기가 대기자로 보이고 200 ms 안에 끝나지 않으며 풀면 끝남.
- `pg_a_caught_up_topic_read_writes_nothing` — 8개 읽기(`list_topics`, `topic_access_snapshot(s)`, `workbench_snapshot`, `notification_policy_snapshot`, `session_content`, `topic_content`, `expert_exchanges_for`) 전후 버전 행의 `xmin`·`ctid`와 checkpoint가 같음.
- `pg_a_topic_read_behind_the_ledger_catches_up_first` — `PgLedgerWriter::append`로 `TopicMemberAdmitted`를 넣어 checkpoint < head를 만든 뒤 `topic_access_snapshot`이 그 구성원과 version + 1을 보고, checkpoint = head, 새 구성원의 `list_topics`에 그 사안.
- `pg_a_topic_read_during_a_held_writer_sees_the_commit_whole` — 배타 보유 중 append(사건 둘)가 먼저 줄 서고(대기자 1) 읽기가 그 뒤에 줄 섬(대기자 2), 읽기는 끝나지 않음; 풀면 append commit 뒤 읽기가 두 구성원과 version + 2를 봄.
- `pg_an_abandoned_topic_read_releases_the_barrier` — `max_connections(1)` pool의 store로 배타 보유자 뒤에서 기다리는 읽기 미래를 `tokio::time::timeout`으로 버림 → 보유자를 풀면 5초 안에 다른 연결이 배타를 잡고, 그 pool이 연결을 다시 내주며, 대기자 0, 다음 읽기가 끝남.

**가드**(edit 도구로 바꾸고 이름 붙인 시험만 실행 → 백업 `/tmp/ideapot-1314/k1/backup/topic_store.rs`로 복원, `sha256sum -c` `topic_store.rs: OK` 매번; sha256 `74ec3e5c2c55f457a7b31096dde7f262d121d261e57019f832533e4e1b6362c6`; 로그 `/tmp/ideapot-1314/k1/g*.log`):
- **G1** 빠른 길 잠금을 `pg_advisory_xact_lock`(배타)로 → `pg_caught_up_topic_reads_share_the_ledger_barrier` 실패(종료 101): `caught-up reads do not wait for a reader holding the barrier shared: Elapsed(())`.
- **G2** 빠른 길의 잠금 문장 삭제 → `pg_a_topic_read_during_a_held_writer_sees_the_commit_whole` 실패(101): `a read finished while a writer held the barrier: Ok(Ok(Some(… members: {owner}, version: 1 …)))` — commit 전 상태를 돌려줌.
- **G3** 빠른 길에 `advance_projection_version` 되살림 → `pg_a_caught_up_topic_read_writes_nothing` 실패(101): `cannot execute UPDATE in a read-only transaction`. 덧붙여 `READ ONLY`까지 지운 변형(G3b)도 실패: `a caught-up read must not update the projection version row` (`xmin`/`ctid` `("1694354","(0,10)")` ≠ `("1694346","(0,2)")`).
- **G4** 비교 `current.checkpoint >= head`를 늘 참(`|| true`, 행이 있을 때) → `pg_a_topic_read_behind_the_ledger_catches_up_first` 실패(101): `the read folds the appended admission before answering`. (행 없음까지 참으로 한 더 넓은 변형은 fixture의 첫 읽기에서 버전 행이 생기지 않아 `UnexpectedNullError`로 실패 — 기록만.)
- 가드 실패로 남은 시험 DB 8개(`ideapot_barrier_*`)는 `DROP DATABASE … WITH (FORCE)`로 지움(남은 것 0).

**게이트**(`/tmp/ideapot-1314/k1/gates.sh`, 로그 `/tmp/ideapot-1314/k1/gates/`, `summary.tsv` 종료 코드·시간): `cargo fmt --check` 0 (3 s); `cargo clippy -p ideapot-adapters --features pg --all-targets -- -D warnings` 0 (19 s); `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` 0 (20 s); `DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_workbench --test pg_ledger --test pg_context_change --test pg_sharing --test pg_access_upgrade --test pg_command_guard --test pg_projection -- --ignored` 0 (37 s; pg_workbench 7 — 새 다섯이 `running` 목록에 —, pg_ledger 22, pg_command_guard 5, pg_access_upgrade 4, pg_projection 2, pg_context_change 1, pg_sharing 1, 실패 0); `IDEAPOT_CONFORMANCE_REPORT=/tmp/ideapot-1314/conformance-after/memory.txt cargo test -p ideapot-application --test persistence_conformance -- --nocapture` 0 (sha256 `8ac201ab…5dc3b5`); `DATABASE_URL=… cargo xtask conformance` 0 (354 s, `all 3 backends passed; normalized transcripts identical`); `cargo test -p ideapot-application --test attention` 0 (34 passed); `cargo test -p ideapot-adapters --features pg,turso` 0 (165 s, 91 passed, 0 failed, 53 ignored). 추가 줄 `serde_json::Value`·`#[allow`·`std::time::Instant` 0. 끝에 `target` 없음.
- conformance 바이트 비교: 기준선 트리의 memory transcript는 따로 만들지 않았다 — memory transcript를 만드는 소스(`crates/application`·`domain`·`kernel`·`wire`·`Cargo.lock`)가 기준선과 바이트 같으므로(위 `git diff --quiet` 0) 같은 transcript이고, PG·Turso는 `xtask conformance`가 memory와 바이트 비교했다. K5가 기준선 worktree로 `conformance-base`를 만들면 그때 직접 diff.

**계획 밖 결정·HEAD와 다른 점**: (1) `projection_state.rs`의 질의·행 해석을 두 함수가 나누도록 뽑음(중복 방지; 동작 같음). (2) G4 변형을 "비교만 늘 참"으로 잡음(이유 위). (3) G3에 `READ ONLY` 없이도 `xmin`/`ctid` 단언이 잡는지 보는 G3b를 더함. B-항목 없음: `deadlock detected`·끝나지 않는 시험 0, conformance 같음.

**리뷰(동시성)에 넘길 점**: (a) commit은 checkpoint를 올리지 않으므로 commit 뒤 첫 읽기들은 빠른 길에서 뒤처짐을 보고 배타 경로로 간다 — commit 직후 동시에 온 읽기는 모두 배타로 가서 차례로 줄 서고(첫 하나만 창이 있고 나머지는 빈 창에도 `advance` UPDATE), 그 읽기마다 빠른 길 트랜잭션 하나(쓰기 없음, `ROLLBACK`)가 더 든다; 쓰기가 잦은 경우의 비용은 M1의 writing 칸이 보여 준다 [INFERENCE]. (b) 정확성은 "barrier에 쓰는 모든 경로가 배타를 먼저 잡는다"에 기댄다(위 재확인). (c) 기다리는 배타 요청 뒤에 온 공유 요청은 그 배타 뒤에 줄 선다 — `pg_a_topic_read_during_a_held_writer_sees_the_commit_whole`에서 append(대기자 1) 뒤에 줄 선 읽기(대기자 2)가 append의 commit 전체를 본 것이 그 관찰이다; 그래서 공유 읽기가 이어져도 쓰기가 굶지 않는다 [INFERENCE: 이어지는 공유 읽기 부하에서의 굶김 없음은 시험하지 않음, M1 writing 칸]. (d) `READ ONLY` 트랜잭션은 xid가 없어 commit에 WAL flush가 없다 [INFERENCE: PG 동작; 수치는 M1의 UPDATE 수 0·WAL 대기 표본].

### M1 — K1 트리 표적 측정과 DP-perf (측정 M `Measure1314M0`, 2026-11-26, 트리 `ca9f5ba5bc` + K1 작업 트리 변경, 커밋 없음)

저장소 파일 변경 0(이 Notes 절과 M1 체크만). 원자료·도구 `/tmp/ideapot-1314/`(지워질 수 있음). 관찰이 기본, 추론은 [INFERENCE].

**A8 preflight**(2026-11-26T12:25:58Z): HEAD `ca9f5ba5bcac6f55af0abe3de9e541242b0952ee`; 측정한 트리 = HEAD + K1 작업 트리 변경 — `git diff --stat`: `crates/adapters/src/pg/projection_state.rs` 38 ±, `crates/adapters/src/pg/topic_store.rs` +52, `crates/adapters/tests/pg_workbench.rs` 487 ±(그 밖의 수정은 이 계획과 `docs/devcontainer-host-browser.md`); sha256 `topic_store.rs` `74ec3e5c2c55f457a7b31096dde7f262d121d261e57019f832533e4e1b6362c6`(K1 Notes의 백업 값과 같음), `projection_state.rs` `1d2730f65eac4c042c5b61e89277173b77580e9347f1c84597c09ff6a091a2dd`, `pg_workbench.rs` `65388d6481e06d2525a77cebe6e5287b13ec8553e3cd3bb693ef3e465c718426` — 측정 끝에 다시 재어 같음. 셸 `RUST_LOG=debug` → 모든 실행 `env -u RUST_LOG`; `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속; `IDEAPOT_*` 0; `df -h /mnt/build` 332G 여유(끝 241G); `pgrep -a 'cargo|rustc'` 0; `docker ps`에 `ideapot-32-pg186 Up 4 days`만, compose 프로젝트 0; `test ! -e target` 참(시작·끝); `git worktree list`는 시작·끝 모두 이 checkout 하나.

**harness(M0와 같음 + 뒤에 붙인 두 단계)**: `run.sh`·spec의 방문·단독 읽기 셈은 M0 그대로(같은 기본값: N ∈ {50, 200, 350} × c ∈ {1, 3} × 3회 × quiet/writing, warm-up 1회). M1에서 더한 것(모두 각 N의 방문 **뒤**라 방문 수치에 영향 없음): (a) `xact-after-write` — owner CLI commit 1건 뒤 첫 단독 읽기와 그다음 읽기의 시간·xact·버전 행 UPDATE(셈 조건 같음, 2회); (b) `MEASURE_STARVE=4` — 마지막 N에서 owner commit 10건의 CLI 벽시간을 혼자일 때와 단독 홈 읽기 4개가 쉬지 않고 도는 동안 비교. `analyze.mjs`에 두 표를, `harness/m1-compare.mjs`(계약 판정), `MEASURE_REPO`(짝 기준선)를 더했다. `MEASURE_REPO`는 처음 쓰였고 고칠 것 없이 동작했다(`build_exit=0`, compose 프로젝트 `wt-ideapot-m1-base`).

**실행**(모두 `env -u RUST_LOG MEASURE_STARVE=4 …/run.sh <label> base`, 한 번에 하나, 각각 끝에 `compose_left=0`·sampler 0): `runs/m1-smoke`(N 5·20, 검증용) → **`runs/m1-k1-a`**(12:46Z) → **`runs/m1-base-p`**(12:56Z, 짝 기준선: `git worktree add --detach /mnt/build/wt-ideapot-m1-base ca9f5ba5bc` + `.env`·`e2e/node_modules`·이 checkout의 `docs/devcontainer-host-browser.md` 복사(빌드 맥락만 맞춤 — 제품 소스는 `git diff --stat ca9f5ba5bc -- crates` 빈 출력), `MEASURE_REPO=/mnt/build/wt-ideapot-m1-base`; 끝나고 `git worktree remove --force` + `prune`, 목록 깨끗) → **`runs/m1-k1-b`**(13:23Z). 짝 기준선은 두 K1 실행 사이에 돌았다.

**결과 1 — 클라이언트 시간(방문 → 첫 `ready`), 칸별 rep max의 중앙값 [최소, 최대], 초**(K1 = `m1-k1-a`+`m1-k1-b` 6회, `combine.mjs` → `m1-pooled.md`; 짝 = `m1-base-p` 3회; M0 = 두 실행 6회):

| N | 경우 | c | **K1 (6회)** | 짝 기준선 (3회) | M0 (6회) |
|---|---|---|---|---|---|
| 50 | quiet | 1 | **0.13** [0.11, 0.35] | 0.86 [0.86, 1.11] | 0.56 [0.45, 0.79] |
| 50 | quiet | 3 | **0.19** [0.15, 0.26] | 2.44 [2.25, 2.44] | 1.25 [1.20, 1.63] |
| 50 | writing | 1 | **0.16** [0.12, 0.42] | 0.90 [0.89, 0.91] | 0.52 [0.48, 1.19] |
| 50 | writing | 3 | **0.18** [0.15, 1.08] | 2.42 [2.39, 2.62] | 1.27 [1.14, 1.67] |
| 200 | quiet | 1 | **0.53** [0.40, 0.69] | 2.18 [1.92, 2.24] | 1.90 [1.72, 2.41] |
| 200 | quiet | 3 | **0.47** [0.41, 0.58] | 5.83 [5.76, 9.54] | 4.96 [4.35, 5.63] |
| 200 | writing | 1 | **0.43** [0.37, 1.02] | 4.22 [3.92, 4.94] | 1.90 [1.60, 2.61] |
| 200 | writing | 3 | **0.51** [0.46, 0.74] | 10.82 [10.31, 12.24] | 5.13 [4.37, 6.41] |
| 350 | quiet | 1 | **0.67** [0.58, 1.27] | 3.29 [2.97, 3.49] | 4.80 [4.08, 6.31] |
| **350** | **quiet** | **3** | **0.78 [0.70, 1.40]** | 8.11 [8.06, 8.45] | 18.04 [16.86, 24.96] |
| 350 | writing | 1 | **0.83** [0.64, 0.99] | 2.99 [2.95, 3.17] | 7.33 [6.00, 8.50] |
| **350** | **writing** | **3** | **0.81 [0.70, 0.88]** | 8.43 [8.05, 9.00] | 17.84 [10.99, 21.23] |

K1에서는 동시 3이 동시 1과 거의 같다(N=350: 0.78 vs 0.67, 0.81 vs 0.83) — 읽기끼리 서로를 기다리지 않는다. 기준선에서는 동시 3이 약 2.5–3배.

**결과 2 — 서버·잠금·호스트**(반복 창 안; `runs/m1-*/summary.md`): 페이지마다 홈 읽기 POST 1개. 앱 로그 `read_attention_reflected` N=350·c=3 서버 p50: K1 0.70 s·0.66 s(최대 1.28·0.69) vs 짝 기준선 7.99 s(quiet)·8.34 s(writing). barrier 대기자 ≥1 표본: K1 0–17 %(N=350·c=3 0 %·5 %, 최대 1–2), 짝 기준선 c=3 72–91 %(최대 3–4); **공유 보유자 최대 4**(K1 두 실행; 기준선 0). WAL 대기 표본: K1 0–17 %(N=350은 0 %), 짝 기준선 33–77 %. PG 로그 잠금 대기 ≥200 ms: K1 a 1건(542 ms, 배타 — 643 ms 걸린 `COMMIT` 뒤), K1 b 2건(416 ms 공유·294 ms 배타 — 398 ms `COMMIT` 뒤), 짝 기준선 7건(최대 447 ms); **>1 s 0, `deadlock detected` 0**(B3 아님). ≥250 ms 문장: `VACUUM (ANALYZE)`(harness), 호스트 I/O 아래 느린 `COMMIT`(최대 791 ms), K1 b의 사건 읽기 몇 개(최대 1197 ms, 13:31–13:32 — 호스트 PSI io some 25–34 % 구간). 앱 pool 신호 0(세 실행). 호스트(N=350 반복 창 평균): **K1 a load1 6.6–7.4, PSI io some 0.9–2.7 %; 짝 기준선 8.8–12.9, 1.9–6.9 %; K1 b 20.5–22.4, 15.0–34.0 %**(M0 실행 때의 6–20 %보다 시끄러움) — K1 b는 가장 시끄러운 호스트에서도 a와 같은 값을 냈다(fsync를 읽기에서 뺐으므로 [INFERENCE]).

**결과 3 — 단독 홈 읽기 하나의 PG 트랜잭션(결정적 지표, 계약 규칙 (2))**:

| N | 트리 | xact / 사안 | 버전 행 UPDATE: 첫 읽기(시드 뒤) · 둘째 읽기 | 클라이언트 s(1st, 2nd) |
|---|---|---|---|---|
| 50 | K1 a / b | 10.08–10.14 | **0 · 0**(이 N에서는 로그인 홈 읽기가 이미 따라잡음) | 0.15, 0.06 / 0.07, 0.07 |
| 200 | K1 a / b | 10.04–10.05 | **1 · 0** | 1.59, 0.34 / 0.73, 0.62 |
| 350 | K1 a / b | 10.05–10.06 | **1 · 0** | 0.91, 0.59 / 1.39, 0.92 |
| 50 / 200 / 350 | 짝 기준선 | 10.07–10.15 | **101 / 401 / 701**(= 2N + 1, 매번) | 350: 8.94, 6.27 |

따라잡힌 읽기는 버전 행을 **0번** 쓴다(기대 그대로, 계획 G3); 원장이 앞선 첫 읽기는 배타 경로 한 번(UPDATE 1)뿐이다. xact_commit / 사안은 K1에서도 ≈ 10.05로 같다 — 읽기 전용 트랜잭션도 commit으로 세기 때문이고, 바뀐 것은 쓰기(UPDATE·WAL flush)다.

**결과 4 — commit 바로 뒤 읽기(K1 위험 메모 (a))** — owner commit 1건 → 2 s → 단독 읽기 둘:

| N | 트리 | 1st 읽기 s | 1st xact | 1st UPDATE | 2nd 읽기 s | 2nd xact | 2nd UPDATE |
|---|---|---|---|---|---|---|---|
| 350 | K1 a | 0.55, 0.58 | 3606, 3532 | **1, 1** | 0.51, 0.55 | 3534, 3536 | **0, 0** |
| 350 | K1 b | 2.96, 0.55 | 3604, 3534 | **1, 1** | 0.61, 0.54 | 3534, 3532 | **0, 0** |
| 200 | K1 a / b | 0.32, 1.33 / 1.16, 0.42 | 2024–2145 | **1** | 0.27, 0.66 / 0.54, 0.38 | 2023–2024 | **0** |
| 350 | 짝 기준선 | 3.14, 3.16 | 3584–3627 | 701 | 2.86, 3.37 | 3582–3584 | 701 |

commit 뒤 첫 읽기의 추가 비용은 배타 따라잡기 1회 + 버려진 빠른 길 트랜잭션 1개(xact +1–2; 각 N의 첫 commit 뒤 +70–140은 짝 기준선에도 있는 같은 꼴이라 K1 몫이 아님 [INFERENCE: 그 commit 전후 다른 backend의 늦은 통계 반영]). 시간 차이는 단독에서 0–0.1 s 수준이고, 튄 값(2.96 s, 1.33 s)은 PSI io가 높던 구간이다. 방문 harness의 writing 칸(1.5 s마다 commit)도 quiet와 같은 수준이다(위 결과 1). "commit 직후 동시에 온 읽기가 모두 배타로 줄 섬"은 c=3 writing 수치(0.81 s)에서 비용으로 드러나지 않았다.

**결과 5 — writer 굶김 probe(N=350, `MEASURE_STARVE=4`)**: owner commit의 CLI 벽시간 — K1 a: 혼자 p50 0.05 / 최대 0.05 s, 읽기 4개가 도는 동안 p50 0.05 / 최대 0.05 s(그동안 홈 읽기 53개 완료, p50 0.66 s); K1 b: 0.05/0.06 → 0.05/0.05(읽기 52개, p50 0.69 s); 짝 기준선: 0.06/0.14 → 0.09/0.20(읽기 4개 완료, 각 12.78 s). 그 창의 PG 잠금 대기 ≥200 ms 0건(세 실행). **공유 읽기가 계속 들어와도 writer는 굶지 않는다**(PG 잠금 대기열에서 기다리는 배타 뒤로 새 공유가 줄 섬 — K1 Notes (c)와 일관).

**DP-perf(S1) 판정 — `m1-compare.mjs --m0 m0-base,m0-base2 --fixed m1-k1-a,m1-k1-b --paired m1-base-p`(→ `m1-decision.md`)**:
- quiet(N=350, c=3): K1 중앙값 **0.78 s** ≤ min(0.5 × 18.04, 2.5) = **2.5 s**.
- writing(N=350, c=3): K1 중앙값 **0.81 s** ≤ min(0.5 × 17.84, 2.5) = **2.5 s**.
- **K1b: 건너뜀(SKIPPED)** — 두 경우 모두 트리거 아래. 설계·수치는 K4가 deferred-work에 남긴다(S1).

**S7 harness(≤ M0의 50 %, 짝 규칙 (1))**:

| 경우 | K1 중앙값 ≤ 0.5 × 기준 중앙값 | K1 최대 ≤ 0.5 × 기준 최소 | 판정 |
|---|---|---|---|
| quiet vs M0 | 0.78 ≤ 9.02 | 1.40 ≤ 8.43 | **PASS** |
| quiet vs 짝 기준선 | 0.78 ≤ 4.05 | 1.40 ≤ 4.03 | **PASS** |
| writing vs M0 | 0.81 ≤ 8.92 | 0.88 ≤ 5.49 | **PASS** |
| writing vs 짝 기준선 | 0.81 ≤ 4.21 | 0.88 ≤ 4.03 | **PASS** |

짝 의미의 통과: 네 줄 모두 통과 — M0 중앙값·띠와 같은 시간대 짝 기준선 둘 다에 대해 성립하고, K1 b는 M0보다 시끄러운 호스트(PSI io some 15–34 %)에서 쟀다. B3 해당 없음(>1 s 잠금 대기·교착 0). 칸별 ±30 %를 넘는 반복은 K1에도 여러 칸에 있다(예: 50/writing/3 1.08 vs 중앙값 0.18, 350/quiet/1 1.27 vs 0.67, 350/quiet/3 1.40 vs 0.78 — 절대값 0.2–0.9 s의 튐); M0 B4 결정대로 기록만 하고, 판정은 띠의 최대까지 넣은 위 표로 한다.

**이상·발견**: (a) 짝 기준선은 M0보다 N=350에서 빨랐고(8.11 vs 18.04 s) N=50·200의 c=3·writing에서는 느렸다(예: 200 writing c=3 10.82 vs 5.13 s) — 호스트 I/O 상태가 다른 시간대의 같은 트리 수치를 두 배까지 바꾼다는 M0 B4 기록과 일관; 결정적 지표(UPDATE 2N + 1, xact 10.1/사안)는 M0와 같았다. (b) 짝 기준선 worktree는 빌드 캐시가 맞지 않아 이미지 전체를 다시 빌드했다(약 15분, 12:56Z–13:11Z); 이미지 `wt-ideapot-m1-base-*`는 docker에 남겨 두었다(K5 짝 비교에서 같은 경로·프로젝트 이름이면 다시 씀). (c) 시드 뒤 첫 읽기(N=200·350)는 시드 사건 전체를 배타로 따라잡느라 0.7–1.6 s.

**남길 파일**(`/tmp/ideapot-1314/`, M0 것은 그대로): `runs/m1-k1-a/`, `runs/m1-k1-b/`, `runs/m1-base-p/`, `runs/m1-smoke/`(검증), `m1-pooled.md`, `m1-paired-base.md`, `m1-decision.md`, `m1-notes.md`, `harness/m1-compare.mjs`(+ 갱신된 `measure.spec.ts`·`analyze.mjs`·`run.sh`·`sampler.mjs`), `m1-*.out`.

### K2 — 홈 읽기 서버 시한 (빌더 B `Build1314B1`, 2026-11-26, 트리 `ca9f5ba5bc` + K1 작업 트리 변경 + 이 배치, 커밋 없음)

**A8 preflight**(`/tmp/ideapot-1314/k2/preflight.txt`, 2026-11-26T13:41:59Z — 첫 cargo 전, 코드 편집 뒤): HEAD `ca9f5ba5bcac6f55af0abe3de9e541242b0952ee`; 셸 `RUST_LOG=debug`(모든 cargo `env -u RUST_LOG`), `RUST_BACKTRACE=1`, `RUSTFLAGS` 없음, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`; `IDEAPOT_*` 0; `df -h /mnt/build` 238G 여유; `pgrep -a 'cargo|rustc'` 0; `ideapot-32-pg186 Up 4 days`; `test ! -e target` 참(시작·끝). K1 파일(`pg/*`, `pg_workbench.rs`)과 `docs/devcontainer-host-browser.md`는 건드리지 않음.

**바꾼 파일**: `crates/web/src/attention.rs`, `crates/server/tests/attention_access.rs`, 이 계획(K2 체크·이 절), 그리고 **범위 밖 예외 둘(오케스트레이터 승인 2026-11-26)**: `crates/server/Cargo.toml` `[dev-dependencies]`에 `tokio = { workspace = true, features = ["test-util"] }`(F3의 `tokio::time::pause` — `test-util`은 `ideapot-application`의 dev-dep에만 있어 `cargo test -p ideapot-server`에서는 쓸 수 없음, `cargo tree`로 확인; dev-dep만이라 서버 바이너리 무관), `crates/web/Cargo.toml` server 전용 `tokio` features `["rt"]` → `["rt", "time"]`(`tokio::time::timeout`; 지금까지는 `hyper-util`·`tower-http`를 거쳐 통합으로만 켜져 있었음 — 명시). `git diff --stat Cargo.lock` 빈 출력, wasm32 clippy 0, `STAGES=license /tmp/ideapot-32-gates.sh` 0(NOTICE 같음).

**만든 모양**(Design Notes "F3" 그대로):
- `HOME_READ_DEADLINE`(`web/src/attention.rs:111-119`, `pub const`, server cfg, 20초, 문서 주석): 설정 손잡이 없음. 시험이 값을 따라가도록 `pub`.
- `read_attention_reflected`(`:121-149`): `topic_id`가 없을 때만 `service.read_reflected(…)` 미래 전체(목록 + 사안마다의 읽기 + 선호 읽기)를 `tokio::time::timeout(HOME_READ_DEADLINE, …)`으로 감싸고, 시간이 넘으면 `unwrap_or(Err(AttentionError::Storage))` → 기존 `attention_failure` → `"unavailable"`(다른 저장소 실패와 같은 `ServerFnError` 바이트). 미래는 그 자리에서 버려진다(spawn 없음). 사안 범위 읽기는 `read.await` 그대로. 새 문장·카탈로그 키·`#[allow]`·`serde_json::Value`·`std::time::Instant`·로그 필드 없음. `mark_attention_read` 무변경.

**시험**(`server/tests/attention_access.rs`): 서버 상태는 `OnceLock` 전역이라 한 바이너리의 두 시험이 같은 상태를 써야 한다 — `ask_progress_access.rs`의 꼴대로 `static WORLD: LazyLock<World>`(`:237-281`, 저장소·시계·`PacedReads`와 `init_app_state`)와 `static SERIAL: tokio::sync::Mutex<()>`(`:236`)로 바꾸고, 기존 시험은 그 `WORLD`의 저장소·시계를 쓴다(단언 무변경). `PacedReads`(`:185-227`): 상태의 `workbench_read` wrapper — 시험이 사안마다 다음 스냅샷 한 번을 `Slow(d)`(paused 시계로 `sleep`)·`Held`(1-permit `Semaphore` "연결"을 잡고 끝나지 않음)·`Fail`(`PortError::Unavailable`)로 정함(한 번 쓰면 지워짐). 새 시험 `a_home_read_past_its_deadline_answers_unavailable`(`:782-862`, `tokio::time::pause`, 실제 대기 0 — 0.01 s): 혼자인 사안 1개 사람·3개 사람(이 시험의 id·`FakeId(500_000, 5_000_000)`)으로 (1) `Fail` → 기존 `"unavailable"` 문자열 = 기준; (2) `HOME_READ_DEADLINE − 1 s` 늦은 읽기는 `ready`; (3) `Held`는 사안 1개·3개 모두 정확히 시한(≥ 20 s, < 21 s)에 기준과 **같은 문자열**로 답하고, 그 붙잡힌 스냅샷이 실제로 불렸으며(pace 소비) 연결 permit이 돌아옴(버려진 읽기가 아무것도 쥐지 않음) — 바깥 `timeout(2 × 시한)`이 시한 없는 변형을 멈춤 대신 실패로 만든다; (4) 사안 셋 각 8 s(각각은 시한 안, 합 24 s) → 20 s에 기준과 같은 답(시한은 읽기 전체에); (5) 사안 범위 읽기는 시한 + 8 s 늦어도 `ready`(범위 읽기에는 시한 없음).

**가드 G7**(edit 도구로 바꾸고 새 시험만 실행 → 백업 `/tmp/ideapot-1314/k2/backup/attention.rs`로 복원, 매번 `sha256sum -c` `attention.rs: OK`; sha256 `3fa453884434b287d1435c3aeb8e985fee2258a5c93f51115278e9550dbcae2c`; 로그 `/tmp/ideapot-1314/k2/g7*.log`):
- **G7a** 감싸기 삭제(`read.await` 하나) → 실패(101) `attention_access.rs:821` `the deadline ends a held read: Elapsed(())`.
- **G7b** 잘못된 범위(시한을 사안 범위 읽기에, 홈 읽기는 그대로) → 실패(101) 같은 줄 `Elapsed(())`.
- **G7c** 모든 읽기에 시한 → 실패(101) `:858` `one topic's read is not bounded: ServerError { message: "unavailable", … }`.
- **G7d**(계획 밖 덧붙임) 읽기를 `tokio::spawn`하고 `JoinHandle`에 시한(답은 같지만 읽기는 계속 돎) → 실패(101) `:834` `the dropped read holds no connection` left 0 right 1.

**게이트**(`/tmp/ideapot-1314/k2/gates.sh`, 로그 `/tmp/ideapot-1314/k2/gates/`, `summary.tsv`; 한 번에 cargo 하나): `cargo fmt --check` 0 (2 s); `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings` 0 (28 s); `cargo clippy -p ideapot-server --features test-kit --all-targets -- -D warnings` 0 (30 s); `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` 0 (28 s); `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` 0 (17 s); `cargo test -p ideapot-server --test attention_access` 0 (2 passed); `cargo test -p ideapot-server --features test-kit --test attention_access --test artifact_attention_access --test client_relay_attention_access --test execution_freeze_access` 0 (2 + 1 + 1 + 1 passed); `cargo test -p ideapot-web --features server --lib attention` 0 (62 passed); `cargo xtask experience-check` 0 (`0 violations in 2421 scoped items`); `--self-test` 0 (`19 rules each found at their planted line, negative fixtures clean`); `LOG_DIR=/tmp/ideapot-1314/k2/license STAGES=license /tmp/ideapot-32-gates.sh` 0 (8 s); `git diff --stat Cargo.lock` 빈 출력; 새 `+` 줄에 `serde_json::Value|#[allow|std::time::Instant` 0; `test ! -e target` 참.

**B3(시한 뒤 DB 쪽)**: K1의 `pg_an_abandoned_topic_read_releases_the_barrier`를 이 트리에서 다시 돌림(`DATABASE_URL=…55434… cargo test -p ideapot-adapters --features pg --test pg_workbench -- --ignored pg_an_abandoned_topic_read_releases_the_barrier`) 0, 1 passed, 시험 전체(새 DB fixture 포함) 1.80 s — 버려진 읽기 뒤 배타 barrier·pool 연결·대기자 0 확인. 그 시험의 한도는 5 s(`FINISHES`)라 "1 s 넘게 남는 백엔드 없음"을 직접 재지는 않았다; 시험 전체 1.80 s가 상한이다. B-항목 없음.

**계획 밖 결정·다른 점**: (1) 두 manifest 줄(위, 승인됨). (2) `HOME_READ_DEADLINE`을 `pub`으로(시험이 값을 따라감). (3) 기존 시험의 상태 초기화를 공유 `WORLD`로 옮김(한 바이너리 두 시험 — 저장소 공유, 다른 id·`FakeId` 범위, `SERIAL`로 차례). (4) G7c·G7d를 더함. (5) "사안 집합만 달리해도 같은 응답"은 사안 1개·3개 사람의 붙잡힌 읽기 문자열 = `Fail` 문자열로 봄(사안 0개는 사안 읽기가 없어 붙잡을 곳이 없음).

**리뷰에 넘길 점**: (a) 시한은 `read_reflected` 미래 전체를 버린다 — 사안 하나의 읽기 도중이면 그 트랜잭션은 drop으로 `ROLLBACK`이 쌓이고 연결은 진행 중 문장 하나 뒤 반납(F3 sqlx 분석, K1 PG 시험). (b) 시험의 "연결"은 memory wrapper의 permit이다 — PG 연결 자체는 K1 PG 시험이 본다. (c) 공유 `WORLD`는 기존 시험의 "새 저장소" 가정을 바꿨다: 그 시험의 `event_count` 단언은 `SERIAL` 아래에서만 성립한다(앞으로 이 파일에 시험을 더하면 `SERIAL`을 잡아야 함).

### K3 — 웹 single-flight (빌더 B `Build1314B1`, 이어서 오케스트레이터, 2026-11-26)

- `live_updates.rs`의 `Flight`·`ReadFlight`가 회선에 읽기 하나만 두고, 그동안의 변경은 최신 최소 cursor로 뒤따르는 읽기 하나에 묶는다. 첫 프레임 또는 3초 대체를 기다리고, reset 전에 보낸 답은 적용하지 않는다. 홈 사안 목록, 전문가 요청 두 목록, 프레임의 `use_panel_read_while`에 적용했다. 프레임 attention의 300 ms는 처음 처리하지 않은 이유부터 센다. 기존 홈 attention `HomeReads`는 그대로다.
- 빌더의 전체 웹 lib 시험 1336 passed(`k3/lib-first.log`), wasm32 clippy 통과. G5(동시 요청 제한 제거)에서 6개 시험, G6(대기를 매번 다시 시작)에서 2개 시험이 실패했다(`k3/g5.log`, `k3/g6.log`). G6 변경 중 모델 할당량 오류로 중단되어 오케스트레이터가 한 줄을 복원하고 `cmp`로 백업과 바이트 동일함을 확인했다.
- 복원 뒤 오케스트레이터가 `cargo fmt --check`, web server all-targets clippy, 대상 lib 시험 179 passed, `experience-check` 2436항목 위반 0 및 `--self-test` 19규칙을 실행했다(`k3/gates/`). `target`은 없다. 전체 lib와 wasm32 clippy는 복원 전의 정상 코드에서 빌더가 실행한 결과다.
- `topic_frame`의 새 시험은 마지막 실행의 latch 성공 번호가 시작 번호와 같은지 각 읽기마다 확인한다. K3e에서 실제 브라우저의 첫 표시·회복과 회선 수를 확인한다.

### K3e — 브라우저의 사안 attention 단일 비행

- 같은 요청 추적기와 응답 보류 장치를 홈·사안 범위가 함께 쓴다. 새 브라우저 시험은 첫 사안 attention 응답을 보류해도 개요가 열리고, 소유자의 변경 세 건이 도착해도 요청이 하나만 진행되며, 풀면 최신 cursor로 정확히 한 번 더 읽어 세 항목을 모두 그리는지 확인한다. 보류 없이 다음 세 건도 새로고침 없이 나타나야 한다. 모아 읽는 시한은 브라우저의 가상 시계로 넘기고, 변경 도착과 목록 표시는 실제 SSE·DOM으로 기다린다.
- 정적(`/tmp/ideapot-1314/k3e/static.tsv`): `check:helpers` 0건 / 86파일, `check:helpers:self-test`·`report:self-test` 통과, 변경 TS 세 파일 `tsc --noEmit`(12.25 설정) 통과, 더미 `--list` 275 tests in 86 files(README와 일치). 모두 종료 0.
- 시작 전(`/tmp/ideapot-1314/k3e/preflight.log`): `/mnt/build` 여유 228 GiB, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, `RUST_LOG=debug`는 실행에서 제거, `RUST_BACKTRACE=1`, `RUSTFLAGS`·`IDEAPOT_*` 없음. 실행 중인 cargo와 다른 compose 프로젝트 없음, `target` 없음, `ideapot-32-pg186` Up.
- PG `attention-surfaces.spec.ts`: 종료 0, 4 passed(브라우저 27.7 s, 전체 609 s). 새 시험 1.6 s. 기존 같은 변경의 세 화면·접근 불가 구성원 비노출, 읽음과 합의의 분리, `Read again`과 접근성 검사가 그대로 통과했다. `--repeat-each 10`: 종료 0, 10/10(개별 1.6–1.7 s, 브라우저 22.8 s, 전체 50 s). 초기 이미지 빌드에 DX/Dioxus 버전 불일치와 `wasm-opt` SIGABRT 진단이 있었지만 빌드는 완료했고 브라우저 시험은 통과했다(`pg-attention-surfaces.log`, `pg-repeat.log`).
- G5(PG): `Flight::step`의 진행 중 대기를 제거했을 때 새 시험이 `scoped attention reads on the wire at once`에서 기대 1 / 실제 2로 실패했다(Playwright 종료 1, 시험 1.3 s, 전체 628 s, `pg-g5.log`). 같은 줄을 되돌리고 `sha256sum -c`와 `cmp`로 보관한 원본과 바이트 동일함을 확인했다(`restore.log`). G5·G6의 Rust 시험 증거는 위 K3 Notes에 있다.
- Narrow: `/tmp/ideapot-e2e-narrow.sh <pg|turso> "<스펙 한 개>"`로 PG 22회(합계 1,579 s) 뒤 Turso 22회(1,479 s), 모두 실제 compose/Playwright 종료 0. 시간 초과·재실행 없음. Playwright 파일 필터가 정규식이므로 `consensus.spec.ts` 호출에는 `alignment-consensus.spec.ts` 네 시험도 포함됐다(백엔드별 실행 82건, 중복 제외 78건). Turso `attention-surfaces.spec.ts` 4/4(브라우저 30.6 s, 전체 538 s), 새 시험은 2.2 s. 두 백엔드의 접근성·비노출·회복 회귀도 통과했다. 명령별 종료·경과는 `narrow.tsv`, 브라우저 시간은 개별 로그 참조.
- 끝(`teardown.log`): 전용 compose 프로젝트 `down -v` 종료 0; 남은 compose 프로젝트 없음, `ideapot-32-pg186` Up, `target` 없음, `/mnt/build` 여유 175 GiB.

### K4 — 문서 (오케스트레이터, 2026-11-26)

- README에 공유 barrier의 읽기 빠른 길과 배타 catch-up·쓰기, pool 크기 유지를 기록했다. CONVENTIONS는 `ReadFlight` 적용 범위·남은 범위 밖 읽기와 서버 홈 읽기 시한 및 DB 연결 반환 제한을 반영했다.
- deferred-work에 M0·M1 수치, pool·인덱스 판단, 생략한 K1b, 범위 밖 hook, replay의 배타 barrier, DB 시한 검증 한계를 기록했다. 최종 전체 실행 수치는 K5에서 추가한다.

## Plan Change Log

- 2026-11-26 (계획 작성, 상태 `draft`): `tickets.py find 13.14`의 경로 대신 epic 폴더의 이름 규칙(`story-e2e-timeout-flakes-plan.md`, `story-advisory-lock-bounding-plan.md`)을 따라 `story-home-read-cost-plan.md`로 썼고 frontmatter `ticket: '14'`로 엔트리 14와 잇는다. 계획 STOP S1–S8 열림(파일 위쪽). 계획 중 발견: (1) PG의 모든 projection 읽기가 따라잡을 것이 없어도 버전 행을 UPDATE한다(`projection_state.rs:83-110`이 `:1744`에서 무조건 불림) — 읽기가 쓰기 commit(WAL flush)이 되어 전역 배타 잠금 아래 줄을 서는 것이 "짧은 트랜잭션이 끝없이 줄 섬"(C-M §4, A3 `COMMIT`/`IO:WalSync`)의 코드 쪽 설명이다 [크기는 INFERENCE → M0 귀속 실험]. (2) Turso는 이미 "따라잡혔으면 잠금 없이" 빠른 길이 있다(`turso/topic_store.rs:59-70`) — K1은 PG를 그 계약에 맞추는 일이다. (3) Dioxus 0.7.9 클라이언트는 요청에 abort signal을 걸지 않는다(`client.rs:153-175`) — F3를 클라이언트 취소로 풀 수 없어 S4의 기본이 서버 시한이다. (4) 범위 없는 홈 읽기는 conformance에 없다(K1b가 생기면 시나리오를 더함). (5) `pg_ignored` 단계와 CI가 정해진 시험 파일만 돌려 새 PG 시험은 `pg_workbench.rs`에 둔다. (6) 최종 실행(final2)의 앱 로그가 `/tmp`에서 지워져 기준선을 다시 잰다(S8).
- 2026-11-26 (사용자 결정): 계획 STOP S1–S8을 모두 권장 기본값으로 확정했다 — S1 빠른 길 먼저·DP-perf 미달이면 K1b를 묻지 않고, S2 pool 5 유지·기록만, S3 색인·migration 없음, S4 홈 읽기 서버 시한 20초(`"unavailable"`), S5 공용 helper를 홈 사안 목록·전문가 요청 두 목록·프레임 panel 읽기 hook과 프레임 attention 대기에, S6 harness 저장소 밖·구조 시험은 `pg_workbench.rs`, S7 최종 PG 두 실행 최대 < 5초·≥5초 0·≥1초 ≤ 12와 harness ≤ M0의 50 %, S8 M0(harness + 귀속 + 기준선 PG 1회)·최종 PG 2회 + Turso 1회. 결정을 frozen 블록 "사용자 결정"에 적고 파일 위쪽의 열린 STOP 절을 지웠으며 상태를 `ready-for-dev`로 바꿨다. 같은 날 코드 읽기로 계획 단계 불확실성 둘을 닫았다: sqlx 0.9가 시한으로 버린 트랜잭션을 다루는 방식(Design Notes "F3")과 K1b 기본 구현의 사안별 호출 순서(Design Notes "K1b") — 남은 것은 빌드 중 결정 지점(STOP 항목). K1 시험에 시한 버림의 PG 정리 시험 하나를 더했다(구조 시험 다섯).

## Review Triage Log

- 2026-11-26: intent·동시성(GPT-6.1-Terra High)과 security/privacy(GPT-6.2-Astra Medium) 리뷰. Pending 재시도에 막힌 최신 읽기, 취소된 대기자 누적, 권한 reset 뒤 낡은 홈 표시·읽음 요청, 연속 변경 중 전문가·패널 결과 굶김, 대체된 패널 거절과 반복 거절의 복구를 수정하고 아래에 시험·가드를 기록했다. 독립 재리뷰에서 수정된 패널·보안 범위의 남은 지적은 없었다. S5 밖의 사안·workbench 읽기가 연속 알림 중 전체 프레임 복구를 지연할 가능성은 `deferred-work.md` 13.14 절에 [INFERENCE]로 남겼다.

### K3·K3e 리뷰 수정 — Pending, 취소 대기자, 권한 epoch, 연속 변경

- `ReadFlight`의 진행 중 자리는 논리적 읽기 전체가 아니라 HTTP 시도 하나가 점유한다. 화면의 run이 취소되어도 진행 중 HTTP 시도는 답까지 자리를 지키고, 그 run이 이미 교체됐다면 `Pending`을 다시 보내지 않는다. 현행 run의 `Pending`은 기존 250 ms 뒤 같은 최소로 재시도한다. 대기자 등록은 미래가 끝나거나 취소될 때 제거한다. `PanelRead` 타입·latch·recovery와 `HomeReads`의 요청 순서는 그대로다.
- 홈의 사안 목록과 attention 목록·알림은 읽은 권한 epoch가 달라지면 즉시 가린다. reset 뒤 새 읽기가 실패해도 지난 목록은 복원되지 않고, 같은 epoch에서의 실패 취급은 유지한다. 전문가 목록은 같은 대상과 권한 epoch의 답이면 연속 live 변경 중에도 적용한다. 새 최소는 뒤따르는 읽기에 쓰며, 권한 reset·대상 변경·확인된 변경·명시적 재시도에 대체된 답은 적용하지 않는다.
- 브라우저 시험은 마지막 세 변경을 가상 시계 0/200/400 ms에 실제 SSE로 받고, 세 번째 변경 전에 300 ms 시점에서 두 번째 cursor를 포함한 요청이 나갔는지 별도로 단언한다. 기존 첫 프레임, 진행 중 요청 하나, 최신 cursor, 새로고침 없이 목록 갱신 단언도 유지한다.
- A8 시작 전: `/mnt/build` 여유 175 GiB, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, `RUST_LOG=debug`는 실행에서 제거, `RUST_BACKTRACE=1`, `RUSTFLAGS`·`IDEAPOT_*` 없음, 다른 cargo/compose 없음, `ideapot-32-pg186` Up, 루트 `target` 없음(`review-fix/preflight.log`).
- Rust: 대상 web lib 185 passed(전체 58 s, 시험 0.25 s), fmt(2 s), server all-targets clippy(27 s), wasm32 clippy(16 s), experience-check(8 s, 2443항목 위반 0), self-test(19규칙) 각각 종료 0. 정적 Playwright helper 검사·두 self-test·tsc·`--list` 각각 종료 0, 275 tests / 86 files. 명령·종료·경과와 로그는 `/tmp/ideapot-1314/review-fix/`의 `*.command`, `status.tsv`, `static.tsv`, 개별 `*.log`에 있다.
- Pending 가드: `Pending` 답을 받아도 회선 자리를 놓지 않게 했을 때 `a_superseded_pending_attempt_releases_the_slot_for_the_newest_minimum`이 `[c0, c3]` 대신 `[c0]`으로 실패했다(종료 101, 51 s, `review-fix/pending-guard.log`). 복원 파일과 백업은 `sha256sum -c` 및 `cmp`로 바이트 일치를 확인했다(SHA-256 `b74c89d1862953a03594a95287faa7e26f22e723dab4afdf06c6e7d5b8cb7654`).
- PG `attention-surfaces.spec.ts`: `env -u RUST_LOG COMPOSE_PROJECT_NAME=ideapot-1314-review-fix /tmp/ideapot-e2e-narrow.sh pg attention-surfaces.spec.ts`, compose 종료 0(전체 574 s), 4 passed(브라우저 28.3 s, 연속 변경 시험 2.4 s). 로그 `review-fix/pg.log`.
- Turso 같은 스펙: 같은 명령의 `turso` 실행, compose 종료 0(전체 482 s), 4 passed(브라우저 31.4 s, 연속 변경 시험 2.9 s). 로그 `review-fix/turso.log`. 두 실행의 보고 전용 home budget은 tab stop 18/15를 냈다(시험 실패는 아님). 종료 뒤 compose 프로젝트 없음, `ideapot-32-pg186` Up, 175 GiB 여유, 루트 `target` 없음(`review-fix/teardown.log`).

### K3 재리뷰 수정 — 패널 중간 표시와 거절·마크 무효화

- 패널 HTTP 응답마다 새 live 변경이 오면 resource의 run이 전부 교체되어 첫 표시가 끝없이 밀릴 수 있었다. 같은 사안·권한 epoch·활성 세대·수동 트리거·recovery 세대의 성공만 진행 중 목록의 표시로 받아들이고, 이전 run을 latch 성공으로 세거나 거절을 풀지는 않는다. 새 최소로 따라오는 요청, reset과 사안 교체 시의 검증, `PanelRead` 타입과 recovery 규칙은 그대로다. 두 패널의 첫 답과 다음 답이 계속된 변경 중 표시되고, 마지막 최소로 요청이 끝나야 latch 성공이 세어짐을 시험한다.
- 전문가 목록의 현재 범위에 온 확정 거절은 Read again·확인된 변경으로 대체되어도 목록을 비운다. 이전 범위의 성공은 계속 무시한다. 재시도 네 번 뒤 온 거절과 다음 `unavailable`에도 이전 답이 재표시되지 않음을 시험한다.
- 홈 attention의 권한 epoch가 바뀌거나 인증 거절이 오면 마크의 진행·재전송·결과도 초기화한다. 홈 마크 답은 epoch를 직접 검사하므로 화면이 다시 그려지기 전에 reset이 와도 이전 명령의 결과를 적용하지 않는다. 실제 홈 hook에서 마크를 보류하고 reset·인증 거절 후 응답 유실을 모사하여 재전송과 실패 줄이 되살아나지 않음을 확인한다.
- Rust 최종: fmt(2 s), 대상 web lib 189 passed(전체 55 s, 시험 0.25 s), server `attention_access` 2 passed(전체 44 s, 시험 0.01 s), server all-targets clippy(29 s), wasm32 clippy(17 s), experience-check(8 s, 2443항목 위반 0), self-test(19규칙) 각각 종료 0. `/tmp/ideapot-1314/review-fix-panel/`의 명령·경과·로그 참조. 시작 전 여유 175 GiB, 이전 배치와 같은 A8 설정으로 cargo·compose 독점 확인.
- PG `attention-surfaces.spec.ts`: `env -u RUST_LOG COMPOSE_PROJECT_NAME=ideapot-1314-review-fix /tmp/ideapot-e2e-narrow.sh pg attention-surfaces.spec.ts`, compose 종료 0(전체 611 s), 4 passed(브라우저 28.3 s, 연속 변경 시험 2.4 s). `review-fix-panel/pg.log`.
- Turso 같은 스펙: 같은 명령의 `turso` 실행, compose 종료 0(전체 523 s), 4 passed(브라우저 31.2 s, 연속 변경 시험 2.9 s). `review-fix-panel/turso.log`. 두 실행의 보고 전용 home budget은 tab stop 18/15(시험 실패 아님). 정리 뒤 compose 프로젝트 없음, `ideapot-32-pg186` Up, 177 GiB 여유, 루트 `target` 없음.

### K3 재리뷰 수정 — 패널의 확정 거절과 복구 진행

- 같은 사안·권한 epoch·활성 세대의 확정 거절은 live 변경이나 새 run으로 대체되어도 프레임의 기존 거절·정리 경로에 전달한다. 보고를 프레임이 소비할 때까지 보관하므로 다음 응답이 먼저 도착해도 없어지지 않는다. 확정 거절 뒤 `unavailable`에도 패널·다른 읽기·draft가 돌아오지 않으며, 이전 epoch의 거절은 현재 프레임을 비우지 않는다.
- latch를 풀 자격이 있는 읽기는 HTTP 시도 중 일반 live 변경으로 교체하지 않고 가장 새 최소를 남겨둔다. 회선 응답이 현재 run의 정상 성공이면 기존 `done`을 호출한 뒤 새 최소로 따라간다. `Pending`은 기다리는 변경에 시도를 양보한다. reset·활성·사안 교체·명시 트리거·recovery 세대 보호는 남고, 거절 전에 시작한 run은 latch를 풀 수 없다. 새 held-read 시험에서 거절 전 성공은 숨겨지고, 복구 후 여러 변경 중 유효한 응답은 latch를 풀며, 마지막 최소로 따라 읽는다.
- 회귀 이름: `a_superseded_panel_refusal_purges_the_frame_before_a_transient_failure`, `a_panel_refusal_from_before_the_reset_does_not_purge_the_frame`, `post_refusal_panel_recovery_finishes_while_notifications_continue`. 첫 둘은 실제 `use_frame_refusal` hook의 다른 패널·draft와 latch까지 검사한다.
- Rust: 대상 web lib 192 passed(전체 62 s, 시험 0.27 s), 최종 fmt(2 s), server `attention_access` 2 passed(전체 48 s), server all-targets clippy(30 s), wasm32 clippy(17 s), experience-check(8 s)와 self-test(1 s) 종료 0. 명령·경과·로그는 `/tmp/ideapot-1314/review-fix-refusal/`. 시작 전 177 GiB 여유, `ideapot-32-pg186` Up, 다른 cargo/compose 및 루트 `target` 없음.
- PG `attention-surfaces.spec.ts`: `env -u RUST_LOG COMPOSE_PROJECT_NAME=ideapot-1314-review-fix /tmp/ideapot-e2e-narrow.sh pg attention-surfaces.spec.ts`, compose 종료 0(전체 618 s), 4 passed(브라우저 28.1 s, 연속 변경 시험 2.4 s). `review-fix-refusal/pg.log`.
- Turso 같은 스펙: 같은 명령의 `turso` 실행, compose 종료 0(전체 522 s), 4 passed(브라우저 31.7 s). `review-fix-refusal/turso.log`. 정리 뒤 compose 프로젝트 없음, `ideapot-32-pg186` Up, 179 GiB 여유, 루트 `target` 없음.
- 재리뷰: 같은 `TopicUnavailable`이 이미 표시 중이면 합쳐진 거절 값은 그대로여서 새 보고를 소비하는 효과가 다시 돌지 않을 수 있었다. 효과는 보고 자체를 별도로 구독하고 보고를 화면 표시의 계산과 분리한다. `repeated_identical_panel_refusals_are_consumed_before_access_returns`는 같은 범위에서 두 번 거절이 와도 보고가 각각 소비되고, 새 성공으로 재마운트 없이 화면이 돌아옴을 확인한다. 이전 구독으로 되돌린 가드는 두 번째 보고가 남아 종료 101(`review-fix-report/guard.log`); 원본은 SHA-256과 `cmp`로 복원 확인했다.
- 동일 거절 수정 뒤 대상 web lib 193 passed(전체 62 s, 시험 0.28 s), fmt(2 s), server all-targets clippy(31 s), wasm32 clippy(18 s) 각각 종료 0. 명령과 로그: `/tmp/ideapot-1314/review-fix-report/`.
- 동일 거절 수정 뒤 PG `attention-surfaces.spec.ts` compose 종료 0(전체 612 s), 4 passed(브라우저 28.5 s). `review-fix-report/pg.log`.
- 동일 거절 수정 뒤 Turso 같은 스펙도 compose 종료 0(전체 511 s), 4 passed(브라우저 33.3 s). `review-fix-report/turso.log`.

### K5 — 전체 게이트 중 B7 정지 (2026-11-26)

- A8: `RUST_LOG=debug`는 모든 실행에서 제거, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, `RUST_BACKTRACE=1`; 시작 전 cargo·compose 없음, `ideapot-32-pg186` Up, 루트 `target` 없음, `/mnt/build` 여유 177 GiB(`k5/preflight.log`). cargo·compose는 순차 실행했다.
- `LOG_DIR=/tmp/ideapot-1314/k5/<stage> STAGES=<stage> env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot /tmp/ideapot-32-gates.sh`를 단계별로 실행: fmt 0(3 s), clippy 0(28 s), workspace_test 0(1546 s; 232 suites, 3948 passed, 63 ignored), pg_ignored 0(14 s; 35 passed), conformance 0(362 s; memory·PG·Turso normalized transcript 동일), xtask_verify 0(65 s), wasm_build 0(36 s), wasm_clippy 0(0 s), license 0(9 s). 명령의 단계 로그·종료 코드는 `/tmp/ideapot-1314/k5/`와 `status.tsv`.
- 추가 cargo 명령과 정확한 인자는 `k5/*.command`, 로그·종료·경과는 `k5/extra-status.tsv`: PG+Turso workspace clippy 0, web server clippy 0, `cargo xtask experience-check` 0(2443 scoped items, 0 violations), self-test 0(19 rules), PG `pg_command_guard`·`pg_projection` ignored 0(7 passed). 기준선 격리 checkout `/mnt/build/wt-ideapot-m1-base`와 현재 트리에서 각각 `IDEAPOT_CONFORMANCE_REPORT=… cargo test -p ideapot-application --test persistence_conformance -- --nocapture` 0; 두 memory transcript의 `diff -u` 0. 모든 cargo에 위 환경을 적용했다.
- PG 첫 전체 실행: 시작 여유 166 GiB; `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot COMPOSE_PROJECT_NAME=ideapot-1314-k5 /tmp/ideapot-1314/full/full-run.sh k5-pg1`, 내부 `e2e_pg` **종료 1**(1433 s), **272 passed, 1 failed, 2 did not run**. wrapper는 종료 0을 반환하므로 내부 `summary.tsv`를 판정에 사용했다. `full/k5-pg1/summary.md`: 홈 읽기 n=1377, max 0.861 s, p50 0.004, p95 0.170, p99 0.465, ≥1 s 0, ≥5 s 0, 비200 11, 최대 겹침 6; pool 신호 0, load1 3.2, PSI io some 0.1 %. 이 불완전 실행의 수치는 최종 S7 통과 증거가 아니다.
- 실패는 `tracer.spec.ts:14`의 `an older initial topic list cannot overwrite the post-submit refresh`: 첫 목록 응답을 붙잡은 상태에서 새 사안 제목이 보이기를 기다리는 `:46`이 15초 뒤 실패했다. 같은 PG에서 정확히 한 번 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot COMPOSE_PROJECT_NAME=ideapot-1314-k5-rerun /tmp/ideapot-e2e-narrow.sh pg tracer.spec.ts` 실행(시작 여유 165 GiB): 내부 **exit=1**, 같은 `:46` 실패, 11 passed / 1 failed(`k5/pg1-tracer-rerun.log`; wrapper 자체는 0). **재현 → B7 정지**, 제품·시험 변경 없음. 두 번째 PG 전체·Turso 전체·최종 harness는 실행하지 않았고 K5는 미완료다.
- 종료 시 compose 프로젝트 없음, `ideapot-32-pg186` Up, 루트 `target` 없음, 여유 165 GiB(`k5/teardown.log`); 원자료 보존. 기준선 격리 checkout은 `/mnt/build/wt-ideapot-m1-base`에 남아 있다.

#### K5 B7 — 추적 시험의 단일 비행 계약 수정

- 위 실패와 단독 재현에서 시험은 첫 `list_topics` 응답을 보류한 채 두 번째 응답의 사안이 먼저 그려지기를 요구했다. 홈 사안 목록은 승인된 S5 단일 비행에 따라 첫 응답이 회선을 떠날 때까지 뒤 요청을 보내지 않으며, 홈에서는 셸의 사안 목록 읽기도 실행되지 않는다. 제품 변경 없이 `e2e/tracer.spec.ts`의 기존 시험만 수정했다.
- 새 시험은 보류 중 OpenTopic 성공과 폼 초기화, 해당 사안의 실제 SSE를 관찰한 뒤 목록 POST가 하나임을 확인한다. 첫 답을 풀고 뒤 답을 보류해 오래된 답의 cursor가 화면에 적용되지 않았음을 확인한다. 뒤 요청은 최신 SSE 최소를 쓰고 새 사안을 담아야 하며, 답을 풀면 같은 문서에서 새 사안과 뒤 답의 cursor가 표시되고 요청은 정확히 두 건이다. 고정 대기 없이 요청·SSE·DOM으로 동기화하며 `finally`에서 양쪽 보류와 route를 정리한다.
- `npm --prefix e2e run check:helpers`(86파일 위반 0)·`check:helpers:self-test`·`report:self-test` 및 변경 스펙 strict `tsc --noEmit` 종료 0. PG 표적: `env -u RUST_LOG COMPOSE_PROJECT_NAME=ideapot-1314-k5-tracer-fix /tmp/ideapot-e2e-narrow.sh pg '/tracer.spec.ts$'`, 내부 compose 종료 0, 4 passed(브라우저 5.1 s, 수정 시험 439 ms, 전체 556 s). 정확한 명령·로그는 `/tmp/ideapot-1314/k5-tracer-fix/`.
- Turso 표적: 같은 명령의 `turso` 실행, 내부 compose 종료 0, 4 passed(브라우저 5.6 s, 수정 시험 842 ms, 전체 468 s). 전체 K5 판정과 성능 측정은 이 표적 검증에 포함되지 않는다.

#### K5 재개 — 최종 전체 실행과 표적 측정

- 제품 코드는 바뀌지 않아 위 cargo 게이트를 재실행하지 않았다. 첫 재개 PG `full/k5-restart-pg1`은 275 passed(23.6분), max 0.897초, ≥1초 0, ≥5초 0. 두 번째 `full/k5-restart-pg2`는 272 passed / 1 failed / 2 did not run(23.7분): `individualized-questions.spec.ts:379`이 `read_topic_understanding_reflected`의 pending 아닌 응답을 기다리다 실패. 같은 PG에서 정확히 한 번 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot COMPOSE_PROJECT_NAME=ideapot-1314-k5-rerun /tmp/ideapot-e2e-narrow.sh pg individualized-questions.spec.ts` 실행하여 3 passed, 내부 exit 0(`k5/restart-pg2-rerun.log`) — 단독 비재현. 이를 기록하고 연속 전체 두 번을 처음부터 다시 시작했다.
- 같은 트리에서 순차 실행: `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot COMPOSE_PROJECT_NAME=ideapot-1314-k5 /tmp/ideapot-1314/full/full-run.sh k5-renew-pg1` 및 같은 명령의 `k5-renew-pg2`, 각각 내부 종료 0, **275 passed / 86 files**, 23.5분·23.6분. `full/full-summary.mjs` 산출(`full/k5-renew-pg{1,2}/summary.md`):

| 실행 | n | max s | p50 | p95 | p99 | ≥1 s | ≥5 s | 비200 | 최대 겹침 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| M0 PG | 1720 | 12.450 | 0.063 | 0.419 | 1.875 | 33 | 5 | 13 | 6 |
| 최종 PG 1 | 1372 | 0.912 | 0.004 | 0.173 | 0.449 | 0 | 0 | 11 | 6 |
| 최종 PG 2 | 1372 | 1.076 | 0.004 | 0.172 | 0.456 | 1 | 0 | 10 | 6 |

- 두 PG 모두 S7 최대 <5초·≥5초 0·≥1초 ≤12 충족, pool slow acquire·timeout 0, 교착·1초 초과 잠금 대기 0. load1 2.9/3.1, PSI io some 평균 각각 0.0 %. 이어 Turso는 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot COMPOSE_PROJECT_NAME=ideapot-1314-k5-turso LOG_DIR=/tmp/ideapot-1314/k5/turso-final COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml:/tmp/e2e-turso-override.yml STAGES=e2e_turso /tmp/ideapot-32-gates.sh`, 내부 종료 0(1667초), **275 passed / 86 files**(27.6분). compose 로그·정리 기록은 `k5/turso-final/`.
- 표적 harness: `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot COMPOSE_PROJECT_NAME=ideapot-1314-k5-harness /tmp/ideapot-1314/harness/run.sh k5-final-fixed base` 종료 0, 이어 짝 기준선은 `MEASURE_REPO=/mnt/build/wt-ideapot-m1-base COMPOSE_PROJECT_NAME=wt-ideapot-m1-base`로 같은 환경·명령의 `k5-final-baseline-retry base` 종료 0. 첫 기준선 시도 `k5-final-baseline`은 checkout의 `node_modules` 심볼릭 링크가 컨테이너 밖을 가리켜 `@playwright/test`를 찾지 못해 종료 1(측정 없음); 이 checkout에 의존성 복사 후 재실행했다. 설정은 N={50,200,350}, c={1,3}, quiet/writing, 각 3회.
- N=350·c=3 방문→ready rep max의 중앙값 [최소, 최대], 초: 최종 quiet **0.673 [0.669, 0.684]**, writing **0.686 [0.684, 0.687]**; 짝 기준선 quiet **8.317 [8.144, 9.141]**, writing **8.236 [8.202, 8.794]**; M0 quiet 18.04 [16.86,24.96], writing 17.84 [10.99,21.23], M1 0.78/0.81. 중앙값과 최대 띠 모두 M0 및 짝 기준선 각각의 50% 이하(`k5/harness-decision.md`) → **S7 harness PASS**. 최종 측정의 350 단독 catch-up 뒤 version UPDATE 0(기준선 701), commit 직후 1 → 다음 0. 최종 load1 1.2–1.4·PSI io some 0%; 짝 기준선 load1 6.2–8.6·PSI io some 3.8–8.9%. 두 harness pool 경고·교착·1초 초과 잠금 대기 0.
- 각 전체·harness 시작 전 `df -h /mnt/build`: 165 GiB, 기준선 재시도 190 GiB; 끝 189 GiB. prune 없이 순차 실행; compose 프로젝트 없음, `ideapot-32-pg186` Up, 루트 `target` 없음(`k5/final-teardown.log`). 모든 원 로그는 `/tmp/ideapot-1314/`에 유지했고 기준선 checkout `/mnt/build/wt-ideapot-m1-base`도 남겼다.

## Design Notes

**비용 분해(왜 느린가).** 단독 측정에서 홈 읽기는 사안당 약 14 ms로 거의 선형이다(`drive.log`: 200개 2.74–2.93초). 사안 하나는 barrier 트랜잭션 둘(세션이 있으면 넷)과 pool 읽기 몇 개이고, barrier 트랜잭션 하나는 왕복 9회 이상 + 쓰기 commit이다(Code Map). 전체 e2e에서는 세 persona의 페이지·SSE 인가(`notification_policy_snapshot`)·명령이 모두 **하나의 배타 잠금**을 나눠 쓰므로 홈 읽기 셋이 겹치면 셋 다 약 3배가 된다(A3: 동시 셋 12.6–13.4초). 그래서 고칠 곳은 (1) 읽기끼리의 직렬화와 (2) 읽기마다의 쓰기, 그다음 (3) 사안 수에 비례하는 트랜잭션 수다. (1)(2)는 adapter 안 한 함수(K1), (3)은 포트·application·세 adapter(K1b)다. 사안별 병렬화(13.13 P2)는 배타 잠금 아래 이득이 없고 K1 뒤에도 pool 5를 한 요청이 다 쓰게 하므로 하지 않는다. 예상[INFERENCE]: K1 뒤 단독 비용은 쓰기·flush·INSERT가 빠져 줄고(M0 귀속 실험이 크기를 정함), 동시 읽기는 서로를 기다리지 않아 전체 실행의 최대가 단독 비용(350개 약 3–5초) 근처로 내려온다 — 그 위가 남으면 K1b.

**K1 — PG 읽기 빠른 길(plan-only 이름: `begin_topic_projection_read`는 그대로 두고 안을 둘로).**

1. 빠른 길: `BEGIN` → `SET TRANSACTION ISOLATION LEVEL READ COMMITTED, READ ONLY` → `SELECT pg_advisory_xact_lock_shared($1, $2)`(같은 키) → 버전 행 조회(쓰기 없음; 행이 없으면 2로) → `MAX(sequence_number)` → `checkpoint >= head`면 이 트랜잭션을 돌려준다(호출자 질의가 같은 트랜잭션에서 돈다).
2. 지금 경로: 1에서 행이 없거나 뒤처졌으면 그 트랜잭션을 `ROLLBACK`하고 HEAD의 함수 본문(배타 + `ensure` + 따라잡기 + `advance`)을 **바이트 그대로** 새 트랜잭션에서 돈다. 지금 경로 안에서 창이 비었으면 `advance`를 건너뛰어도 같은 뜻이지만(CAS가 같은 값) 이 엔트리에서는 바꾸지 않는다 — 변경을 한 곳에 묶는다.
3. 정확성: 쓰기는 모두 배타를 먼저 잡으므로(Code Map) 공유를 쥔 동안 어떤 쓰기도 sequence를 할당·commit하지 못한다 → 그 트랜잭션 안의 READ COMMITTED 문장들은 모두 같은 commit 상태를 보고, `MAX(sequence_number)`는 HEAD와 같은 watermark 불변식을 지킨다(`pg/ledger.rs:88-100`). 읽기끼리는 쓰기가 없으므로(`READ ONLY`가 강제) 서로 막을 이유가 없다. 따라잡기는 배타에서만 쓴다.
4. 교착: 한 트랜잭션은 한 모드만 잡는다(승격 없음). 공유 대기자는 대기 중인 배타 뒤에 줄을 서므로(PostgreSQL 잠금 대기열) 쓰기가 굶지 않는다. 어떤 adapter 메서드도 barrier 트랜잭션 안에서 다른 barrier 트랜잭션을 열지 않는다(지금도 배타 + 배타면 스스로 막히므로 없음 — 빌더가 8곳을 다시 확인). 명령 guard는 다른 키·다른 pool·세션 단위이고 guard → barrier 순서만 있다.
5. 하지 않는 것: commit이 checkpoint를 올리게 하는 것(commit 뒤 첫 읽기 하나가 따라잡기를 맡는 지금 뜻 유지 — commit·13.6 무변경), `load_events_after_global`의 공유화(SSE replay 경로, 별도 계약), 잠금 없는 읽기.
6. 시험(plan-only 이름, `pg_workbench.rs`, `#[ignore = "requires DATABASE_URL when run explicitly"]`): `pg_caught_up_topic_reads_share_the_ledger_barrier`(따라잡힌 뒤, 시험 연결이 `pg_advisory_xact_lock_shared`를 쥔 채로 `workbench_snapshot`·`list_topics`가 끝남; 같은 시험이 배타를 쥐면 읽기가 풀릴 때까지 끝나지 않음 — 두 극), `pg_a_caught_up_topic_read_writes_nothing`(읽기 전후 버전 행의 `xmin`·`ctid` 같음), `pg_a_topic_read_behind_the_ledger_catches_up_first`(`PgLedgerWriter::append`로 projection 없이 사안 사건을 넣은 뒤 읽기가 그것을 반영하고 checkpoint가 head), `pg_a_topic_read_during_a_held_writer_sees_the_commit_whole`(배타를 쥔 쓰기가 사건 여럿을 넣고 머무는 동안 읽기는 끝나지 않고, 풀리면 전부를 봄), `pg_an_abandoned_topic_read_releases_the_barrier`(배타 보유자 뒤에서 공유를 기다리는 읽기 미래를 `tokio::time::timeout`으로 버리고 보유자를 풀면 5초 안에 다른 연결이 배타를 잡고 pool이 연결을 다시 내줌 — K2 시한의 PG 쪽 정리, Design Notes "F3"). 시간 단언은 "끝나지 않음"을 `tokio::time::timeout` 200 ms로 보고 "끝남"은 넉넉한 5초 한도로 본다(고정 대기 없음).

**DP-perf와 K1b — 여러 사안 한 번 읽기(조건부).**

- 포트: `WorkbenchReadPort`에 기본 구현 있는 메서드 하나(plan-only `workbench_snapshots(&self, topic_ids: &[Uuid]) -> Result<Vec<Option<WorkbenchSnapshot>>, PortError>`, 기본 = `workbench_snapshot`을 차례로) — 시험 wrapper 약 50곳과 memory는 그대로 컴파일되고 호출 순서도 같다.
- PG·Turso 덮어쓰기: barrier(공유/지금 경로) 한 번 아래에서 접근 행(`= ANY($1)`), 후보 흐름(사안 흐름 + `topic_workbench_stream_projection` + 산출물 연결)을 사안별로 구한 뒤 흐름 합집합의 사건을 한 번 읽어 사안마다 나눠 담고, `topic_artifact_snapshot`(`ports/workbench.rs:27-65`)을 사안마다 부른다 — 사안마다 단건 결과와 같은 값. 여러 사안에 걸린 산출물 흐름(SQL backend는 첫 사안에 귀속 — `attributes_streams_to_first_topic` `persistence.rs:94-97`)을 같은 규칙으로.
- application: 범위 없는 읽기만 목록 → 스냅샷 묶음 한 번 → 사안마다 지금의 하위 읽기(`Pinned`로 그 스냅샷을 씀)와 **사안마다** 끝 재확인(`topic_access_snapshot`)을 그대로. 한 사안이 `Conflict`면 그 사안만 지금의 `read_topic`(단건)으로 다시. 범위 있는 읽기·`mark_attention_read`의 범위 있는 경로는 무변경.
- conformance 새 시나리오(plan-only `workbench_snapshots_match_single_reads`): 세 사안(하나는 없는 id, 하나는 두 사안에 걸린 산출물)의 묶음 결과 = 단건 결과들, transcript 한 줄.
- 호출 순서(코드로 확인): 기존 홈 읽기 시험은 `Interleaving` wrapper(`application/tests/attention.rs:210-300`)로 **한 사안**의 `workbench_snapshot`(첫 스냅샷)과 `topic_access_snapshot`(끝 재확인)만 세고 다른 사안은 그대로 넘긴다(`:264-283`, `:285-300`). wrapper는 새 메서드를 덮어쓰지 않으므로 K1b의 **기본 구현**(`workbench_snapshot`을 목록 순서대로)이 불리고, 그 사안의 호출 번호는 "1 = 스냅샷(묶음 안), 2 = 끝 재확인, 충돌이면 단건 `read_topic` 재시도로 3·4…"로 지금과 같다 — `a_removal_after_the_sub_reads…`(:2776, 호출 2회)·`a_topic_that_keeps_changing…`(:2821, 재시도 = 2 × per_attempt)·`a_changing_topic_is_read_again_up_to_three_times`(:2853)·`the_reflected_position_is_the_minimum_of_every_read`(:2884, 호출 1과 마지막)의 단언이 무변경으로 맞는다. 바뀌는 것은 다른 사안의 첫 스냅샷이 이 사안의 하위 읽기보다 먼저 온다는 사안 사이의 순서뿐이고, 이 시험들은 그것을 보지 않는다. 그래서 묶음의 위험은 PG·Turso **덮어쓰기**(시험 wrapper가 지나지 않는 경로)에만 있다 — 새 conformance 시나리오와 G8이 그것을 본다. 기존 단언을 바꿔야 하면 B6.

**F3 — 서버 시한(S4 (A)).** `read_attention_reflected`에서 `topic_id`가 없을 때만 `service.read_reflected(…)`를 `tokio::time::timeout(HOME_READ_DEADLINE)`(plan-only 상수, 20초, server cfg)으로 감싸고 시간이 넘으면 `AttentionError::Storage`의 기존 문장 `"unavailable"`로 답한다. **sqlx 0.9의 버림 동작(코드로 확인):** 미래가 버려지면 열린 `Transaction`의 drop이 `ROLLBACK`을 연결의 쓰기 버퍼에 쌓기만 하고(`sqlx-core-0.9.0/src/transaction.rs:265-279`, `sqlx-postgres-0.9.0/src/transaction.rs:62-71` → `connection/mod.rs:131-140` `queue_simple_query`), `PoolConnection`의 drop이 반납 task를 spawn한다(`sqlx-core-0.9.0/src/pool/connection.rs:199-210`). 그 task는 반납 전에 `ping`(`sqlx-postgres-0.9.0/src/connection/mod.rs:180-188`)으로 `wait_until_ready`(`:94-108`)를 부르는데, 이것이 쌓인 `ROLLBACK`을 보내고 **진행 중이던 문장의 `ReadyForQuery`까지 모두 받아 낸 뒤** 연결을 pool로 돌려준다(오류면 강제로 닫음, `pool/connection.rs:308-326`). 서버 쪽 문장은 취소되지 않는다(`pg_cancel_backend` 없음). 결과: (1) HTTP 연결은 시한 순간 풀린다 — F3의 목적. (2) PG 연결은 그 순간 진행 중이던 문장 하나가 끝나고 `ROLLBACK`이 돌 때까지 pool 계수에 남는다(반납 대기 중에도 `Floating`이 자리를 쥠, `:213-219`); 홈 읽기의 문장은 짧은 질의이거나 barrier 대기이고, barrier 대기는 앞선 쓰기가 끝나면 풀리므로 이 지연은 한 문장 길이다. (3) xact 잠금(공유·배타)은 그 `ROLLBACK`에서 풀린다 — 시한이 잠금을 오래 남기지 않는다. 반납 task가 끝나지 않는 경우(문장이 끝나지 않는 잠금 대기)는 시한 없이도 이미 막혀 있는 상황이라 새 위험이 아니다; 시험·측정에서 시한 뒤 `pg_stat_activity`에 그 백엔드가 1초 넘게 남으면 B3. 클라이언트는 바뀌지 않는다: `HomeReads.settled()`가 실패 답에서도 풀리고(`attention.rs:1209`) 목록은 지금의 실패 줄과 `Read again`(`failed` `:1168`)을 보인다. `mark_attention_read`에는 시한을 두지 않는다(명령 — 끝까지 가거나 지금처럼 실패). 20초 = S7 문턱 5초의 4배, e2e `attentionRead` 60초 안. 서버 시험(plan-only `a_home_read_past_its_deadline_answers_unavailable`): 늦추는 읽기 포트 wrapper + `tokio::time::pause`로 시한을 넘김 → `"unavailable"`, 같은 wrapper로 사안 집합만 다르게 해도 같은 응답. PG에서의 연결·잠금 정리는 K1의 PG 시험 하나로 본다(plan-only `pg_an_abandoned_topic_read_releases_the_barrier`: 공유 barrier를 쥔 읽기 미래를 `tokio::time::timeout`으로 버린 뒤 5초 안에 다른 연결이 배타 barrier를 잡을 수 있고 pool이 다시 연결을 내줌).

**web single-flight(S5 (A)).** `live_updates.rs`에 helper 하나(plan-only `ReadFlight` — hook마다 `use_hook`으로 한 개)를 두고, 각 hook은 `use_resource`/`use_effect` 구조·`PanelRead` 타입·latch·recovery를 그대로 둔 채 그 미래 안의 `read_reflected(...)` 호출만 `flight.read(minimum, pause, || fetch(...))`로 바꾼다. 불변식:
1. HTTP 요청은 hook의 scope에 `spawn`한 task가 보낸다(버려지는 run의 미래와 분리) — 그래서 run이 버려져도 "회선에 있음" 표시는 그 요청이 실제로 끝날 때 풀린다.
2. 새 run은 회선에 요청이 있으면 그것이 끝나기를 기다린 뒤(그 답은 적용하지 않음) 자기 최소로 보낸다; 그 사이 또 run이 생기면 앞 run은 버려지므로 정확히 하나만 뒤따른다(HomeReads의 "trailing 1").
3. 묶음 대기(`pause`)는 helper가 "첫 미처리 이유 시각"으로 잰다 — run이 재시작돼도 다시 300 ms를 기다리지 않는다(굶김 없음). 프레임 attention의 300 ms는 `read_topic_attention`에서 helper로 옮긴다.
4. 첫 읽기: 연결이 아직 말하지 않았으면(`live.notification` 없음, `epoch` 0, 로그인한 브라우저) 첫 프레임 또는 `FIRST_FRAME_WAIT_MS` 뒤 한 번 — `HomeReads`와 같은 상수·같은 판정(`attention.rs:1081-1087`, `:1120`). 다른 화면에서 옮겨 온 경우는 기다리지 않는다.
5. reset 전에 보낸 요청의 답은 적용하지 않는다(`epoch` 비교, `attention.rs:1194-1208`와 같은 꼴). `Pending` 재시도(250 ms)는 한 비행 안.
6. 시험(plan-only 이름): helper 단위 — `one_flight_keeps_one_request_on_the_wire`(씨앗 64 × 200단계 퍼즈, 13.13 `no_sequence_puts_two_home_reads_on_the_wire`와 같은 꼴), `a_change_during_a_flight_reads_once_after_it`, `a_burst_does_not_restart_the_pause`, `an_answer_sent_before_a_reset_is_not_applied`, `the_first_read_waits_for_the_first_frame_and_falls_back`; hook 수준(server 빌드 VirtualDom, 가짜 fetch를 시험이 붙잡음 — 13.13 hook 시험과 같은 꼴) — `home::tests::the_topic_list_keeps_one_read_on_the_wire`, `expert_records::tests::{sent_requests_keep_one_read_on_the_wire, incoming_requests_keep_one_read_on_the_wire}`, `topic_frame::tests::a_panel_read_keeps_one_request_on_the_wire_and_reads_once_after_it`(attention과 impact 두 `FrameRead`로), `attention::tests::the_topic_attention_read_is_not_starved_by_a_burst`. 기존 latch·recovery·refusal 시험은 무변경 통과해야 한다(못 하면 B10).

**e2e(K3e).** 새 시험 하나(`attention-surfaces.spec.ts`, 영어, plan-only 제목 `the topic's attention list keeps one read on the wire and is not starved by a burst of changes`): 관찰자가 사안 개요를 열고, 사안 범위 attention 읽기(`read_attention_reflected`, `topic_id` 있음)를 `attention-list.spec.ts:330`의 장치(요청 세기 + 하나 붙잡기, `support.ts`로 일반화)로 붙잡은 동안 주인이 CLI로 기록 셋 → 회선에 그 읽기 하나, 풀면 마지막 변경 cursor로 정확히 하나 더, 그동안 `goto` 안 막힘; 그리고 붙잡지 않은 채 기록을 잇달아 할 때 목록이 그 변경들을 보임(굶김 없음 — 고정 대기 없이 `expect.poll`). 수치 275 tests / 86 files(다시 셈).

**측정 harness(S6 (A), S8 (A), 저장소 밖 `/tmp/ideapot-1314/`).**
- `harness/measure.spec.ts` + `measure.config.ts` + `drive.sh`: 12.25 `measure.spec.ts`를 본떠 CLI 시드로 `tracer_consultant`(+ observer·owner 구성원)의 사안을 N까지 늘리고, 단계마다 동시 c개의 브라우저 context가 같은 순간 `goto("/")` → 각 페이지의 범위 없는 홈 읽기 `status: ready`까지 시간(13.13 이후 페이지당 한 읽기)을 적는다; 조용한 경우와 owner가 1.5초마다 기록하는 경우. 같은 compose 스택에서 앱·PG 로그를 남기고(`docker compose logs`), `pg_stat_database`의 `xact_commit`를 단독 읽기 전후로 읽는다. 각 (N, c, 경우) 3회.
- 귀속: 같은 harness를 PG override(`postgres -c synchronous_commit=off`)로 N=200·350, 조용, c ∈ {1, 3}.
- 전체 실행: `final2-run.sh` 방식(게이트 `e2e_pg` 뒤 `docker compose logs app-e2e` 보관, PG 로그 override `pg-measure.yml`) + `cm-compare.mjs` 표.
- 원 수치·표는 Notes와 deferred-work 새 절에 복사한다(지워질 수 있음).

**리뷰 초점(R).** 성능/동시성: 빠른 길의 watermark 논증, 승격 없음, 8개 호출자 중 barrier 트랜잭션 안에서 다른 barrier 트랜잭션을 여는 곳 없음, 시한이 버린 미래의 연결·잠금 정리, pool 5에서의 대기, single-flight task의 수명(unmount·reset). security/privacy(AD-8): 빠른 길이 접근 행 읽기를 건너뛰지 않음, K1b가 목록 밖 사안을 읽거나 돌려주지 않음·사안별 끝 재확인 유지, 시한 응답이 대상과 무관, 로그·metric에 새 필드 없음. intent: S1–S8 선택과 Never 목록.

**문서(K4).** README PG 단락(:173-188 근처): projection 읽기는 따라잡힌 상태면 ledger barrier를 공유로 잡아 서로 막지 않고 쓰지 않으며, 원장이 앞서면 한 읽기가 배타로 따라잡는다; commit·원장 쓰기는 배타 그대로; pool 크기는 그대로(S2 (A)). CONVENTIONS :270-286: 예외 목록을 S5 (A) 밖의 hook만으로 줄이고 helper 이름(`live_updates`)을 기준으로 더하며, F3 문장을 "홈 읽기는 서버가 20초 안에 답하거나 `unavailable`로 끝낸다(브라우저는 요청을 끊지 못함)"로. deferred-work 새 절 「Deferred from: epic-pilot-readiness 14 home read cost (날짜)」: 바뀐 것, M0·M1·최종 수치 표(원 로그 위치와 "지워질 수 있음"), S2 pool 대기 관찰(엔트리 11 입력), S3 색인 근거, S5 밖 hook 목록, K1b를 안 했다면 그 설계와 M1 수치, `load_events_after_global`의 배타 유지, 13.13 절 (i)(ii)(iii)에 "→ 13.14: …" 덧붙임(원문 유지).

**규모.** `oversized` — K1 약 80줄 + PG 시험 약 300줄; K1b(조건부) 포트 약 20줄, application 약 80줄, PG·Turso 각 약 150줄, conformance 약 120줄, 시험 약 200줄; K2 약 30줄 + 시험 약 80줄; K3 helper 약 200줄 + 단위 시험 약 300줄, hook 넷 각 약 20–40줄 + hook 시험 약 400줄; e2e 약 150줄; 측정 실행 harness 약 2시간 + 전체 e2e 4회(약 2.5시간).

## Verification

메인 검증자가 배치 끝마다 실행한다. A8 preflight(`RUST_LOG=debug` → `env -u RUST_LOG`, `RUST_BACKTRACE`, `RUSTFLAGS`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot` 상속, `IDEAPOT_*` 없음, `df -h /mnt/build`, `pgrep -a 'cargo|rustc'`·`docker ps`로 다른 실행 없음, `docker ps --filter name=ideapot-32-pg186`, `test ! -e target`)를 Notes에 적고, 첫 코드 변경 전 `git rev-parse HEAD`를 `baseline_revision`에 적는다. 로그 `/tmp/ideapot-1314/<batch>/`, 파이프에는 `set -o pipefail`, 원래 명령의 종료 코드를 적는다. 모든 cargo는 `env -u RUST_LOG CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`이고 한 번에 하나다.

**Commands:**

- 모든 코드 배치 공통: `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features server --all-targets -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`; `cargo xtask experience-check` -- `0 violations`; `--self-test` -- `19 rules each found …`.
- K1·K1b·K2·K3·K3e: Tasks의 "받아들임".
- conformance 바이트 비교(K1, K1b, K5): `cargo xtask conformance`는 보고서 디렉터리를 끝에 지우므로(`xtask/src/main.rs:66-68`, `:160-162`) 기준 transcript는 memory 스위트를 직접 돌려 남긴다 — 기준선 트리에서 한 번 `IDEAPOT_CONFORMANCE_REPORT=/tmp/ideapot-1314/conformance-base/memory.txt cargo test -p ideapot-application --test persistence_conformance -- --nocapture`, 배치 뒤 같은 명령을 `conformance-after/`로 → `diff` 0(K1b는 새 시나리오 줄 하나만). backend끼리의 같음은 `cargo xtask conformance`가 memory 기준으로 바이트 비교한다(`:133-154`).
- 측정: M0·M1 Design Notes "측정 harness"; DP-perf 판정 줄을 Notes에.
- **narrow(K3e, 스펙 하나씩, PG와 Turso 둘 다):** `attention-surfaces.spec.ts`, `attention-list.spec.ts`, `live-updates.spec.ts`, `app-shell.spec.ts`, `topic-screen.spec.ts`, `topic-workbench.spec.ts`, `impact-review.spec.ts`, `impact-area.spec.ts`, `invariant-impact.spec.ts`, `expert-request.spec.ts`, `expert-response.spec.ts`, `expert-and-checks.spec.ts`, `alignment-consensus.spec.ts`, `consensus.spec.ts`, `concept-relations.spec.ts`, `relation-list.spec.ts`, `artifact-attention.spec.ts`, `client-relay-attention.spec.ts`, `handoff-delivery.spec.ts`(SSE를 붙잡는 첫 프레임 대체 경로), `overview-decision-usability.spec.ts`, `work-mode.spec.ts`, `experience-gate.spec.ts`. 15초 시간 초과 하나는 같은 백엔드 단독 1회 재실행으로 분류(통과 = 부하, 실패 = 결함 → B7).
- 정적(K3e): `npm --prefix e2e run check:helpers`(`0 violations in 86 spec files`)·`check:helpers:self-test`·`report:self-test`; `tsc --noEmit`; dummy env `--list` = README 수치.
- **전체 게이트(K5):** `df -h /mnt/build` 뒤 `LOG_DIR=/tmp/ideapot-1314/gates STAGES="fmt clippy workspace_test pg_ignored conformance xtask_verify wasm_build wasm_clippy license" /tmp/ideapot-32-gates.sh` -- `summary.tsv` 모두 0; 추가로 `DATABASE_URL=… cargo test -p ideapot-adapters --features pg --test pg_command_guard --test pg_projection -- --ignored`.
- **최종 측정(K5, S8 (A)):** 같은 트리, 사이에 코드 변경 없음: PG 전체(`final2-run.sh` 방식, 앱 로그 보관) 2회 연속, Turso 전체 1회 -- 각 `--list` 수만큼 통과(PG 약 30–35분, Turso 약 25분, 짧은 마감 없음); 두 PG 실행의 `cm-compare.mjs` 표가 S7 (A)를 만족; M0·M1·최종 비교 표를 Notes와 deferred-work에.
- 끝: `test ! -e target`; `git diff --name-only <baseline_revision>`와 새 추적 안 된 파일이 Tasks 소유 목록 + 이 계획뿐(`docs/devcontainer-host-browser.md`는 이 엔트리 것이 아니며 건드리지 않음); `git diff --name-only <baseline_revision> -- migrations migrations-turso crates/domain crates/wire crates/kernel` 빈 출력; `.hex`·`wire_envelope.json`·`crates/web/src/i18n*` 변경 0; `rg -n 'serde_json::Value|#\[allow|std::time::Instant' $(git diff --name-only <baseline_revision> -- crates)`의 새 줄 0; `docker compose ls -a`에 남은 e2e 프로젝트 없음, `ideapot-32-pg186` Up.
- **가드**(하나씩 바꾸고 이름 붙인 시험의 실패를 관찰한 뒤 백업으로 복원, `sha256sum -c`로 바이트 확인, 실패 시험 이름·로그를 Notes에; 변형은 edit 도구로):
  - **G1** 빠른 길의 `pg_advisory_xact_lock_shared`를 배타로 → `pg_caught_up_topic_reads_share_the_ledger_barrier` 실패.
  - **G2** 빠른 길에서 barrier 잠금 문장을 지움 → `pg_a_topic_read_during_a_held_writer_sees_the_commit_whole` 실패.
  - **G3** 빠른 길에 `advance_projection_version`(UPDATE)을 되살림 → `pg_a_caught_up_topic_read_writes_nothing` 실패(`READ ONLY`면 오류로도 실패).
  - **G4** `checkpoint >= head` 판정을 늘 참으로 → `pg_a_topic_read_behind_the_ledger_catches_up_first` 실패.
  - **G5** helper에서 "회선에 있으면 기다림"을 지움 → helper 퍼즈와 hook 시험 다섯 실패, e2e 새 시험(PG) 실패.
  - **G6** 프레임 attention의 대기를 run마다 다시 300 ms로(옛 꼴) → `a_burst_does_not_restart_the_pause`·`the_topic_attention_read_is_not_starved_by_a_burst` 실패.
  - **G7** 시한 감싸기를 지움 → `a_home_read_past_its_deadline_answers_unavailable` 실패.
  - **G8**(K1b) PG 묶음에서 여러 사안에 걸린 산출물 흐름 귀속을 바꿈 → conformance PG transcript가 memory·Turso와 달라짐(`xtask conformance` 실패).
  - **G9**(K1b) 묶음 경로에서 사안별 끝 재확인을 지움 → `a_removal_after_the_sub_reads_drops_that_topic_without_an_error` 실패.

**Manual checks:**

- PG compose 앱에서 세 persona로 사안 300개 이상인 상태를 만들고(harness 스택) 홈을 열어 목록이 몇 초 안에 뜨고, 다른 창에서 기록하는 동안 사안 개요의 attention 목록이 `Loading attention items…`에 머물지 않음을 본다; DevTools 네트워크에서 페이지당 `read_attention_reflected`가 동시에 하나임을 본다. 결과를 Notes에.

## STOP 항목

**계획 단계: 닫힘**(사용자 결정 2026-11-26, Plan Change Log). S1–S8의 내용은 frozen 블록 "사용자 결정". 열린 사용자 질문은 없다. 코드 읽기로 닫은 것: sqlx 0.9의 버림 동작(Design Notes "F3" — HTTP는 즉시 풀리고 PG 연결·잠금은 진행 중 문장 하나 뒤 `ROLLBACK`에서 풀림), K1b 기본 구현의 사안별 호출 순서(Design Notes "K1b" — 기존 단언 무변경). 남은 불확실성은 빌드 중 결정 지점이다: WAL flush가 비용의 몇 %인지(M0 귀속 — 결정에는 쓰지 않고 기록만), K1 뒤 수치가 DP-perf를 넘는지(M1 → S1 규칙으로 K1b 자동 결정), PG·Turso 묶음 덮어쓰기가 단건과 같은지(K1b → G8, B2), 시한 뒤 백엔드가 남는지(K2·K1 시험 → B3), helper가 `PanelRead` 타입·latch·recovery 무변경으로 들어가는지(K3 → B10), 프레임 첫 표시 지연(K3e narrow → B7).

**빌드 중 발견하면 멈추고 보고(괄호 안이 기본값):**

- **B1 — 경계 밖 변경이 필요하다**(wire·golden·`#[server]` 서명·카탈로그·이벤트·도메인·권한 규칙, commit·ledger 쓰기·guard, S2·S3 밖의 pool·migration). (멈춤.)
- **B2 — conformance transcript가 backend끼리 다르거나 기준선과 다르다**(K1b의 새 줄 하나 밖). (멈춤, diff와 함께.)
- **B3 — 교착·긴 잠금 대기**: 시험·harness·e2e에서 `deadlock detected`, 1초 넘는 잠금 대기 로그, 끝나지 않는 시험, 시한 뒤에도 남는 PG 백엔드·잠금. (멈춤, PG 로그·`pg_locks` 표본과 함께.)
- **B4 — 측정을 재현할 수 없다**: 같은 조건 3회의 중앙값 편차 ±30 % 넘음, 기준선 전체 실행의 최대가 5초 미만(개선을 보일 수 없음), 측정 도중 호스트에 다른 빌드. (멈춤 — 조건을 고정해 다시 재거나 사용자 결정.)
- **B5 — 수용 미달**: K1(+ K1b) 뒤 최종 PG 실행이 S7을 못 넘음. (멈춤, 표와 함께 — 다음 후보(pool·색인·commit의 checkpoint 전진)를 증거와 함께 제시.)
- **B6 — 결과가 바뀐다**: 항목 집합·순서·문장·`announce`·반영 위치·`Pending` 판정, 기존 홈 읽기 시험(:2722-2918)의 단언을 바꿔야 함. (멈춤.)
- **B7 — 단독 재실행에서도 실패하는 e2e, 또는 수정이 단언 약화·한도 증가·고정 대기 없이 안 됨.** (멈춤.)
- **B8 — 실행 규칙을 지킬 수 없다**(`/mnt/build` 부족이 prune 뒤에도, compose 겹침, `ideapot-32-pg186` 꺼짐). (멈춤; 디스크는 `mnt-build-maintenance`.)
- **B9 — S5 (A) 밖의 hook이 측정에서 요청을 쌓는다**(narrow·최종 실행 트레이스에서 한 페이지 한 읽기의 동시 요청 >1). (기록하고 계속 — 기본; 그 hook이 시간 초과를 만들면 멈춤.)
- **B10 — helper 적용에 `PanelRead` 타입·latch 계수·recovery run·`test_support.rs`의 넓은 변경이 필요하다.** (멈춤, 질문.)

**위험.**
1. 동시성(가장 큼): 공유 barrier의 정확성은 "모든 쓰기가 배타를 먼저 잡는다"에 기댄다. 새 쓰기 경로가 barrier 없이 `events`에 쓰면 깨진다 — K1 시험 G2·G4, R의 동시성 렌즈, README 문장으로 규칙을 남긴다.
2. 교착: 승격 금지와 "barrier 트랜잭션 안에서 또 열지 않음"으로 막는다; B3.
3. 3 backend 의미 동등(K1b): 여러 사안에 걸린 산출물 흐름의 귀속이 backend마다 다르다(`attributes_streams_to_first_topic`) — 새 시나리오와 G8.
4. AD-8: K1b·시한이 접근 판정·응답을 바꾸지 않아야 한다 — 사안별 끝 재확인 유지(G9), 시한 응답 동일성 시험, R의 security 렌즈.
5. web 범위: `use_panel_read_while` 하나가 프레임 읽기 약 10종을 바꾼다 — 첫 표시가 첫 프레임만큼 늦어질 수 있다(13.13 위험 (4), 약 0.3초) [INFERENCE] — narrow 22개 × 두 백엔드.
6. 측정 비용과 잡음: 전체 e2e 4회 + harness; 한 checkout 직렬 — 다른 엔트리(12.26)의 e2e와 겹칠 수 없다.
7. pool 5: 빠른 길로 읽기가 병렬이 되면 pool이 새 병목이 될 수 있다 — S2 (A)는 기록만, B5에서 후보로.

**롤백.** 배치마다 별도 커밋. K1은 adapter 한 함수라 커밋 되돌림만으로 지금 경로로 돌아가고 스키마·데이터 변경이 없어 배포 롤백에 순서 제약이 없다(옛 바이너리와 새 바이너리가 같은 DB에서 섞여 돌아도 둘 다 쓰기 전에 배타를 잡으므로 안전 [INFERENCE: 섞인 배포에서 새 바이너리의 공유 읽기와 옛 바이너리의 배타 읽기는 서로를 막을 뿐 틀리지 않음]). K1b는 포트 기본 메서드라 PG·Turso 덮어쓰기만 되돌려도 동작이 지금과 같다. K2는 상수와 감싸기 하나. K3는 helper 적용을 hook별로 되돌릴 수 있다. S3 (B)를 고르면 색인 migration은 앞으로만(옛 바이너리는 색인을 무시) — 롤백 때 지우지 않는다.

**의존 이름(모두 확인(HEAD) `cfd7a18`; plan-only는 표시).**
- application: `services::attention::{read_reflected :268, read_topic :370, member_snapshot :386, read_topic_once :403, TOPIC_READ_ATTEMPTS :60}`, `attention/pinned.rs::{Pinned :12, PinnedSessions :57}`, `attention/settings.rs:189`, `ports::workbench::{WorkbenchSnapshot :16, topic_artifact_snapshot :27, WorkbenchReadPort :68}`, `ports::topic::TopicListPort :34`, `ports::access::AccessReadPort :23`, `testkit::commit_memory :635, :713`, `testkit::conformance::persistence::{PersistenceHarness :89, run :219, concurrent_reads :3634, in_flight_reads :3729}`.
- adapters: `pg::topic_store::{command_guard_limit :45, PgTopicStore :108, commit :435, begin_topic_projection_read :1624, list_topics :1760, topic_access_snapshot :1803, topic_access_snapshots :1829, workbench_snapshot :1863, read_topic_access_row :1927, notification_policy_snapshot :1949, session_content :910, session_facts_for_topic :1082, topic_content :1103, expert_exchanges_for :1214}`, `pg::projection_state::{ensure_projection_version_row :42, read_projection_version :58, advance_projection_version :83}`, `pg::ledger::{PG_ADVISORY_LEDGER_NS :101, PG_ADVISORY_LEDGER_BARRIER :102, append :143, load_events_after_global :425}`, `turso::topic_store::{catch_up_topic_projections :59, workbench_snapshot :889}`; 시험 `tests/pg_workbench.rs`, `tests/pg_ledger.rs:716`.
- server: `main.rs:183-188`(pool 5), `compose_pg :73`, `otel.rs:352 observe_request`; 시험 `tests/attention_access.rs`.
- web: `attention::{read_attention_reflected :115, read_ports :81, HomeReads :1004, use_home_attention :1078, read_home_list :1182, FIRST_FRAME_WAIT_MS :1226, read_topic_attention :1283, use_attention_read_from :1301}`, `topic_frame::{PanelRead :347, use_panel_read :404, use_panel_read_while :612, use_topic_read_from :741}`, `home.rs:149-178`, `expert_records.rs:760, :1001`, `workspace_nav.rs:165`, `workbench.rs:318`, `live_updates::{LiveState :8, use_minimum :52, reflected :87, read_reflected :107}`, `test_support.rs:375-573`.
- 외부: `dioxus-fullstack-0.7.9/src/client.rs:153` `new_gloo_request`(abort signal 없음).
- e2e: `support.ts` `readyResponse :2284`, `attentionText :2697`, `attentionRead :2707`, `countPosts :4173`; `attention-list.spec.ts:330, :391, :453, :531`; `playwright.config.ts:5`; README :1363.
- 저장소 밖: `/tmp/ideapot-e2e-narrow.sh`, `/tmp/ideapot-32-gates.sh`, `/tmp/ideapot-125-measure/*`, `/tmp/ideapot-1313/{run-full.sh, final2-run.sh, cm-compare.mjs, analyze.mjs, pg-measure.yml}`.
- plan-only: 빠른 길(`begin_topic_projection_read` 안), `WorkbenchReadPort::workbench_snapshots`, conformance `workbench_snapshots_match_single_reads`, `HOME_READ_DEADLINE`, `live_updates::ReadFlight`, PG 시험 다섯·서버 시험 하나·web 시험(Design Notes), e2e 새 시험 하나, `/tmp/ideapot-1314/`.
