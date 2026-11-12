---
title: 'SSE 인가의 통지 정책 스냅샷'
type: 'refactor'
ticket: '12'
created: '2026-11-12'
status: 'built'
baseline_revision: 'fc4ae358303a70de7a893a886f73252150890536'
route: 'full'
route_source: 'pinned'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
warnings: ['oversized']
deferred: []
---

표기: "확인"은 HEAD `fe73058` working tree에서 읽어 확인한 이름·줄이다. 이 엔트리는 backend만 바꾼다(`crates/application`·`crates/adapters`·`crates/server`의 SSE와 테스트, README·deferred-work 문서). 구현은 별도 git worktree(자기 cargo target)에서 하고, 그동안 main checkout에서는 epic 12 UI 작업이 돈다. 같은 폴더의 `story-untitled-plan.md`는 엔트리 1(결정 묶음, done)의 5줄짜리 문서로 이 엔트리와 상관없으며 건드리지 않는다.

<intent-contract>

## Intent

**Problem:** SSE 전달 loop는 알림 하나를 인가할 때마다 `AccessService::notifications`(`crates/application/src/services/access.rs:56-152`)를 거쳐 그 사안의 `workbench_snapshot` 전체를 읽는다(:114). PG에서 이 읽기는 전역 advisory barrier 아래(`pg/topic_store.rs:1352-1366`)에서 사안 stream과 모든 workbench stream의 이벤트 전부를 decode하고, `ArtifactLinkedToTopic`을 찾느라 `events` 전체를 `event_type`/`metadata`로 훑으며(index 없음, :1614-1617), 행위자 handle까지 조회한다(:1636-1652). 쪽마다 사안당 한 번, 그리고 보낼 후보마다(`sse/mod.rs:337-343`) 한 번 더 읽으므로 연결 수 × 후보 수만큼 전체 이력 읽기가 생긴다(deferred-work :98 retro action 10). 판정에 실제로 쓰이는 입력은 구성원·관련 구성원, 자료 등록, 공유·공유 중지뿐이다(`domain/src/access.rs:445-759`).

**Approach:** 판정 입력만 담는 `NotificationPolicySnapshot`(접근 사실 + `MaterialRegistered` 목록 + `ShareState` fold)과 이를 한 일관 읽기로 돌려주는 `NotificationPolicyReadPort`를 더하고, PG·Turso는 workbench와 같은 후보 stream 집합에서 세 이벤트 유형만 읽고, `AccessService::notifications`는 workbench 대신 이 스냅샷으로 같은 도메인 함수 `notification_decision`을 부른다. 스냅샷의 수명·읽는 시점(쪽마다 사안당 1회 + 후보마다 큐 자리 확보 뒤 1회)은 지금과 같아서 지연(staleness)이 늘지 않는다. 동등성은 (1) 세 backend에서 "정책 스냅샷 == workbench fold로 만든 스냅샷"인 conformance 시나리오와 (2) 서버 SSE 테스트의 이전 전체 이력 판정 oracle 대비 차등 테스트로 증명한다.

## Boundaries & Constraints

**Always:**

- **결과 불변.** 모든 (주체, 이벤트)에 대해 `NotificationDecision`과 topic id가 이전과 같다. 판정은 계속 `ideapot_domain::access::notification_decision` 하나로만 한다(AD-8: 판정 로직을 다른 곳에 다시 구현하지 않음). 도메인 함수·`NotificationDecision`·`ChangeKind`·frame(`schema_version`·`kind`·`topic_id`·`cursor`)은 바꾸지 않는다.
- **스냅샷 내용은 줄이지 않는다.** 중지된 공유(`stopped = true`인 `ShareState`, `ShareStopped` 판정과 구성원 제거의 AccessRecheck에 필요), 철회·접근 상실된 자료의 `MaterialRegistered`, 다른 사안 id를 가진 등록(첫 귀속 stream에 있는 것)도 workbench fold와 똑같이 담는다. 순서도 같다: 자료는 ledger 순서, 공유는 `share_id` 순서(BTreeMap) — 각 공유의 fold는 ledger 순서.
- **후보 stream 집합 동일.** PG·Turso 정책 읽기는 workbench 읽기와 같은 후보(사안 stream ∪ `topic_workbench_stream_projection`의 그 사안 stream)에서 `event_type ∈ {MaterialRegistered, ItemShared, ShareStopped}`만 고르고, `topic_artifact_snapshot`(`ports/workbench.rs:58-63`)이 버리는 것과 같게 그 사안에 연결된 artifact stream의 행을 제외한다. 이 제외는 stream별 index로 푸는 상관 `NOT EXISTS`로 하며 `events` 전체 훑기를 다시 만들지 않는다.
- **같은 일관성.** PG는 `begin_topic_projection_read`(barrier + projection catch-up) 한 transaction 안에서 접근 사실과 이벤트 행을 읽고, Turso는 `catch_up_topic_projections` 뒤 한 deferred transaction에서 `access_snapshot`과 이벤트 행을 읽는다(workbench 읽기와 같음). 접근 사실 SQL은 workbench의 것을 공용 helper로 뽑아 두 읽기가 같은 문장을 쓴다.
- **수명·지연 규칙(Design Notes "지연 규칙").** 스냅샷은 `notifications()` 호출 하나의 지역 값이다: 연결·쪽·호출 사이 cache 없음. 보내는 frame마다 그 frame의 큐 자리를 확보한 뒤 읽은 스냅샷으로 다시 판정한다(`sse/mod.rs:332-347`의 순서 유지). 읽기 실패는 연결 종료이며 cursor를 넘기지 않는다(fail closed, 지금과 같음).
- **구조적 보장.** `NotificationReadPort`의 supertrait에서 `WorkbenchReadPort`를 빼서 SSE 경로가 workbench 이력을 읽을 수 없게 컴파일 단계에서 막는다. 이전 전체 이력 판정은 production에서 지우고 `crates/server/src/sse/tests.rs`의 test oracle로만 둔다.
- 새 코드에 `serde_json::Value`, `#[allow(clippy::...)]` 없음(새 conformance 하위 모듈은 상위 `persistence.rs:3`의 inner 속성을 물려받으므로 따로 더하지 않음). 새 의존성·`Cargo.lock` 변경 없음. migration 없음.

**Never:** 알림 종류·payload·수신자 변경, 새 이벤트·새 `ChangeKind`, 기존 golden(`.hex`, `crates/server/tests/golden/*`) 수정, 도메인 정책 함수의 시그니처·동작 변경(`material_visible`·`shared_visible`·`derivative_inputs_visible`·`notification_decision`), 새 projection 표나 materialized 정책 캐시, 연결 단위 cache나 "변화 없으면 재판정 생략" 최적화, 후보별 최종 재판정 제거, 세션 쪽 읽기(`session_facts`, `expert_request_recipient`) 변경, doorbell·changefeed·reconcile 간격·큐 크기·`REPLAY_PAGE_LIMIT` 변경, `crates/web/**`·`e2e/**` 수정, 새 e2e 테스트, 다른 소비자(`sharing_states`를 쓰는 11곳)의 동작 변경, advisory-lock guard(엔트리 6) 변경.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 기대 결과 | 오류 처리 |
|---|---|---|---|
| 공개 자료 | `MaterialRegistered`(TopicMembers) | 현재 구성원 모두 `material`, 비구성원·제거된 구성원 없음 | — |
| 등록자 전용·connector 자료 | `MaterialRegistered`(Registrant, `connector: Some`, issue 포함) | 등록자 + 그 자료의 활성 공유 수신자(등록자가 구성원일 때)만 `material`; frame은 kind·cursor만 | — |
| 비공개 개정 | Registrant 자료의 `MaterialRevised` | 등록자만 `material`(공유 수신자도 받지 않음 — 지금과 같음) | — |
| 철회·접근 상실 | `MaterialWithdrawn`/`MaterialAccessLost` | 그 자료를 지금 볼 수 있는 구성원만 `material` | — |
| 공유 | `ItemShared`(자료·요약·insight) | 공유자 + 지금 볼 수 있는 수신자 `share` | — |
| 공유 중지 | `ShareStopped` | 이전 수신자 `access_recheck`(topic null, 비구성원이어도), 구성원인 공유자 `share` | — |
| 구성원 제거 | `TopicMemberRemoved(4)`, 4의 활성 공유 수신자 1 | 4와 1은 `access_recheck`, 다른 구성원 `topic` | — |
| 세션·요청 | 비공개 세션 이벤트, `ExpertRequestDispatched` | 소유자 `ai_session`; 관련 구성원인 현재 수신자만 `expert_request` | 세션 사실 없음 → 없음 |
| 두 사안 한 쪽 | 사안 100·101 이벤트 섞인 쪽 | 정책 읽기 2회, workbench 읽기 0회 | — |
| 막힌 큐 중 철회 | 큐가 찬 사이 구성원 제거·공유 중지 commit | 막혔던 첫 후보와 뒤 후보 모두 나가지 않음 | — |
| 정책 읽기 실패 | `notification_policy_snapshot`이 `Unavailable` | 연결 종료, cursor 전진 없음; 재연결 재전송에서 그 이벤트 전달 | fail closed |
| 없는 사안 | 스냅샷 `None` | 알림 없음 | — |
| 적대적 stream | 사안에 연결된 artifact stream 안의 `ItemShared`; 첫 귀속이 다른 사안인 stream의 `MaterialRegistered` | 세 backend에서 정책 스냅샷 == workbench fold 스냅샷 | — |

</intent-contract>

## Code Map

- `crates/application/src/services/access.rs:52-153` -- `impl<P: WorkbenchReadPort + AiSessionReadPort> AccessService<P>`; `notifications`(:56) — 세션 사실·수신자 lookup(:68-96), 사안별 `workbench_snapshot`(:113-115), `sharing_states`(:123)와 `MaterialRegistered` 수집(:124-131), `notification_decision` 호출(:139-146). `sharing_states`(:383-395)는 다른 11곳도 쓴다.
- `crates/application/src/ports/access.rs:31-34` -- `NotificationReadPort`(blanket, `WorkbenchReadPort + AiSessionReadPort`). `AiSessionReadPort: AccessReadPort`(`ports/ai_session.rs:614`).
- `crates/application/src/ports/workbench.rs:15-23,27-65,67-73` -- `WorkbenchSnapshot`, `topic_artifact_snapshot`(연결 artifact stream의 비 link/impact 행 제거 :58-63), `WorkbenchReadPort`.
- `crates/domain/src/access.rs:189-213,215-246,249-276,445-759` -- `material_visible`, `shared_visible`, `derivative_inputs_visible`, `notification_decision`(입력: facts, `&[&MaterialRegistered]`, `&[ShareState]`, 세션 사실). 바꾸지 않음. `crates/domain/src/sharing.rs:157-161,245` -- `ShareState{share, stopped}`(PartialEq), `evolve`.
- `crates/server/src/sse/mod.rs:68-103` -- `SseState`(`AccessService<dyn NotificationReadPort>` :72, :89). `:227-242` `read_notification_page`(:240 판정). `:319-328` loop의 쪽 판정, `:332-347` 큐 자리 확보 → 단일 이벤트 재판정, `:348-366` 판정→`ChangeKind`, `:376` cursor 전진, `:382-389` doorbell/poll.
- `crates/adapters/src/pg/topic_store.rs:1352-1383` -- `begin_topic_projection_read`(barrier). `:1533-1558` `topic_access_snapshot`. `:1593-1661` `workbench_snapshot`: 접근 행(:1600-1609), 이벤트(:1610-1627, `e.*`+`recorded_at_millis/micros` 열이 `decode_recorded_row`(`pg/ledger.rs:674`)에 필요), artifact 전체 훑기(:1616-1617), handles(:1636-1652).
- `crates/adapters/src/turso/topic_store.rs:59,186,697,1435` -- `catch_up_topic_projections`, `ledger_head`, `access_snapshot`, `finish_read`. `:889-976` `workbench_snapshot`(이벤트 열 목록과 artifact 훑기 :913-927).
- `crates/adapters/src/event_wire.rs:32` -- `event_type_name`(ledger `event_type` 문자열의 단일 출처, :73-75에 세 이름).
- `crates/application/src/testkit/commit_memory.rs:635-659,699-773,1139-1161` -- memory 접근/workbench 읽기, `MemoryPersistenceHarness::fresh`.
- `crates/application/src/testkit/notification_reads.rs:15-22,49-58` -- 테스트 fixture(`topics: WorkbenchSnapshot` 맵, `workbench_reads` 카운터).
- `crates/application/src/testkit/conformance/persistence.rs:23-64,75-83,212,1142-1153` -- 하위 모듈 목록, `PersistencePorts`, `run`, 시나리오 호출 목록(`material_grant_guard`… `online_material`). 하네스: `crates/adapters/tests/pg_persistence_conformance.rs:199-210`, `turso_persistence_conformance.rs:112-126`.
- `crates/server/src/sse/tests.rs` -- `fixture_as`(:75-114), `online_material`(:203-229), `credentials_missing`(:296-306), `bounded_replay_…_once_per_page`(:479-534), `blocked_delivery_fixture`·`wait_for_blocked_delivery`(:571-607, `workbench_reads` 기다림), 막힌 큐 철회 테스트(:610-702), `expert_fixture`(:881-918), 각 kind의 page fixture(`request_page`·`answer_event`·`personal_event`·`breadth_depth_check_page`·`officialized_event`·`execution_event`·`premise_change_event`·`reconsideration_page`·`execution_freeze_page`·`scope_objection_page`·`client_relay_page`·`artifact_page`·`concept_page`·`delivery_page`·`relation_page`·`marked_client_answer_page`·`concept_correction_page`).
- `crates/application/tests/notifications.rs` -- `workbench_reads` 단언 33곳(:193, :223, :614-641, :968-974 …). `crates/server/tests/topic_context_change_access.rs:612-646,855-915` -- `NotificationReads`에 실제 store의 workbench를 넣어 SSE를 돌림(변경 불필요).
- `crates/server/src/main.rs:64,96,145,239-245` -- `notification_reads: topic_store`(Pg/Turso store를 `Arc<dyn NotificationReadPort>`로) — 새 trait 구현으로 그대로 컴파일돼야 함.
- `README.md:3653-3690` "Live updates"(:3671 AD-8 판정 문단). `deferred-work.md:98-99` retro action 10 항목.

## Tasks & Acceptance

**Execution:**

- [ ] `crates/application/src/ports/access.rs` -- `NotificationPolicySnapshot { access: TopicAccessSnapshot, materials: Vec<MaterialRegistered>, shares: Vec<ShareState> }`(`Debug, Clone, PartialEq, Eq`)와 `from_events(access, events: impl IntoIterator<Item = &RecordedDomainEvent>)`(자료 = `MaterialRegistered` ledger 순서, 공유 = 공용 fold), `from_workbench(&WorkbenchSnapshot)`(= `from_events(access.clone(), &events)`), 공용 fold `share_states<'a>(events) -> Vec<ShareState>`(지금 `sharing_states` 본문 그대로: `share_id`별 BTreeMap에 `sharing::evolve`)를 더한다. `#[async_trait] pub trait NotificationPolicyReadPort: Send + Sync { async fn notification_policy_snapshot(&self, topic_id: Uuid) -> Result<Option<NotificationPolicySnapshot>, PortError>; }`(doc: 한 일관 읽기, 내용 없는 메타데이터만). `NotificationReadPort`를 `NotificationPolicyReadPort + AiSessionReadPort` blanket으로 바꾼다. 필요한 re-export는 기존 `ports` 관례를 따른다 -- 판정 입력만 담는 단일 타입과 SSE에서 workbench를 못 읽게 하는 경계.
- [ ] `crates/application/src/services/access.rs` -- `notifications`의 impl bound를 `NotificationPolicyReadPort + AiSessionReadPort`로 바꾸고, 사안 맵 값을 `notification_policy_snapshot`으로 채우며, 판정 호출에 `&snapshot.access.facts`, `snapshot.materials.iter().collect::<Vec<&_>>()`, `&snapshot.shares`를 넘긴다. 세션 부분(:66-104)과 결과 모양은 그대로. `sharing_states`는 공용 fold에 위임(다른 호출자 동작 불변). doc comment를 "사안당 정책 스냅샷 하나"로 고친다 -- 이력 읽기 제거.
- [ ] `crates/adapters/src/event_wire.rs` -- `pub(crate) const NOTIFICATION_POLICY_EVENT_TYPES: [&str; 3]`와 `#[cfg(test)]` 테스트 `notification_policy_event_types_match_the_ledger_event_type_names`(세 변형의 이벤트를 만들어 `event_type_name`과 같음을 단언) -- SQL 필터 이름이 ledger 쓰기와 어긋나지 않게.
- [ ] `crates/adapters/src/pg/topic_store.rs` -- workbench의 접근 행 SQL(:1600-1609)을 helper로 뽑아 workbench와 새 읽기가 함께 쓰고, `impl NotificationPolicyReadPort for PgTopicStore`: `begin_topic_projection_read` → 접근 행(없으면 `Ok(None)`) → `SELECT e.*, recorded_at_millis, recorded_at_micros FROM events e WHERE (e.stream_id = $1 OR e.stream_id IN (SELECT stream_id FROM topic_workbench_stream_projection WHERE topic_id = $1)) AND e.event_type = ANY($2) AND NOT EXISTS (SELECT 1 FROM events l WHERE l.stream_id = e.stream_id AND l.event_type = 'ArtifactLinkedToTopic' AND l.metadata->'event'->>'topic_id' = $1) ORDER BY e.sequence_number` → `decode_recorded_row` → `from_events` → commit. handles·artifact 훑기 없음 -- 세 유형 행만 decode.
- [ ] `crates/adapters/src/turso/topic_store.rs` -- 같은 구조로 `impl NotificationPolicyReadPort for TursoTopicStore`: `catch_up_topic_projections` → deferred tx → 존재 확인 → `ledger_head` → `access_snapshot` → workbench와 같은 열 목록으로 `… WHERE (stream_id = ? OR stream_id IN (…projection…)) AND event_type IN (?,?,?) AND NOT EXISTS (SELECT 1 FROM events l WHERE l.stream_id = events.stream_id AND l.event_type = 'ArtifactLinkedToTopic' AND json_extract(l.metadata, '$.event.topic_id') = ?) ORDER BY sequence_number` → `ledger::decode` → `from_events` → `finish_read` -- Turso parity.
- [ ] `crates/application/src/testkit/commit_memory.rs` -- `impl NotificationPolicyReadPort for MemoryCommitPort`: 자기 `workbench_snapshot` 결과를 `from_workbench`로 변환(테스트 backend; 정확성은 구성상 같음). `MemoryPersistenceHarness::fresh`에 새 port 필드 -- conformance 대상.
- [ ] `crates/application/src/testkit/notification_reads.rs` -- `impl NotificationPolicyReadPort`: 저장된 fixture `WorkbenchSnapshot`을 `from_workbench`로 변환, `policy_reads: AtomicUsize` 증가, `policy_failure: AtomicBool`이 켜져 있으면 `PortError::Unavailable`. `workbench_reads`는 남겨 0 단언에 쓴다 -- 기존 fixture를 그대로 쓰면서 읽기 횟수 증거.
- [ ] `crates/application/src/testkit/conformance/persistence.rs` + 새 `persistence/notification_policy.rs` -- `PersistencePorts`에 `notification_policy: Arc<dyn NotificationPolicyReadPort>`, 시나리오 `notification_policy_snapshot(h, owner, member, transcript)`를 `run`의 `material_grant_guard` 뒤에 호출. 원시 `batch`+`replace_event`(material_grant_guard 방식)로 사안 열기 → 구성원 허가·관련 → 공개·Registrant·connector(`connector: Some`) 자료 등록 → 비공개 개정 → 자료 공유·요약 공유(자료 입력)·insight 공유 → 공유 중지 → 구성원 제거 → 철회 → 다른 사안 자료 → artifact import + 이 사안 link + 같은 artifact stream의 `ItemShared`(적대) → 첫 귀속이 이 사안인 stream에 다른 사안 id의 `MaterialRegistered`(적대)를 차례로 commit하고, 매 commit 뒤 `notification_policy_snapshot(topic) == Some(from_workbench(workbench_snapshot(topic)))`, 없는 사안은 둘 다 `None`임을 단언한다. 마지막 스냅샷이 중지된 공유와 철회된 자료를 담는지도 단언(빈 비교의 공허함 방지). transcript 한 줄 `notification_policy_snapshot: equals_workbench_fold steps=<n> hostile=2`.
- [ ] `crates/adapters/tests/pg_persistence_conformance.rs`, `crates/adapters/tests/turso_persistence_conformance.rs` -- 하네스 `fresh`에 `notification_policy: store.clone()` / `Arc::new(legacy_store(commit.clone()))` -- 실제 SQL을 conformance로.
- [ ] `crates/server/src/sse/mod.rs` -- 동작 변경 없음. `read_notification_page`(:227)와 재판정(:332-333)의 주석을 "정책 스냅샷"으로 고친다. 컴파일이 요구하는 import만 조정 -- 문서와 코드 일치.
- [ ] `crates/server/src/sse/tests.rs` -- (a) `wait_for_blocked_delivery`·`bounded_replay_…`의 카운터를 `policy_reads`로 바꾸고 `workbench_reads == 0`을 더한다. (b) test oracle `full_history_oracle(reads, principal, events)`: 이전 알고리즘을 테스트 안에서 재현(이벤트의 사안 = `notification_topic` 또는 세션 사실의 `topic_id`, `reads.topics[topic]`의 `WorkbenchSnapshot` 이벤트에서 `MaterialRegistered` 수집, `AccessService::sharing_states(&workbench)`, `notification_decision`); `NotificationPolicySnapshot`·`notification_policy_snapshot`을 쓰지 않는다. (c) 아래 새 테스트 -- 동등성·성능·fail-closed 증거.
- [ ] `crates/application/tests/notifications.rs` -- `workbench_reads` 단언 33곳을 `policy_reads`로 기계적으로 바꾸고(의미: 호출당 사안 읽기 수), 각 테스트 끝에 `workbench_reads == 0`; 새 테스트 `notification_policy_snapshot_keeps_stopped_shares_and_every_registration_and_ignores_other_events` -- 스냅샷 구성 규칙.
- [ ] `README.md` "Live updates"(:3671 문단 뒤) -- 판정은 사안당 통지 정책 스냅샷 하나(구성원·관련 구성원, 자료 등록, 공유·중지)로 하고 사안 이력을 읽지 않으며, 각 후보는 큐 자리를 잡은 뒤 새 스냅샷으로 다시 판정한다는 두 문장. `deferred-work.md:98-99` -- `**Resolved (epic-pilot-readiness entry 12, <날짜>)**` 하위 줄. 이 plan의 Implementation Notes(한국어).

**새 서버 SSE 테스트(`crates/server/src/sse/tests.rs`):**

1. `policy_snapshot_decisions_match_the_full_history_oracle_for_every_kind_and_viewer` -- 위 page fixture 전부(`personal_event`는 어느 kind도 내지 않는 대조군)에 이 테스트 안에서 만든 이벤트를 더한다: fixture에 없는 kind의 원천(`TopicMemberAdmitted`·`TopicMemberRelated`(topic), `ClaimRecorded`·`ObjectionRaised`(claim), `AlignmentRecorded`·`StanceRecorded`(understanding), 자료·요약·insight `ItemShared`(share)), online/credentials-missing·공개·Registrant 자료와 Registrant 자료의 `MaterialRevised`(비공개 개정)·`MaterialWithdrawn`·`MaterialAccessLost`, 다른 사안 이벤트와 `CommentAdded`(None 대조). cursor를 1..n으로 다시 매긴다(helper `renumbered`). 구성원 {1,2,3,4}, 관련 {1,3}, 세션·수신자는 `expert_fixture` 방식, 공유: 2→1(Registrant 자료), 4→1(insight). 상태 A(초기)와 상태 B(이력에 `TopicMemberRemoved(4)`와 2→1 공유의 `ShareStopped`를 더하고 facts에서 4 제거) 각각에서 주체 1–5마다 `read_notification_page`의 판정 == oracle. 두 상태의 oracle 결과 합집합이 `None`을 뺀 `NotificationDecision` 15종을 모두 포함함을 단언(공허한 차등 방지).
2. `delivered_frames_match_the_full_history_oracle_for_every_viewer_before_and_after_revocation` -- 같은 이력으로 주체마다 `subscribe(resume(0))`, 조용해질 때까지 받은 frame 열 == `[access_recheck]` + oracle의 `Some` 항목을 `(kind, AccessRecheck면 None 아니면 topic, cursor)`로 바꾼 열.
3. `notification_page_reads_one_policy_snapshot_per_topic_and_never_the_workbench_history` -- 사안 100·101이 섞인 쪽: `policy_reads == 2`, `workbench_reads == 0`.
4. `live_delivery_rechecks_each_candidate_with_one_policy_snapshot_and_never_the_workbench_history` -- k개 후보를 받는 연결: 받은 뒤 `policy_reads == 1 + k`(쪽 1회 + 후보당 1회), `workbench_reads == 0`.
5. `policy_snapshot_failure_closes_the_connection_and_replay_still_delivers_the_event` -- 첫 recheck 뒤 `policy_failure` 켬 → 본문이 `material` 없이 끝남; 끈 뒤 같은 cursor로 재연결하면 그 `material`이 온다.
6. 기존 `revocation_while_delivery_is_blocked_…`·`share_stop_while_delivery_is_blocked_…`는 카운터만 바꿔 그대로 통과(지연 규칙의 증거).

**Acceptance Criteria:**

- Given 이 변경 뒤의 트리, when `crates/application/src/services/access.rs`와 `crates/server/src/sse/`를 보면, then production 경로에 `workbench_snapshot` 호출이 없고 `NotificationReadPort`가 `WorkbenchReadPort`를 요구하지 않는다.
- Given memory·PG·Turso conformance, when `notification_policy_snapshot` 시나리오가 돌면, then 매 단계·적대 stream 둘을 포함해 정책 스냅샷이 workbench fold와 같고 세 transcript에 같은 줄이 있다.
- Given 서버 SSE 테스트 1–2, when 실행하면, then 모든 주체·상태·이벤트에서 새 판정과 frame이 oracle과 같고 15종이 모두 나타난다.
- Given 테스트 3–4, when 실행하면, then workbench 읽기는 0회이고 정책 읽기는 사안당·후보당 정확히 1회다.
- Given 기존 SSE·notifications·서버 접근 테스트와 golden, when 실행하면, then 카운터 이름 외에는 단언 변경 없이 통과하고 golden diff가 없다.
- Given PG·Turso compose e2e 전체, when 실행하면, then 새 테스트 없이 baseline `--list`와 같은 수가 모두 통과한다.

## Implementation Notes

- 구현 기준: baseline `fc4ae35`, worktree `wt/13-12-sse`. 코드 참조는 HEAD에서 다시 확인했고 줄 번호는 plan과 달라질 수 있어 이름으로 맞췄다.
- `ports/access.rs`: `NotificationPolicySnapshot`(`from_events`, `from_workbench`), 공용 fold `share_states`, `NotificationPolicyReadPort`. `NotificationReadPort`는 `NotificationPolicyReadPort + AiSessionReadPort`이며 `WorkbenchReadPort`를 더 이상 요구하지 않는다. `AccessService::sharing_states`는 `share_states`에 위임한다(다른 소비자 동작 불변).
- `services/access.rs::notifications`는 사안마다 `notification_policy_snapshot`을 한 번 읽고 같은 도메인 함수 `notification_decision`만 부른다. production 경로에 `workbench_snapshot` 호출이 없다.
- PG: 접근 행 SQL을 `read_topic_access_row`로 뽑아 workbench와 정책 읽기가 공유한다. 정책 읽기는 `begin_topic_projection_read` 한 transaction에서 접근 행 → 세 유형만 고르는 후보 stream 쿼리(상관 `NOT EXISTS`로 사안에 연결된 artifact stream 제외) → `decode_recorded_row`. Turso는 `catch_up_topic_projections` 뒤 deferred tx 한 개에서 같은 모양. migration·새 표 없음.
- `event_wire::NOTIFICATION_POLICY_EVENT_TYPES`와 이름 대조 테스트 `notification_policy_event_types_match_the_ledger_event_type_names`.
- memory backend는 자기 workbench fold를 `from_workbench`로 변환한다. 이 backend는 stream이 아니라 이벤트의 topic id로 귀속하므로 "첫 귀속이 이 사안인 stream 안의 다른 사안 id 등록"(적대 2)을 SQL backend와 달리 정책·workbench 양쪽에서 함께 뺀다. 두 읽기가 각자의 backend 안에서 같으므로 동등성 단언은 성립하고, 최종 내용 단언은 세 backend가 합의하는 부분만 고정한다.
- conformance 시나리오 `notification_policy_snapshot`(`persistence/notification_policy.rs`): 21개 commit마다 두 사안의 정책 스냅샷 == workbench fold, 적대 stream 둘, 마지막 스냅샷의 중지된 공유·철회된 자료 단언, 없는 사안 `None`; transcript 줄 `notification_policy_snapshot: equals_workbench_fold steps=21 hostile=2`.
- 서버 SSE 테스트 5개(plan 목록 그대로)와 `crates/application/tests/notifications.rs`의 새 테스트, 카운터 `policy_reads`/`policy_failure`, 각 알림 테스트 끝의 `workbench_reads == 0`. 이전 전체 이력 판정은 `sse/tests.rs`의 `full_history_oracle`로만 남았다. oracle 테스트는 15종 결정이 모두 나타남을 단언한다.
- README "Live updates"에 두 문장, `deferred-work.md` retro action 10 항목에 Resolved 줄.
- 세션 쪽 읽기(`session_facts`, `expert_request_recipient`)는 바꾸지 않았다. 엔트리 10 refactor sweep 후보: 쪽당 세션 cache 없이 세션당 1회 읽는 현재 모양이 요청 dispatch에만 걸리는지 재검토.
- 편차: (1) 도메인의 `notification_decision`·`notification_topic`·`SessionNotificationFacts`를 `ideapot-application`이 다시 내보낸다(Guard A: server가 ideapot-domain에 직접 의존하지 않으므로 oracle이 이 함수를 부르려면 필요; 새 의존성 없음). (2) `from_events`는 자료·공유 두 번 훑기 위해 `IntoIterator + Clone`을 받는다. (3) `PortError::Unavailable`은 문자열 payload를 가져 fixture가 고정 문구를 쓴다. (4) oracle 테스트가 쓰는 `renumbered`는 cursor와 함께 stream version도 stream별로 다시 매긴다(`validate_gap_free` 요구).
- 실행하지 못한 검증: PG·Turso compose e2e(orchestrator가 main checkout의 compose와 겹치지 않게 실행).

## Plan Change Log

- 2026-11-12(리뷰): `PersistenceHarness`에 `attributes_streams_to_first_topic` 추가(세 하네스 구현), `NotificationReads`에 `policy_failure_from_read` 추가, Verification의 event_wire 명령에 `--features pg,turso`.

- 2026-11-12: `ideapot-application`이 도메인의 `notification_decision`·`notification_topic`·`SessionNotificationFacts`를 재노출(oracle 테스트가 server crate에서 도메인 함수를 부르기 위함; Guard A 준수, 새 의존성 없음).
- 2026-11-12: conformance의 최종 자료 단언을 세 backend가 합의하는 부분(앞 네 등록 순서, 다른 사안 자신의 stream 등록 제외, 철회된 자료의 등록 포함)으로 한정 -- memory backend는 이벤트의 topic id로 귀속해 SQL backend와 적대 2의 포함 여부가 다르다. 동등성 단언(정책 == 자기 workbench fold)은 plan 그대로.

## Review Triage Log

- Q1 [P2] 확정: 기존 실패 테스트는 쪽 읽기만 실패시켰다. fixture에 `policy_failure_from_read`(N번째 정책 읽기부터 실패)를 더하고, 후보별 재판정 읽기(두 번째)가 실패해도 후보가 나가지 않고 연결이 닫히며 recheck cursor에서 재연결하면 두 `material`이 오는 새 테스트 `candidate_recheck_failure_closes_the_connection_without_delivering_it_and_replay_delivers_it`를 더했다. 변이(후보 재판정 오류 삼킴)에서 실패함을 확인했다.
- Q2 [P2] 확정: conformance 적대 2의 최종 단언이 앞 네 id만 고정해 두 view가 함께 빼도 통과할 수 있었다. `PersistenceHarness::attributes_streams_to_first_topic`(memory false, PG·Turso true)을 더해 등록 `(material_id, topic_id)` 목록 전체를 backend별로 고정한다(SQL backend는 `(attributed, 다른 사안)` 포함, memory는 제외). transcript 줄은 그대로.
- Q3 [P3] 확정: 이름 테스트는 `pg`/`turso` feature 없이는 컴파일되지 않아 검증 명령이 0개를 돌렸다. Verification 명령을 `--features pg,turso`로 고쳤고 1개 실행을 확인했다.
- 보류(Main 기록): 최종 인가 snapshot과 frame enqueue 사이의 철회 -- plan이 받아들인 유한 지연, 기존 동작.

## Design Notes

**지금의 비용(확인).** 연결 하나의 loop 한 바퀴: `read_notification_page`가 쪽의 사안마다 `workbench_snapshot` 1회, 보낼 후보마다 단일 이벤트 `notifications` → 또 `workbench_snapshot` 1회. PG의 한 회는 barrier 잠금 + 사안의 모든 workbench 이벤트 decode + `events` 전체 훑기(artifact link 발견) + accounts 조회다. 전체 알림 수는 대략 연결 수 × (사안 수 + 후보 수)회의 전체 이력 읽기다. 바뀐 뒤 같은 횟수의 읽기가 접근 행 + 세 유형 행(stream index로 찾음)만 읽는다. impl-rules의 "요청당 스냅샷 하나" 교훈에 맞춰 횟수도 늘리지 않는다.

**스냅샷 내용이 충분한 이유.** `notification_decision`의 각 arm이 쓰는 입력: 구성원/관련(모든 arm), `materials`(`MaterialRevised`·`MaterialWithdrawn`·`MaterialAccessLost`·`ItemShared` 요약 입력), `shares`(`TopicMemberRemoved`·`ShareStopped`·`MaterialRegistered`·자료 판정·`ItemShared`), 세션 사실(`AiSession`, 변경 없음). `materials`는 `MaterialRegistered`만, `shares`는 `ItemShared`/`ShareStopped` fold만 쓴다. 그래서 (facts, materials, shares)가 같으면 도메인 함수가 같으므로 결과가 같다 — 증명은 이 세 값의 동등성으로 줄어든다.

**두 겹의 증명.** conformance는 "정책 읽기의 출처(SQL·후보 집합·제외 규칙)"가 workbench fold와 같음을 세 backend에서 보이고, 서버 SSE 테스트는 "`AccessService`가 스냅샷을 판정에 넘기는 배선과 kind 대응"이 이전 알고리즘(oracle)과 같음을 모든 kind·주체·철회 전후로 보인다. 서버 fixture는 `from_workbench`로 스냅샷을 만들므로 출처는 conformance가 맡는다.

**지연 규칙(정확한 문장).** 보내는 frame마다, 그 frame의 큐 자리를 확보한 뒤 시작한 정책 읽기가 판정한다. 그 읽기가 보는 ledger 위치(PG: barrier 안의 head, Turso: deferred tx의 head) 이전에 commit된 구성원 제거·공유 중지·자료 철회는 그 frame을 막는다. 최대 지연 = 그 읽기 하나 + cursor 인코딩·`permit.send`의 시간이며 큐 대기는 포함하지 않는다 — 지금과 같다. 연결·쪽 사이 cache가 없으므로 "무효화 이벤트" 목록을 관리할 필요가 없고, 정책 관련 이벤트(TopicOpened/MemberAdmitted/Removed/Related → 구성원 projection, MaterialRegistered·ItemShared·ShareStopped → 행, 세션 소유·요청 수신자 → 세션 읽기)는 매 읽기가 새로 반영한다. 읽기 오류·잘못된 행은 `PortError`로 연결을 닫는다.

**고려하고 버린 안.** (a) 연결 단위 cache + head 비교: 무효화 판단에도 읽기 하나가 필요해 이득이 작고 cache 오판이 곧 과다 노출이다. (b) 정책 projection 표: migration·rebuild 계약(AD-5)이 생기고 AD-8의 "늦을 수 있는 권한 projection이 아니라 최신 ledger 위치"와 긴장한다. (c) 도메인에 좁은 `MaterialPolicyFacts` 도입: 도메인 시그니처와 많은 도메인 테스트가 바뀌어 "결과 불변"의 증명이 오히려 어려워진다.

**SQL 모양(PG, 예).**

```sql
SELECT e.*, (EXTRACT(EPOCH FROM e.recorded_at)*1000)::bigint AS recorded_at_millis,
       (EXTRACT(EPOCH FROM e.recorded_at)*1000000)::bigint AS recorded_at_micros
FROM events e
WHERE (e.stream_id = $1 OR e.stream_id IN (SELECT stream_id FROM topic_workbench_stream_projection WHERE topic_id = $1))
  AND e.event_type = ANY($2)
  AND NOT EXISTS (SELECT 1 FROM events l WHERE l.stream_id = e.stream_id
                  AND l.event_type = 'ArtifactLinkedToTopic' AND l.metadata->'event'->>'topic_id' = $1)
ORDER BY e.sequence_number
```

`NOT EXISTS`는 `idx_events_stream_id`로 후보 stream마다 푼다. 정상 데이터에서는 artifact stream이 workbench projection에 들어가지 않지만(`project_workbench_event`가 link/impact를 건너뜀, import는 귀속 없음), 적대 conformance 단계가 이 절의 필요를 보인다.

## Verification

worktree의 cargo는 orchestrator가 준 환경(별도 target)으로, 한 번에 cargo 명령 하나. 저장소 안 `target/`이 생기면 멈추고 보고한다.

**Commands:**
- `cargo fmt --all && cargo fmt --check` -- expected: diff 없음.
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: 성공(모든 `NotificationReadPort` 사용처·`PersistencePorts` 생성처가 맞음).
- `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-server --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` -- expected: 경고 0.
- `cargo test -p ideapot-application --test notifications` 와 `--test persistence_conformance` 와 `--lib` -- expected: 통과, memory transcript에 새 줄.
- `cargo test -p ideapot-adapters --features pg,turso --lib event_wire` -- expected: 이름 테스트 통과.
- `cargo test -p ideapot-server` -- expected: SSE lib 테스트(새 5개 포함)와 모든 서버 test target 통과, `golden/` 변경 없음.
- `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --ignored` 와 `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` -- expected: 통과, 새 transcript 줄이 memory와 같음.
- PG 다음 Turso compose e2e(README :1067-1070, :1086-1089; 고유 `--project-name ideapot-e2e-1312-<hex>`, `COMPOSE_FILE=docker-compose.yml:/tmp/e2e-gate-override.yml BUILDX_BAKE_ENTITLEMENTS_FS=0`, worktree 디렉터리에서 `--build`) -- expected: 각각 전부 passed, 끝나면 그 project만 `down --volumes`. 공개 포트(127.0.0.1:5432 등) 때문에 main checkout의 compose 실행과 겹치지 않게 orchestrator가 순서를 잡는다.

**Manual checks:**
- `git diff --name-only <baseline>`에 `crates/web/`·`e2e/`·`Cargo.lock`·`migrations*`·`*.hex`·`crates/server/tests/golden/`·`crates/domain/`이 없다.
- `grep -n "workbench_snapshot" crates/application/src/services/access.rs crates/server/src/sse/mod.rs` -- 출력 없음.

## USER-DECISION DEFAULTS

1. 스냅샷 수명은 `notifications()` 호출 하나(쪽마다 사안당 1회 + 후보마다 큐 자리 확보 뒤 1회)이며 연결 단위 cache를 두지 않는다 — 지연이 지금과 같고 과다 노출 위험이 새로 생기지 않는다.
2. 스냅샷은 도메인 타입 `MaterialRegistered`·`ShareState`를 그대로 담는다; 도메인 정책 함수와 시그니처는 바꾸지 않는다.
3. 새 projection 표·migration 없이 workbench 후보 stream에서 세 이벤트 유형만 읽는다; artifact 제외는 상관 `NOT EXISTS`로 정확히 맞춘다.
4. 세션 쪽 읽기(`session_facts`, 세션 stream을 읽는 `expert_request_recipient`)는 이 엔트리에서 바꾸지 않는다(세션 하나 범위, 요청 dispatch에만, 쪽당 cache). 필요하면 엔트리 10 refactor sweep 후보로 Implementation Notes에 적는다.
5. memory backend는 자기 workbench fold를 `from_workbench`로 바꿔 구현한다(테스트 전용 backend, 구성상 동일).
6. 이전 전체 이력 판정은 production에서 지우고 `sse/tests.rs`의 oracle helper로만 둔다; `WorkbenchReadPort`를 `NotificationReadPort`의 supertrait에서 뺀다.
7. 테스트 카운터는 `policy_reads`를 더하고 `workbench_reads`는 0 단언용으로 남기며, 기존 단언 36곳(notifications.rs 33, sse/tests.rs 3)은 카운터 이름만 기계적으로 바꾼다.
8. conformance transcript에 세 backend 공통으로 한 줄을 더한다(golden 파일 아님).
9. e2e는 새 테스트 없이 PG 다음 Turso 전체를 worktree에서 고유 project 이름으로 돌리고, 포트 충돌을 피하려 main checkout의 compose 실행과 겹치지 않게 순서를 잡는다.

## Auto Run Result

- status: built. 기준 revision `fc4ae35`, 커밋 전에 `5a4ee4c`(12.3·12.5 계획) 위로 옮기고 13.6과 함께 게이트를 돌렸다.
- 게이트(워크트리 `wt-ideapot-sse`, 자체 target): fmt, clippy(workspace·s3·extract), workspace test 3074, local/s3 blob, extraction, pg_ignored, conformance(memory·Turso·PG transcript 동일), `xtask verify`, wasm build·clippy, license 모두 통과.
- e2e: Turso 전체 180 passed. PG 전체는 178/180(실패 `consensus.spec.ts:167`의 v3 개정이 "Context changed" 경쟁으로 거절, `invariant-impact.spec.ts:25` goto 시간 초과, 그 때문에 `sharing-defaults` 미실행). 새 스택 표적 실행에서 `consensus.spec`·`invariant-impact.spec` `--repeat-each=3` 12 passed, `sharing-defaults.spec --no-deps` 1 passed.
- 리뷰: gpt-6.1-sol(edge·blind), gpt-6.1-terra(감사); 구현자 sonnet-5.5와 다름. 위 Review Triage Log. 보류 1건(최종 인가와 enqueue 사이 철회)은 deferred-work.
