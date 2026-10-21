---
title: 'SSE 변경 알림: 연결별 ledger cursor, 수신자별 AD-8 판정, 권한 재확인 신호, 최소 반영 위치 재조회'
type: 'feature'
ticket: '8'
created: '2026-10-20'
status: 'built'
baseline_revision: '3264e3533be6a6ce0eff3b441a249bc6b77723ff'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: [quick]
review_loop_iteration: 0
followup_review_recommended: true
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: [oversized]
deferred: []
---

<intent-contract>

## Intent

**Problem:** `/api/events`는 레거시 계약이다. 구독할 때 한 번 정한 사안 stream 범위로 전체 이벤트 payload를 보내고, 십진수 전역 ledger 위치를 SSE `id`로 쓴다. presence 같은 임시 frame도 섞는다. 전송은 무제한 큐이고, cursor는 보내기 전에 전진한다. 자료·주장·공유·세션 stream의 변경은 범위에 없어 전달되지 않는다. 권한이 줄어도 신호가 없고, web의 사안 화면은 SSE를 쓰지 않아 새로고침해야 변경이 보인다. AD-15를 충족하지 못한다.

**Approach:** `/api/events`를 AD-15 알림 전용 endpoint로 바꾼다. 연결마다 서버 안 cursor로 전역 ledger를 bounded page로 순서대로 읽는다. 이벤트마다 `AccessService`가 이 수신자에게 알릴지, 권한 재확인 신호를 보낼지 판정한다. 알림은 버전 있는 `ChangeNotificationWire`로, 이름이 하나인 SSE event와 불투명 cursor token에 실어 보낸다. web은 받은 token을 최소 반영 위치로 붙여 일반 조회로 화면을 다시 읽는다. 재확인 신호를 받으면 보호 상태를 먼저 지운 뒤 다시 읽는다. 관리자 CLI에 기존 작업면 명령 실행을 더하고 `e2e/live-updates.spec.ts`로 검증한다.

## Boundaries & Constraints

**Always:**
- 채널은 하나다(AD-15). 서버→클라이언트 push는 `/api/events` 하나로만 한다. SSE event 이름은 `change` 하나이고, data는 `wire`의 `ChangeNotificationWire { schema_version, kind: ChangeKind, topic_id: Option<Uuid>, cursor }`뿐이다. SSE `id`와 `cursor`는 같은 token이다. 쓰기는 SSE로 하지 않는다.
- 전달 loop 규칙:
  - 연결마다 서버 안에 cursor를 둔다. `LedgerReaderPort`로 commit-safe 전역 순서를 bounded page로 읽고, 재전송과 실시간 전달은 같은 loop를 쓴다.
  - 다른 프로세스(CLI)의 commit은 polling으로 찾는다. doorbell(같은 프로세스 신호, 기존 LISTEN/NOTIFY 전달기)은 읽기를 앞당길 뿐이며 정확성은 여기에 기대지 않는다.
  - cursor는 알림을 보낸 뒤나, 보내지 않기로 판정한 뒤에만 전진한다.
  - 전송은 bounded다. 기한을 넘기거나 실패하면 연결을 끊고, 재연결 재전송으로 복구한다. 유휴 연결은 SSE keepalive comment로 유지한다.
- 시작 규칙:
  - `Last-Event-ID`가 없으면 현재 commit-safe head에서 시작하고 과거는 재전송하지 않는다. 첫 이벤트는 `resync`다.
  - 유효한 `Last-Event-ID`면 그 위치 다음부터 재전송하고, 첫 이벤트는 `access_recheck`다.
  - 위조·손상·다른 key·head를 넘는 token이면 head에서 시작하고, 첫 이벤트는 `access_recheck`다. 어느 경우도 응답 상태나 내용으로 위치를 드러내지 않는다.
  - `resync`와 `access_recheck`는 시작 위치의 token을 `id`로 가지며, `topic_id`가 없다.
- 판정(AD-8): 알릴지와 무엇을 알릴지는 `domain::access` 정책 함수와 `AccessService`만 정한다. 판정은 전달 시점의 최신 권한 사실로 한다. 사안을 볼 수 있다는 것만으로 알리지 않고, 바뀐 기록과 변경 종류를 볼 수 있을 때만 알린다(Design Notes 표). 레거시 이벤트와 `DataProcessingApproved`는 아무에게도 알리지 않는다.
- 권한 재확인 신호(`access_recheck`)는 권한을 줄이는 이벤트의 영향 대상에게만 보낸다. `TopicMemberRemoved`면 제거된 사람과, 그 사람이 그 사안에서 한 활성 공유의 수신자다. `ShareStopped`면 그 공유의 수신자다. 다른 사람은 보통 알림 규칙만 따른다.
- cursor token은 서버만 만들고 검증하는 AEAD token이며 기존 `CURSOR_KEY` ChaCha20Poly1305 형식이다. 숫자 위치나 간격을 드러내지 않는다. `CommitReceipt`, CLI 출력, SSE, 읽기의 최소 위치가 같은 codec 하나를 쓴다.
- 최소 반영 위치: 알림으로 시작한 재조회는 받은 token을 최소 위치로 보낸다. 서버 함수는 읽은 snapshot의 위치가 최소 위치보다 작으면 내용 없이 반영 대기 결과를 돌려준다. 그렇지 않으면 결과와 그 snapshot 위치의 token을 돌려준다. 결과와 위치는 한 읽기 snapshot에서 나온다(AI 세션 읽기 포함). 잘못된 token은 내용 없는 일반 오류다.
- web(AD-13) 규칙:
  - 연결은 탭마다 하나이며, 로그인한 화면에서만 연다.
  - 알림은 상태의 근거가 아니다. 화면은 서버 조회 결과만 보인다.
  - S-01 목록, S-02 작업면(S-04 공유 영역 포함), S-03 세션은 해당하는 알림을 받으면 기존 generation guard로 다시 읽는다.
  - 보통 재조회는 열린 폼의 입력, 기준 version, 포커스를 바꾸지 않는다. 낡은 version으로 제출하면 계속 `Conflict`다.
  - `resync`를 받으면 보호 상태를 지우지 않고 열린 화면을 모두 그 token을 최소 위치로 다시 읽는다. 첫 읽기와 stream 시작 사이의 변경을 놓치지 않기 위해서다.
  - 반영 대기면 지금 화면을 그대로 두고 다시 시도한다.
  - 갱신을 적용하면 포커스를 옮기지 않는 `role="status"` 안내를 재조회 한 번에 하나만 낸다.
- `access_recheck`나 모르는 `schema_version`·`kind`를 받으면 보호 상태를 먼저 지운다. 지울 것은 작업면, 자료 본문 캐시, 세션, 선택, 미리보기, 열린 폼이다. 그다음 일반 조회로 다시 받는다. 거부되면 기존 무누설 접근 불가 화면이 된다.
- 무누설: 볼 수 없는 기록의 ID·제목·존재·개수는 알림, token, 재확인 신호, status 안내, 접근성 이름, 페이지 제목 어디에도 나타나지 않는다. 로그에는 ID와 내용 없는 메타데이터만 남긴다.
- 이름은 `CONVENTIONS.md`의 Naming Lexicon을 따르고 금지 동사를 쓰지 않는다. UI 문구는 영어다.
- 레거시 cutover(AD-15의 채널 하나):
  - 지울 것은 레거시 SSE 계약(전체 이벤트 durable frame, 숫자 `Last-Event-ID`, presence·conflict·generation 임시 frame)과, 이 계약만 쓰던 코드다.
    - `/api/presence` route와 handler
    - `SseState`의 presence 구성, server와 web `AppState`의 presence 조립
    - `components/shell.rs`의 EventSource·heartbeat client
    - `AccessAuthorizationFilter`와, SSE가 `AuthorizationFilterPort`에 기대는 부분
    - `wire`의 `SseFrame` 계열과 레거시 계약 test
  - 실시간 gate 행(`xtask/src/gates/mod.rs:170-175`)은 남긴다. two-pole test 이름은 그대로 두고 새 전달 코드를 대상으로 다시 겨눈다.
  - presence library(application port·service·testkit, `adapters::presence`, `components/presence_chip.rs`, migration `0006`)는 손대지 않는다.
  - `/session/:id` 화면은 남지만 실시간 갱신은 없다.

**Never:**
- 자료 새 버전·철회와 최신 아님 표시(entry 11), 이해 정렬·입장(9), 결정 표명(10)
- 오프라인 표시 UI, 재확인 뒤 draft 보존, 스트림 도중 세션 재검증
- 새 도메인 이벤트, 마이그레이션, golden, 기존 이벤트 바이트나 token 형식 변경
- 기존 projection의 `ProjectionStorePort` 통합, presence 재설계, 양방향 채널
- DB 고유 알림에 정확성을 기대는 것, 클라이언트가 보낸 사용자 ID·범위를 믿는 것
- `crates/positive-controls/*` 변경

**Decisions (planner auto, 2026-10-20 — 사람 승인 아님):** (1) AD-15가 endpoint와 SSE event 이름을 하나로 정하므로 레거시 실시간 계약을 cutover한다. presence library 은퇴는 AD-15가 요구하는 새 AD로 미루고 deferred-work에 남긴다. (2) verify의 "CLI로 근거를 바꾸면"은 새 도메인 동작 없이 기존 `handle_workbench`로 `WorkbenchCommandWire`를 실행하는 `admin workbench --as <handle> --command <file>`이다. (3) 최소 반영 위치는 각 읽기 snapshot의 위치로 판정한다. deferred-work의 entry 8 항목은 bounded replay만 닫고, `ProjectionStorePort` 통합은 entry 13으로 옮긴다. (4) 재확인은 보호 상태를 지우므로 열린 폼의 draft도 사라진다. draft 보존은 오프라인 패턴과 함께 뒤로 미룬다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 보이는 자료 | 준호가 A의 S-02를 보고 있다. 민서가 CLI로 Topic members 자료를 등록한다 | 준호가 `material`(A)을 받는다. 새로고침 없이 다시 읽어 자료가 보인다 | — |
| 볼 수 없는 기록 | 민서가 Only me 자료를 등록한다 | 준호는 알림을 받지 않는다 | — |
| 볼 수 없는 사안·세션 | 지민이 구성원이 아닌 B가 바뀐다. 준호가 AI에 질문한다 | 지민은 알림을 받지 않는다. 준호만 `ai_session`을 받는다 | — |
| 공유와 중단 | 준호가 지민에게 공유한 뒤 중단한다 | 공유 때는 지민과 준호가 `share`를 받고 민서는 받지 않는다. 중단 때는 지민이 `access_recheck`, 준호가 `share`를 받는다 | — |
| 구성원 제거 | 지민을 A에서 뺀다 | 지민은 `access_recheck`를 받고 보호 상태가 지워져 접근 불가 화면이 된다. S-01에서도 A가 사라진다. 지민이 한 공유의 수신자는 `access_recheck`, 나머지 구성원은 `topic`을 받는다 | — |
| 재연결 | 유효한 `Last-Event-ID`. 끊긴 동안 보이는 commit이 있었다 | 첫 이벤트는 `access_recheck`다. 이어서 그 commit의 알림이 ledger 순서대로 온다 | — |
| 새 연결 | `Last-Event-ID` 없음 | head에서 시작하고 첫 이벤트는 `resync`다. 과거는 재전송하지 않는다 | — |
| 잘못된 token | 위조·손상·다른 key·head를 넘는 token | head에서 시작하고 첫 이벤트는 `access_recheck`다 | 위치를 드러내지 않음 |
| 반영 대기 | 최소 위치가 snapshot 위치보다 크다 | 내용 없는 반영 대기 결과. web은 화면을 두고 다시 시도한다 | 잘못된 token은 일반 오류 |
| 모르는 알림 | 모르는 version이나 kind | web이 `access_recheck`처럼 처리한다 | — |
| 느린 소비자 | 전송 기한을 넘긴다 | 연결을 끊는다. cursor는 마지막으로 보낸 알림에 있다 | 재연결 재전송 |
| 열린 폼 | 준호가 폼을 편집하는 중에 다른 commit 알림이 온다 | 폼 입력과 기준 version이 유지된다. 제출하면 `Conflict`다 | 기존 오류 표시 |

</intent-contract>

## Code Map

- `crates/server/src/sse/mod.rs:29-468`, `sse/tests.rs` -- 레거시 전송 전체다. 여기에는 무제한 `ServerEvents` 전송, 보내기 전에 전진하는 cursor, `parse_last_event_id`(:324), `replay_frames`(:339, 끝 204 reset), presence(:89-313), 250ms 조정(:34, :434-466)이 있다. 새 loop로 바꾼다. polling과 `SseHub`의 durable doorbell은 다시 쓴다.
- `crates/server/src/lib.rs:34-59`, `auth.rs:118-145,190-196`, `main.rs:73-175`, `changefeed.rs` -- route(`/api/events`, `/api/presence`), 보호 경로, composition(PG ledger, `PgTopicStore`, presence와 bus, hub, LISTEN/NOTIFY supervisor)이다. presence 조립과 route를 빼고, token codec과 `AccessService` 읽기 port를 SSE에 넣는다. changefeed는 doorbell로만 남긴다.
- `crates/application/src/ports/ledger.rs:126-144`, `ports/realtime.rs:7-98` -- `load_events_after_global`(page 한도 없음), `EventScope`, `ReplayBatch`, `validate_gap_free`. page 한도를 더한다. 한도로 page가 차면 watermark와 stream head도 그 page의 마지막 위치로 묶어 검증이 계속 성립하게 한다. 호출처는 LSP references로 모두 옮긴다.
- `crates/adapters/src/pg/ledger.rs:399-570` -- advisory barrier, commit-safe watermark, 무제한 `fetch_all`. page를 SQL `LIMIT`과 묶인 watermark로 읽는다. 메모리 구현 `application/src/testkit/{commit_memory.rs:271-326,fakes.rs:266-324,realtime_reader_stub.rs:84-113}`과 conformance suite(`testkit/conformance/persistence.rs`)에도 같은 계약을 둔다.
- `crates/adapters/src/pg/topic_store.rs:25-57` -- `CURSOR_KEY`와 private `cursor_token`(random nonce ChaCha20Poly1305, URL-safe base64). 공용 codec(application port와 adapters 구현, decode 포함)으로 옮긴다. 형식은 바꾸지 않는다. `:524-605` `session_content`는 projection, head, 이벤트를 따로 읽으니 한 snapshot으로 묶는다. `:770-1123` catch-up과 read snapshot은 barrier 아래에서 head까지 반영하므로 그 위치를 반영 위치로 쓴다. `:1126-1192`는 payload에서 topic ID를 찾는 본보기다.
- `crates/application/src/services/access.rs:42-279,479-520`, `ports/access.rs:9-30`, `crates/domain/src/access.rs:11-176` -- `topic_decision`, `session_decision`, `material_visible`, `shared_item_visible`, `sharing_states`, `visible_topic_ids`, `AccessAuthorizationFilter::resolve_scope`(사안 stream만 보므로 지운다). 알림 판정과 재확인 대상 계산을 여기에 더한다. `ports/ai_session.rs:111-124` `session_facts`, `services/sharing.rs:634-687`은 세션과 공유를 판정할 때 쓴다.
- `crates/domain/src/lib.rs:141-165` -- 닫힌 `DomainEvent`. 알림 대응은 Design Notes 표를 따르고 exhaustive match로 쓴다.
- `crates/wire/src/lib.rs:174-210,435-506` -- 결과·목록 cursor 문자열, `ErrorEnvelopeWire`, 레거시 `SseFrame`/`DurableFrame`/`EphemeralFrame`(지운다). 알림 wire와 반영 대기 결과 wire를 더한다.
- `crates/web/src/routes.rs` -- `load_topic_ai`(:328), `list_topics`(:554), `AppLayout`(:994, `/login`도 감싸므로 로그인한 화면에서만 연결한다), `TopicHome`(:1105, `list_generation` guard, `data-cursor`), `Topic`(:1262, 세션 signal은 topic ID가 바뀔 때만 복사된다), 접근 불가 화면(:1472-1486), 레거시 `/session/:id`(:985, :1557-1581, 실시간 없이 남는다).
- `crates/web/src/workbench.rs:39-61,129-328` -- `read_topic_workbench`, `read_workbench_material`, `workbench_revision` resource, hydration 표식, `MaterialRecord` 본문 캐시(재확인 때 지운다). `crates/web/src/sharing.rs:36-59,466-710` -- `preview_sharing`, `read_received_shares`, `read_own_shares`. 미리보기는 revision과 무관하므로 재확인 때 따로 무효화한다.
- `crates/web/src/components/shell.rs:477-650,820-890`, `crates/web/src/app_state.rs:20-41` -- 레거시 EventSource와 heartbeat client, 그 test, presence 필드(지운다). `AppState`에 token codec을 더한다.
- `crates/cli/src/main.rs:15-160,248-339,573-582`, `tests/seed_rerun.rs` -- 수작업 dispatch, seed v3, `stable_command_id`. 작업면 명령은 `application::services::workbench::handle_workbench`(`services/workbench.rs:804-813`)를 부르고 결과 JSON을 출력한다.
- `xtask/tests/realtime_transport_two_pole.rs:57-130`, `sse/tests.rs:568-591`, `crates/server/tests/{changefeed_forwarding,runtime_features,realtime_transport_atdd_red,realtime_truth_harness}.rs` -- gate의 two-pole test는 이름을 유지하고 다음처럼 다시 겨눈다. `last_event_id_gap_free…`와 `convergence_under_loss…`는 page 경계를 넘는 replay 검증을 본다. `notify_missed_recovery…`는 새 loop가 doorbell 값이 아니라 store 읽기로 알림을 찾는지 본다(지금은 `replay_frames`와 `SseFrame`을 씀). `ephemeral_frame_no_commit…`(지금은 `snapshot_presence_frames`)는 stream이 ledger 이벤트에서 나온 알림과 시작 신호만 내는지 본다. commit된 이벤트는 `id`가 있는 알림이 되고, ledger 이벤트가 없으면 시작 신호 말고는 아무것도 나오지 않는다. 레거시 SSE 계약만 고정하는 test(`realtime_transport_atdd_red.rs` 등)는 지운다. `realtime_truth.rs`는 그대로 둔다.
- `e2e/playwright.config.ts:5-12`, `e2e/fixtures/tracer.json`, 본보기 `topic-workbench.spec.ts:371-396`와 `sharing.spec.ts:242-295`(signIn, ready, noLeaks). 고칠 것은 `topic-workbench.spec.ts:247-300`(낡은 version 단언은 열린 폼 규칙으로 유지), `sharing.spec.ts:88-95`(새로고침 전 부재 단언은 새로고침 없이 나타남으로 바꾼다), `tracer.spec.ts:221-224`(지운 `/api/presence` 단언 제거)다.
- 변경 금지: `crates/positive-controls/*`, migration `0001`–`0012`, golden과 이벤트 바이트, presence library, `realtime_truth.rs`.

## Tasks & Acceptance

**Execution:**
- [x] `crates/wire/src/` -- `ChangeNotificationWire`(schema 1), `ChangeKind`(`resync`, `access_recheck`, `topic`, `material`, `claim`, `share`, `ai_session`, 모르는 값은 web이 재확인으로 받음), 최소 위치를 받는 읽기의 결과 wire(현재 결과와 token, 또는 반영 대기)를 둔다. `SseFrame` 계열은 지운다 -- AD-15 형식
- [x] `crates/application/src/ports/`, `testkit/` -- cursor token port, bounded 전역 page 읽기, 메모리와 stub 구현, conformance paging 시나리오 -- 연결별 cursor와 bounded replay
- [x] `crates/domain/src/access.rs`, `crates/application/src/services/access.rs` -- 이벤트별 알림 판정(알림, 재확인, 없음)과 재확인 대상 계산을 둔다. `AccessAuthorizationFilter`는 지운다 -- 단일 판정
- [x] `crates/adapters/` -- 공용 ChaCha20Poly1305 codec(encode/decode, `PgTopicStore`가 이것을 씀), PG bounded page, AI 세션 읽기를 한 snapshot으로, 읽기 snapshot 위치를 노출 -- 영속화
- [x] `crates/server/` -- 새 SSE loop(시작 규칙, bounded 전송과 기한, keepalive, 판정 호출), presence route와 조립 제거, composition -- 전달
- [x] `crates/web/` -- layout의 EventSource client(로그인한 화면만), 알림별 재조회와 최소 위치, 반영 대기 재시도, 재확인 때 보호 상태 제거, `role="status"` 안내, 화면 root의 `data-reflected-cursor`, 서버 함수의 최소 위치 인자, shell 레거시 client 제거 -- 재조회
- [x] `crates/cli/` -- `admin workbench --as <handle> --command <file>`. 파일은 `WorkbenchCommandWire` JSON이고, `WorkbenchResultWire` JSON을 출력한다. 계정이 없거나 거부되면 0이 아닌 종료와 일반 오류다 -- verify의 CLI 변경
- [x] `xtask/tests/realtime_transport_two_pole.rs`, server 실시간 test -- gate two-pole test를 새 전달 대상으로 다시 겨눈다. 레거시 계약 test는 지운다 -- gate 유지
- [x] 테스트 -- I/O 매트릭스 각 행을 정책·application·server(SSE 응답 본문)·PG(page·snapshot) 수준에서 검증한다 -- 매트릭스
- [x] `e2e/live-updates.spec.ts`, `e2e/fixtures/`, `playwright.config.ts`, 기존 spec 세 개 -- 아래 AC, `testMatch` 등록, 위 Code Map의 기존 단언 조정 -- verify
- [x] `README.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- SSE 계약과 CLI 명령을 문서화한다. deferred 항목: presence library 은퇴는 새 AD, `ProjectionStorePort` 통합은 entry 13, entry 8 bounded replay는 닫음 -- 문서

**Acceptance Criteria:**
- Given 준호가 A의 S-02를 열고 있을 때, when 민서가 CLI로 Topic members 자료를 commit하면, then 새로고침이나 navigation 없이(테스트가 심은 `window` 표식이 남아 있음) 준호의 S-02에 그 자료 제목이 보인다.
- Given 같은 상태에서 준호의 브라우저 context가 `/api/events`를 따로 구독할 때, when 민서가 CLI로 Only me 자료를 commit하고 이어서 Topic members 자료를 commit하면, then 그 구독이 두 commit 사이에 받은 알림은 뒤의 자료에 대한 `material` 하나뿐이다. Only me 자료의 제목은 준호의 HTML, 접근성 트리, 페이지 제목에 없다.
- Given 준호의 연결이 끊긴 동안, when 민서가 CLI로 보이는 자료를 commit하고 연결이 마지막 `Last-Event-ID`로 다시 이어지면, then 다시 이어진 stream의 첫 이벤트는 `topic_id` 없는 `access_recheck`이고, 다음에 그 commit의 `material` 알림이 온다. 준호의 S-02는 새로고침 없이 그 자료를 보인다.
- Given 지민이 A의 S-02를 열고 있을 때, when 관리자 CLI가 지민을 A에서 빼면, then 새로고침 없이 지민의 화면이 없는 사안 UUID와 같은 접근 불가 화면이 된다. A의 제목과 자료 제목은 지민의 HTML, 접근성 트리, 페이지 제목에 없고, 지민이 받은 신호에는 `topic_id`와 기록 종류가 없다.
- Given 준호가 받은 모든 SSE 이벤트를 볼 때, when 그 `id`를 검사하고 한 글자를 바꾼 `Last-Event-ID`로 다시 연결하면, then 어떤 `id`도 십진수 위치가 아니고, 바뀐 token은 재전송 없이 `access_recheck`로 시작한다.
- Given 바뀐 workspace에서, when Verification 명령을 모두 실행하면, then 기존 여섯 spec과 `live-updates`, workspace test, gate(`ALL GUARDS PASSED`), conformance가 통과한다.

## Implementation Notes

Implemented the schema-1 notification cutover, shared authenticated cursor codec,
256-event replay pages, latest-facts AD-8 notification policy, bounded SSE queue
and send deadline, reflected reads, layout invalidation client, and operator
workbench command. Topic-list metadata and authorization facts now share one
snapshot; AI session state, content, stream version and reflected head are read
under the projection barrier in one transaction. Applicable minimum cursors are
retained across unrelated notifications so pending reads cannot lose their
causal minimum. Rechecks unmount the protected route subtree before reloading;
ordinary updates retain edited form baselines and focus.

Verification found and fixed:
- Rust 2021 needed an explicit `Future` import. Client-only epoch state and
  non-web reflected-read control flow were made feature-specific, obsolete wire
  imports were removed, and the Axum keepalive response uses its actual opaque
  response type.
- The first PG tracer run exposed a changed per-item cursor. Restored the
  existing item's opening position and title-content version while keeping the
  aggregate reflected position at the actual snapshot head. The original test
  expectation was preserved.
- The first browser run had 8 passes and 3 failures: the new required refresh
  status made an old global status locator ambiguous; denied-view comparison
  mixed `innerText` with `textContent`; and automatic refresh invalidated the
  deliberately stale perspective fixture. Scoped the status locator to private
  AI facilitation, compared the same `innerText` surface on both denied views,
  and explicitly delayed background workbench reads in the stale fixture until
  its target-link refresh. All original content/privacy/staleness expectations
  remain enforced.

Final observed verification (all Cargo commands after `. "$HOME/.cargo/env"`
with `CARGO_TARGET_DIR=/mnt/build/cargo`):

| Command | Observed result |
|---|---|
| `cargo test --workspace` | PASS: 446 passed, 0 failed, 23 ignored |
| `cargo clippy --workspace -- -D warnings` | PASS: exit 0, no warnings |
| `cargo fmt --check` | PASS: exit 0 |
| `cargo xtask check-license-headers` | PASS: `license-header-check: PASS` |
| `cargo xtask verify` | PASS: 40 PASS rows, 0 failures, `ALL GUARDS PASSED` |
| `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_ledger --test pg_sharing --test pg_ai_session --test pg_workbench --test pg_tracer --test pg_access_upgrade -- --ignored` | PASS: 14 passed, 0 failed, 0 ignored (ledger 9; each other suite 1) |
| Same `DATABASE_URL`, `cargo test -p ideapot-cli --test seed_rerun -- --ignored` | PASS: 1 passed, 0 failed, 0 ignored |
| Same `DATABASE_URL`, `cargo xtask conformance` | PASS: memory and PostgreSQL suites passed; normalized transcripts identical, including bounded paging |
| `dx bundle --platform web --package ideapot-server --features web --out-dir /tmp/ideapot-sse-verify.AfXTOS/dist` | PASS: exit 0; server and public bundles produced |
| `cargo build -p ideapot-server --features test-kit` | PASS: exit 0 |
| `cargo build -p ideapot-cli` | PASS: exit 0 |
| `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI=/mnt/build/cargo/debug/ideapot-cli npx --prefix e2e playwright test --config=e2e/playwright.config.ts` | PASS: all seven specifications, 11 tests passed, 0 failed |
| Same environment, `npx --prefix e2e playwright test --config=e2e/playwright.config.ts e2e/live-updates.spec.ts --repeat-each=3` | PASS: 3 passed, 0 failed |

Native verification created and CLI-migrated fresh database
`ideapot_sse_afxtos`, copied the test-kit binary beside the bundled public
assets, and used the prescribed model, fixed-answer scenario, question limit 10,
input budget 1500, shared cursor key, and three isolated tracer passwords.
The server was stopped, the temporary database dropped, and temporary bundle
directory and generated Playwright results removed afterward. No commit made.

Tooling caveats: dx 0.7.10 printed a version-mismatch diagnostic for Dioxus 0.7.9
but successfully built both bundles; all native browser checks passed. The
named-service tool failed with a broker authentication error, so the same
native server was managed through a subprocess and explicitly terminated.
Docker Compose and the seven Docker-only ignored tests were not executed;
the requested native/PostgreSQL verification was executed instead. No requested
verification remains failing.

Matrix test audit (orchestrator, 2026-10-20): the web halves of the "반영 대기" and
"모르는 알림" rows had no native test because the retry loop and the
notification classification lived inside wasm-only code. Extracted them unchanged
into `retry_until_reflected` and `classify_notification`
(`crates/web/src/live_updates.rs`, compiled for `web` and tests) and added
`pending_reads_retry_without_yielding_content_until_reflected` and
`unreadable_unknown_version_and_unknown_kind_reset_like_an_access_recheck`.
`cargo test -p ideapot-web --features server --lib live_updates`: 2 passed.
Re-run before the extraction: `cargo test --workspace` 446 passed, 0 failed,
23 ignored; clippy `-D warnings`, `fmt --check`, license (`PASS`), `xtask verify`
(`ALL GUARDS PASSED`). After it: `fmt --check` passes; the wasm32 `web` clippy
reports only two existing lints in files this story does not touch
(`components/comment_card.rs:81`, `components/document_view.rs:167`).

## Plan Change Log

## Review Triage Log

### 2026-10-20 — Review pass
- verdicts: 3 findings — high 0, medium 2, low 1, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `crates/server/src/sse/mod.rs` delivery loop used the page's up-front decisions for every send, so a membership removal or share stop committed while an earlier send of the same page was blocked (5 s deadline per send) still let later notifications disclose topic ID and kind — verified: `read_notification_page` decided the whole page before the loop and nothing re-read facts. Fix applied: each candidate is re-decided against freshly read facts (`AccessService::notifications` on the single event) immediately before its send and dropped when no longer allowed; a failed authorization read ends delivery. Regression test with a deterministically blocked send and a revocation in between added to `sse/tests.rs`.
  - `[medium]` `[patch]` `crates/adapters/src/pg/ledger.rs` `EventScope::All` head query grouped every historical stream up to the watermark on every 250 ms poll of every connection, so bounded pages still had whole-ledger metadata cost — verified at `:508-522` (no interval filter; head maps held every stream even for empty pages). Fix applied: heads come only from streams with an event in `(after_cursor, watermark]`, selected from `events` itself (an omitted event still fails `validate_gap_free`); `MemoryCommitPort` got the same rule for parity; `pg_ledger` covers idle polls, multi-page history and omitted-stream detection; `cargo xtask conformance` transcripts stay identical.
  - `[low]` `[reject]` `crates/web/src/routes.rs:371-395` `load_topic_ai_snapshot` assembles topic text and the session from separate reads, so the DTO can pair an older purpose with a newer answer — real, but the S-03 component ignores the title/purpose fields (`routes.rs:1396` binds `_title, _purpose`), and the returned cursor is the minimum of the component positions, a valid lower bound, so minimum-reflection still holds. A single-snapshot aggregate needs a new combined read port, more than a direct correction, for a mismatch users do not see.

Post-patch verification (orchestrator, all after `. "$HOME/.cargo/env"` with `CARGO_TARGET_DIR=/mnt/build/cargo`): `cargo test --workspace` 449 passed, 0 failed, 24 ignored; clippy `-D warnings`, `fmt --check`, license (`PASS`), `xtask verify` (`ALL GUARDS PASSED`); PG `pg_ledger`·`pg_sharing`·`pg_ai_session`·`pg_workbench`·`pg_tracer`·`pg_access_upgrade` 15 passed, 0 failed; `seed_rerun` 1 passed; `cargo xtask conformance` both backends passed, transcripts identical; native e2e on a fresh CLI-migrated database with a fresh `dx bundle` and test-kit server: 11 passed across all seven specs, `live-updates --repeat-each=3` 3 passed. Server stopped, database dropped, bundle and Playwright results removed.

## Design Notes

알림 판정(전달 시점 최신 사실, `AccessService` 안에서):

| 이벤트 | kind | 받는 사람 |
|---|---|---|
| `TopicOpened`, `TopicPurposeRevised`, `TopicInvariant{Proposed,Revised}`, `TopicMember{Admitted,Related}` | `topic` | 현재 구성원(새로 들어온 사람 포함) |
| `TopicMemberRemoved` | `access_recheck` / `topic` | 제거된 사람과 그 사람이 그 사안에서 한 활성 공유의 수신자는 재확인, 나머지 현재 구성원은 `topic` |
| `MaterialRegistered` | `material` | 지금 그 자료를 볼 수 있는 사람(`material_visible`) |
| `Claim{Recorded,Reviewed,Related}` | `claim` | 현재 구성원 |
| `ItemShared` | `share` | 공유자, 그리고 지금 그 항목을 볼 수 있는 수신자(`shared_item_visible`) |
| `ShareStopped` | `access_recheck` / `share` | 그 공유의 수신자는 재확인(원래 `ItemShared`를 fold), 공유자는 `share` |
| `AiSession(*)` | `ai_session` | 세션 소유자가 현재 구성원일 때 그 소유자만 |
| `DataProcessingApproved`, 레거시 | — | 없음 |

page 하나의 판정은 그 page에 나온 사안마다 snapshot을 한 번 읽어서 한다. 연결 loop의 흐름:

```text
start = decode(Last-Event-ID) ?? head      // 실패하거나 head를 넘으면 head
send(first: resync | access_recheck, id = token(start))
loop { page = ledger.page_after(cursor, LIMIT)
       for e in page { d = access.notification(principal, e)
                       if let Some(n) = d { send_with_deadline(n)? }   // 실패하면 끊는다
                       cursor = e.position }
       wait(doorbell | reconcile_interval) }
```

## Verification

**Commands:** (모두 `. "$HOME/.cargo/env"` 뒤에 `CARGO_TARGET_DIR=/mnt/build/cargo`로 실행한다)
- `cargo test --workspace` -- expected: 통과(PG 테스트는 ignored)
- `cargo clippy --workspace -- -D warnings && cargo fmt --check && cargo xtask check-license-headers && cargo xtask verify` -- expected: 통과, `ALL GUARDS PASSED`
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo test -p ideapot-adapters --features pg --test pg_ledger --test pg_sharing --test pg_ai_session --test pg_workbench --test pg_tracer --test pg_access_upgrade -- --ignored`, 같은 `DATABASE_URL`로 `cargo test -p ideapot-cli --test seed_rerun -- --ignored` -- expected: 통과(Docker가 필요한 testcontainers 전용 test는 제외)
- `DATABASE_URL=postgres://ideapot:ideapot@127.0.0.1:5432/ideapot cargo xtask conformance` -- expected: 두 backend 통과, transcript 동일(paging 시나리오 포함)
- native e2e -- expected: 일곱 spec 모두 통과, `live-updates`는 `--repeat-each=3`으로도 통과
  1. `dx bundle --platform web --package ideapot-server --features web --out-dir <dist>`, `cargo build -p ideapot-server --features test-kit`, `cargo build -p ideapot-cli`를 실행한다. test-kit 서버를 `<dist>`의 public 자산 옆에 복사한다.
  2. 새 임시 DB를 CLI로 `migrate`한다.
  3. `<dist>`에서 test-kit 서버를 띄운다. 환경은 `DATABASE_URL`·`PG*`·`CURSOR_KEY`·`IDEAPOT_QUESTION_LIMIT=10`·`IDEAPOT_CONTEXT_INPUT_BUDGET=1500`·`OPENAI_MODEL=gpt-6-luna`·`AI_TEST_SCENARIO=fixed-answer`다.
  4. 같은 DB, `CURSOR_KEY`, 예산, 세 TRACER 비밀번호로 `PLAYWRIGHT_BASE_URL=http://127.0.0.1:8080 IDEAPOT_CLI=/mnt/build/cargo/debug/ideapot-cli npx --prefix e2e playwright test --config=e2e/playwright.config.ts`를 실행한다.

**Manual checks (if no CLI):**
- Docker가 없으면 compose e2e profile과 testcontainers 전용 test는 실행하지 않았다고 보고한다.

## Auto Run Result

**Summary:** `/api/events` is now the single AD-15 notification channel. Each connection keeps a server-side cursor and reads the global ledger in bounded 256-event pages through `LedgerReaderPort`. Commits from other processes (CLI) are found by a 250 ms poll; doorbells only shorten latency. Every candidate event is judged by `domain::access::notification_decision` through `AccessService`, and re-judged against fresh facts immediately before its send. A recipient gets a named `change` event carrying `ChangeNotificationWire { schema_version: 1, kind, topic_id, cursor }` only when they can see the changed record and its kind. The SSE `id` equals `cursor`, an authenticated, randomized ChaCha20Poly1305 token under the existing `CURSOR_KEY`.
- **Starting signals:** a fresh connection starts at the head with `resync`. A valid `Last-Event-ID` gets `access_recheck`, then an ordered replay. A forged, wrong-key, damaged or future token gets `access_recheck` at the head.
- **Revocation:** a removed member, recipients of that member's active shares, and recipients of a stopped share receive an identifier-free `access_recheck`.
- **Delivery limits:** sends go through a one-slot queue with a 5 s deadline, and a 15 s keepalive holds idle connections.
- **Reads:** reads accept the triggering token as a minimum reflected position. They return `ready` with the snapshot token, or a content-free `pending`.
- **Browser:** the web layout opens one `EventSource` per signed-in tab. S-01, S-02 (with the S-04 regions) and S-03 re-read without navigation. Open drafts keep their baseline and focus, and stale submits still `Conflict`. `access_recheck` and unknown notifications remount the protected subtree before re-reading. Refreshes are announced by a polite "View refreshed." status.
- **CLI:** `ideapot-cli admin workbench --as <handle> --command <file>` runs any `WorkbenchCommandWire` through the existing handler and prints `WorkbenchResultWire` with its opaque cursor.
- **Legacy cutover:** the legacy frame protocol, `/api/presence`, presence composition, the shell `EventSource`/heartbeat client and `AccessAuthorizationFilter` are gone. The presence library is retained pending a new AD.

**Files changed:**
- `crates/wire/src/{lib,workbench}.rs`, `tests/envelope_round_trip.rs` — `ChangeKind` (with fail-closed `Unknown`), `ChangeNotificationWire`, `ReflectedReadWire`, and `WorkbenchResultWire.cursor`. The `SseFrame`/`DurableFrame`/`EphemeralFrame` family and its tests were removed.
- `crates/domain/src/access.rs` — `NotificationDecision`, `notification_topic` and `notification_decision` (delivery-time policy, revocation targets), with tests.
- `crates/application/src/ports/{cursor,ledger,realtime,access,topic,ai_session,mod}.rs` — `CursorTokenPort`, `REPLAY_PAGE_LIMIT` with page-bounded watermark and heads, `NotificationReadPort`, `TopicListSnapshot`, and `TopicAiContext.reflected_position`.
- `crates/application/src/services/{access,sharing,workbench}.rs`, `lib.rs` — `AccessService::notifications`, the `*_reflected` read variants and the receipt cursor in workbench results. `AccessAuthorizationFilter` was removed.
- `crates/application/src/testkit/{commit_memory,fakes,realtime_reader_stub,notification_reads,conformance/persistence,mod}.rs` — bounded memory and stub pages, changed-stream heads, notification read fixtures and the paging conformance scenario.
- `crates/application/tests/{notifications,ai_session,workbench}.rs` — page-level policy tests and fixture updates.
- `crates/adapters/src/pg/{cursor,ledger,topic_store,mod}.rs` — shared AEAD codec with decode, a PG `LIMIT` with bounded watermark and changed-stream heads, a single-transaction AI session read, and topic-list metadata paired with access facts from one snapshot.
- `crates/adapters/tests/{pg_ledger,pg_ai_session,pg_tracer,pg_access_upgrade}.rs` — bounded head coverage, a snapshot-consistency race check and the new list API.
- `crates/server/src/{sse/mod,sse/tests,main,lib,auth}.rs`, `Cargo.toml` — the new ledger-backed, AD-8-filtered SSE loop with tests (start rules, replay, forged tokens, polling, revocation during a blocked send, paging, slow consumer, structural gate). Presence routing and composition were removed.
- `crates/server/tests/{runtime_features,sharing_access,topic_detail_access,topic_workbench_access,ai_input_budget_config}.rs` — reflected-read pending, ready and invalid-token checks plus composition updates. `realtime_transport_atdd_red.rs` (legacy contract) was deleted.
- `crates/web/src/{live_updates,routes,workbench,sharing,app_state,lib}.rs`, `components/shell.rs`, `Cargo.toml` — the live client, reflected server functions, per-screen minimum cursors, the protected-subtree reset, `data-reflected-cursor` and the refresh status. The legacy shell realtime client was removed. Native tests cover the pending retry and unknown-notification handling.
- `crates/cli/src/main.rs`, `Cargo.toml`, `tests/seed_rerun.rs` — the `admin workbench` command and its success, retry, denial, absent-topic and malformed-input coverage.
- `xtask/tests/realtime_transport_two_pole.rs` — realtime gate two-pole tests re-pointed at `read_notification_page`.
- `e2e/live-updates.spec.ts`, `fixtures/live-updates.json`, `playwright.config.ts` — the new seventh spec.
- Adjusted existing specs:
  - `ai-session` — status locator scoped to its region.
  - `partial-perspective` — background reads held to keep the stale fixture stale.
  - `sharing` — refresh without reload.
  - `topic-workbench` — stale drafts opened before the notification.
  - `tracer` — removed `/api/presence` assertion.
- `README.md`, `_bmad-output/.../deferred-work.md` — the live-update and CLI contract. Deferred work: bounded replay closed, `ProjectionStorePort` integration moved to entry 13, presence retirement to a new AD.

**Review findings:** quick lens, 3 findings.
- Patches applied (2 medium):
  - delivery-time re-judgement of each candidate before its send;
  - PG and memory replay heads bounded to streams changed in `(after, watermark]`.
- Deferred: none.
- Rejected (1 low): the `load_topic_ai` aggregate mixes separate topic and session reads. The UI ignores the title/purpose fields, and the min-position cursor is a valid lower bound. A combined snapshot read would need a new port.

**Follow-up review recommendation:** `true` (first pass, 2 medium patched, 0 high). Unverified risks:
- the per-notification fresh AD-8 read (one workbench snapshot per sent notification);
- the changed-stream head CTE, which was exercised functionally (unit, PG, e2e) but not under many concurrent connections or a large ledger.

A follow-up pass should check their cost and whether the blocked-send revocation test covers share-stop as well as removal.

**Verification:** `cargo test --workspace`: 449 passed, 0 failed, 24 ignored. These also passed:
- clippy `-D warnings`, `fmt --check`, license (`PASS`) and `xtask verify` (`ALL GUARDS PASSED`);
- PG `--ignored` suites: 15/15;
- `seed_rerun`: 1/1;
- `cargo xtask conformance`: identical transcripts.

Native e2e used a fresh bundle, the test-kit server and a fresh database: 11/11 tests across seven specs passed, and `live-updates --repeat-each=3` passed 3/3.

**Residual risks:**
- Docker compose e2e and testcontainers-only tests were not run (no Docker on this host).
- The wasm32 `web` clippy still reports two existing lints in untouched legacy components.
- The legacy `/session/:id` page has no live updates.
- The open S-04 preview re-reads on topic/material/share/session notifications, so its expected versions follow what is displayed. Shares submitted from a refreshed preview use the refreshed tokens.
- Notifications are not re-authenticated mid-stream after logout or session revocation (connect-time authentication, per plan).

## Code Review

### 2026-10-20 — Complete story review

**Code review complete.** 0 `decision-needed`, 7 `patch`, 0 `defer`, 5 rejected.

Scope: baseline `3264e3533be6a6ce0eff3b441a249bc6b77723ff` through the
captured working tree; 68 files, +3490/-2195, 7350 diff lines. Review mode:
`full`. All four lenses completed: `blind-hunter`, `edge-case-hunter`,
`verification-gap`, `intent-alignment`. No failed lenses. The blind hunter
reported six supported findings rather than padding its requested floor of ten.
Plan status remains unchanged.

#### Patch findings

- [x] [Review][Patch] Reauthorize after obtaining bounded send capacity [crates/server/src/sse/mod.rs:193-218]
  - **high**; source: `blind-hunter`; normalized finding 1.
  - Fresh authorization precedes `tx.send`, which can wait five seconds for
    capacity. Revoking membership during that wait still permits the pending
    material notification to reveal the topic UUID and kind afterward. The
    existing regression at `sse/tests.rs:404-451` explicitly accepts that pending
    notification and only suppresses subsequent candidates.
  - Runtime proof: an isolated executable compiled the actual SSE module,
    occupied the one-slot queue with the initial recheck, waited for the fresh
    authorization read, removed membership, and drained the response body.
    Observed, in order: `AccessRecheck` with no topic, then `Material` with
    `00000000-0000-0000-0000-000000000064`.
  - Correction: obtain send capacity under the deadline before the final
    authorization read, then enqueue without another capacity wait.

- [x] [Review][Patch] Retain the edited baseline after a conflict [crates/web/src/workbench.rs:538-585]
  - **high**; source: `blind-hunter`; normalized finding 4.
  - Background refresh advances `viewed_version` while dirty fields retain
    their original draft. A rejected submission clears `draft_version` at
    line 585. A second submission captures the refreshed version at line 544;
    its changed action also bypasses the old idempotency request at line 565.
    The stale draft can therefore overwrite the intervening edit without an
    explicit reload or rebase. Keep the rejected draft's original baseline
    until explicit reconciliation.

- [x] [Review][Patch] Refresh owned shares on topic membership changes [crates/web/src/sharing.rs:530-531]
  - **medium**; sources: `blind-hunter` + `edge-case-hunter` + `verification-gap`;
    normalized findings 2, 7, 10, each independently verified as medium.
  - Removing a recipient sends an unaffected sharer `Topic`, but the owned
    shares resource accepts only `Share`; its other dependency,
    `workbench_revision`, does not advance on background refresh.
    `own_shares_reflected` filters recipients against current membership at
    `services/sharing.rs:748-755`, so the displayed recipient list stays stale.
    Include `Topic` in this consumer's invalidation kinds.

- [x] [Review][Patch] Refresh received shares when a sharer is readmitted [crates/web/src/sharing.rs:798-805]
  - **medium**; sources: `blind-hunter` + `edge-case-hunter`; normalized
    findings 3, 8, each independently verified as medium.
  - Removal leaves shares unstopped but invisible while their sharer is not a
    member (`domain/src/access.rs:115-120`). Readmission restores visibility
    and emits `Topic`, which this resource ignores. Previously shared content
    remains absent until manual reload or another applicable notification.
    Include `Topic` in this separate consumer's invalidation kinds.

- [x] [Review][Patch] Order AI command responses against live session refreshes [crates/web/src/routes.rs:1410-1412]
  - **medium**; source: `edge-case-hunter`; normalized finding 9.
  - Live reads and command completions write the same session signal. A
    delayed first-command response can overwrite a newer two-turn session
    obtained through SSE after another tab submits a second question.
    Command handlers at lines 1509-1511 and 1544-1546 check topic identity but
    not freshness. `loaded_cursor` already records the latest resource result,
    preventing that result from restoring the newer session on later renders.
    Route completion through the guarded reflected refresh rather than
    replacing an already newer session with an unversioned command snapshot.

- [x] [Review][Patch] Consume detail navigation requests before ordinary refreshes [crates/web/src/workbench.rs:179-217]
  - **medium**; source: `blind-hunter`; normalized finding 5.
  - Each background read retains `detail_request` in its result. The web
    resource effect calls `scroll_into_view` again whenever that result
    changes, without consuming the successful request. After following a
    perspective link and scrolling elsewhere, unrelated ordinary refreshes
    repeatedly jump the viewport to the old target. Tie scrolling to a new
    explicit navigation request, not each reflected response.

- [x] [Review][Patch] Preserve the authorized view on transient background-read failure [crates/web/src/routes.rs:1366-1379]
  - **medium**; source: `blind-hunter`; normalized finding 6.
  - A failed notification-triggered parent read replaces the successful
    resource value with `Err`. The branch at lines 1608-1613 then unmounts the
    entire protected topic subtree, destroying workbench drafts and sharing
    selections without an access recheck. There is no retry control; material
    and claim notifications do not invalidate this parent resource. Retain the
    successful view for transient failures and offer retry, while explicit
    access rechecks and confirmed denial continue to clear protected state.

#### Rejected

- Finding 11, `intent-alignment`, **low**: browser coverage does not isolate
  notification-driven refresh for every stream family. Implementation and
  lower-layer tests cover the named families; the observation alone shows no
  additional failing behavior. Broader browser coverage is not a direct
  correction, so it is not a separate patch finding.
- Finding 12, `intent-alignment`, **low**: the browser recovery assertion and
  auxiliary replay probe do not prove the application's precise resume-header
  sequence. Both recovery and endpoint replay are exercised; this evidence
  limitation alone establishes no additional defect and would require more
  instrumentation rather than a direct correction.
- Finding 13, `intent-alignment`, **low**: browser assertions do not correlate
  a specific notification token with a specific reflected request. Production
  code passes minimum tokens and direct read tests cover pending/ready/error
  behavior. No additional bad outcome was demonstrated; extra tracing is not
  a direct correction.
- Finding 14, `intent-alignment`, **low**: eventual revocation checks do not
  observe every intermediate teardown state. The epoch-keyed subtree reset
  implements teardown; missing intermediate browser instrumentation alone is
  not another demonstrated failure and would add verification complexity.
- Finding 15, `intent-alignment`, **false as a separate defect**: distinguishing
  queue acceptance from socket flush is accurate, but the plan specifies no
  browser acknowledgement or socket-flush guarantee. Resume uses the last
  client-observed SSE ID, allowing queued-but-unreceived events to replay.
  The distinct authorization-after-backpressure defect is retained as finding
  1 rather than conflated with cursor acknowledgement semantics.

#### Verification boundary

The isolated runtime smoke completed successfully and reproduced finding 1
against the actual production SSE code. Its first dependency resolution attempt
failed because offline resolution rejected a yanked transitive version; using
the repository's existing lockfile allowed the smoke to compile and run.
Other retained findings were verified by tracing current code and its callers,
not by browser execution. No workspace test suite, browser suite, formatter,
or linter was rerun. No implementation patches were applied in this review.

### 2026-10-21 — Approved patches applied

User selected **Apply every patch**. All seven action items above are complete.
No decision-needed or deferred findings were changed. Plan status remains
`built`; no commit was made.

Implemented:
- SSE reserves one-slot queue capacity under the existing deadline before its
  final authorization read, then enqueues synchronously through the permit.
  Membership-removal and share-stop regressions now suppress the first blocked
  candidate as well as subsequent unauthorized candidates, using a visible
  notification on another topic as a deterministic completion fence.
- Conflicted drafts retain their original baseline. Explicit **Reload
  workbench** reconciles rejected drafts after fresh data arrives; ordinary
  drafts survive background refreshes. Completed detail navigation uses a
  one-shot pending flag, rearmed only by explicit navigation.
- Both owned and received shares subscribe to membership-related `Topic`
  notifications.
- Open/ask/resume/insight/summary completions invalidate the cancellable
  reflected resource instead of applying unversioned session DTOs.
- Transient parent-read failures keep the authorized subtree mounted and offer
  **Retry topic refresh**. Explicit denial mappings still clear protected
  state; epoch-based access rechecks remain unchanged.
- README documents these corrected contracts. Existing browser specifications
  now cover repeated stale submits, interrupted parent refresh and recovery,
  membership-driven share invalidation, delayed AI response ordering, and
  one-shot detail navigation.

Observed verification:

| Check | Result |
|---|---|
| `cargo test --workspace` | PASS; includes blocked-delivery membership/share-stop and denial/transient-error regressions |
| `cargo fmt --check` | PASS after formatting the two edited Rust regions |
| `cargo clippy --workspace -- -D warnings` | PASS after replacing one redundant closure |
| `cargo xtask check-license-headers` | PASS |
| `cargo xtask verify` | PASS, `ALL GUARDS PASSED` |
| Fresh native web bundle, test-kit server, CLI builds | PASS |
| All seven native browser specifications | PASS, 11 tests |
| `live-updates.spec.ts --repeat-each=3` | PASS, 3 tests |
| PG ledger/access-upgrade/AI-session/sharing/workbench tests | PASS, 14 tests |
| PG tracer test | FAIL in final test-harness teardown; see below |
| CLI `seed_rerun --ignored` | PASS, 1 test |
| `cargo xtask conformance` | PASS, both backends; normalized transcripts identical |
| Direct managed-browser smoke | Observed preserved stale draft, repeated conflict, and explicit reload reconciliation; form screenshot captured |

The first browser run passed 10 tests and failed an over-specific new scroll
assertion: normal layout/scroll anchoring moved the position by 24 pixels.
Removed the pixel-equality assertion rather than repinning it. The regression
now checks the user-visible behavior: the old detail target remains outside
the viewport after background refresh and returns into view on an explicit
link click. The full browser suite then passed.

**Verification limitation:** `pg_tracer` reached `PgHarness::finish` and failed
at `crates/adapters/tests/pg_tracer.rs:60`, where `DROP DATABASE` was rejected
with SQLSTATE `55006`: one session still used its throwaway database. A later
`pg_stat_activity` inspection found zero sessions. This is consistent with a
connection-close/teardown race, not a failed application assertion; the cause
was not conclusively established. The unrelated harness was left unchanged,
and the failed test was not rerun to manufacture a green result. Consequently
the full additional PostgreSQL command is not reported as passing.

Runtime verification used a fresh isolated database, fresh synthetic account
passwords, shared cursor key, fixed-answer test model, question limit 10, and
input budget 1500. The native build printed the existing dx 0.7.10 / Dioxus
0.7.9 version diagnostic but produced both bundles successfully. Docker-only
checks were not run. The managed browser was closed, verification server
stopped, both temporary databases dropped, and temporary runtime files removed.
