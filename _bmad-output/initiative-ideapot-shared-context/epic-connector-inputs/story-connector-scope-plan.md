---
title: '사안별 connector 범위 허용과 원본 권한 비확대'
type: 'feature'
ticket: '4'
created: '2026-11-11'
status: done
baseline_revision: 'aa383d3'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/epic-connector-inputs.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-online-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-failures-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-credentials-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-sharing-defaults-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map에서 "확인"으로 적은 경로·심볼은 HEAD `5cc1b11` working tree에서 직접 읽은 실제 코드다. **선행 계획 이름**(아직 코드에 없음, 엔트리 1은 구현 중): 엔트리 1 `story-connector-online-tracer-plan.md`의 `ConnectorKind::Web`, `SourceBoundary::{PublicWeb, ConnectionInternal}`, `ConnectorSource { kind, connection, provider, boundary, collected_at_micros, version, format, body_sha256, issue }`와 `MaterialRegistered.connector`, 검증기 `MaterialRegistered::connector_is_consistent()`, `crates/application/src/connectors_config.rs`(`ConnectorsConfig`, `check_address` → `CheckedAddress { normalized, origin }`), `ports/connector.rs`(`ConnectorFetchPort`, `WebFetchRequest`, `WebFetchOutcome::{Fetched, Failed, Refused}`), `services/connector.rs`(`ConnectorPorts`, `online_sources`, `preview_online_material`, `register_online_material`), wire `OnlineSourcesWire`/`OnlineSourceWire { connection, label, boundary, origins }`/`OnlineMaterialWire`, 정책 거절 문장 `This address is not among the allowed online sources.`, `connector-fake` 제어 API(`fakeDocument`·`fakeHits`), e2e `online-material.spec.ts`; 엔트리 2 `story-connector-failures-plan.md`의 `MaterialRevised.connector`, `MaterialState.connector`, fold `malformed`, `ConnectorAdmission`, `import_online_material_again`, `OnlineMaterialWire.can_import_again`, `connector-failures.spec.ts`; 엔트리 3 `story-connector-credentials-plan.md`의 연결 설정 v2 `auth`, `WebFetchRequest.credential`, CLI의 `IDEAPOT_CONNECTORS_CONFIG` 읽기(`connectors check`), playwright 서비스의 `IDEAPOT_CONNECTORS_CONFIG` env, `connector-credentials.spec.ts`. 이 계획이 새로 제안하는 이름(`crates/domain/src/connector.rs`, `ConnectorScopeEvent`, `ConnectorScopeGranted`, `ConnectorScopeRevoked`, `connector_scope_stream_id`, `ConnectorScopeState`, `WebScope`, `ConnectorSource.grant`, `MaterialRefs::scope_revoked`, `services/connector_scope.rs`, `PermittedWebScopes`, `ConnectorScopesWire`, `admin connector-scope`, `connector-scope.spec.ts`, `grantScope` 등)은 모두 **계획 전용**이다. 엔트리 5(`Plan115Sharing`)에 이 계획의 이벤트·`scope_revoked`·S-05 문구·e2e 수치를 같은 내용으로 통지했다. 착수 시 선행 이름이 실제 코드와 다르면 실제 이름을 따르되 아래 행동·보안 계약을 보존하고 Implementation Notes에 차이를 적는다.

<intent-contract>

## Intent

**Problem:** 엔트리 1–3 뒤 connector 가져오기는 운영자 연결 설정의 허용 origin 전체에 대해 모든 사안의 모든 구성원에게 열려 있다. 사안마다 구성원이 다른데 배포 전체 허용 목록만 쓰면 한 사안 구성원이 다른 팀의 내부 문서를 가져올 수 있어 제품이 원본 권한을 사실상 넓힌다(D4-B의 문제). 사안별 허용을 기록·철회할 권한 사실도, 철회 뒤 기존 자료가 어떻게 보이고 무엇이 막히는지도 없다.

**Approach:** 3.15의 CLI 지정 sharing 관리자만 CLI로 사안에 범위(웹: 연결 id + origin + 경로 접두사)를 허용·철회하고, 이는 새 `crates/domain/src/connector.rs`가 소유하는 사안별 stream의 `ConnectorScopeGranted`·`ConnectorScopeRevoked` ledger 사실이다(범위 본문은 `ContentRef`, 비교용 digest는 이벤트에). 모든 미리보기·등록·다시 가져오기(이후 새로고침)는 AD-8 판정 뒤 "연결 설정 허용 목록 ∩ 그 사안의 활성 허용 범위"를 redirect hop마다 다시 확인하고, 밖이면 네트워크 없이 엔트리 1의 같은 정책 거절 문장을 낸다. 자료는 자기를 허용한 grant id를 기록하고, 그와 같은 범위의 활성 허용이 없으면 S-05에 `Connector scope revoked`로 보이며 새 인용·다시 가져오기·새로고침에서 빠지되 기존 버전·인용은 그대로다. 사안 구성원은 S-12와 S-05 온라인 입력에서 허용 범위를 읽기만 한다.

## Boundaries & Constraints

**Always:**

- **영속 사실(AD-8·AD-5·AD-3).** 범위 허용·철회는 ledger 이벤트다: grouped `DomainEvent::ConnectorScope(ConnectorScopeEvent)`(기존 `Concept`·`Delivery` 묶음 선례), 변형 `ConnectorScopeGranted { topic_id, grant_id, connection, kind: ConnectorKind, scope: ContentRef, scope_sha256: ContentDigest, granted_by }`와 `ConnectorScopeRevoked { topic_id, grant_id, revoked_by }`. stream은 사안마다 하나인 `connector_scope_stream_id(topic_id)`(`topic_policy_stream_id`와 같은 v5 namespace·예약 id 충돌 회피 방식, 새 namespace 상수)이고 `connector` 모듈만 발행한다. 이 stream은 `workbench_topic_of`·memory `belongs`·PG/Turso 귀속으로 그 사안의 workbench snapshot에 들어간다(그래서 철회 상태가 기존 단일 snapshot fold로 계산된다). 사안 stream 자체에는 쓰지 않는다(허용·철회가 구성원 명령의 사안 version 기대를 깨지 않음). 연결 설정 파일만으로 두지 않는다(사안별 표현·행위자·철회 이력이 없고 AD-8 "권한은 ledger 이벤트로 계산"에 어긋남). 변경 가능한 grants 테이블·캐시도 두지 않는다(AD-5).
- **범위 값(AD-4).** 범위 본문은 content store의 `web-scope-v1\n{origin}\n{path_prefix}`(끝 개행 없음)이고 이벤트에는 `ContentRef`와 그 본문 UTF-8 바이트의 SHA-256만 있다. 범위를 쓰는 모든 읽기는 본문을 읽어 digest 일치·파싱 성공을 확인하며 실패는 `Unavailable`이다(건너뛰지 않음). 비교·중복·철회 판정은 `(connection, scope_sha256)`로 순수하게 한다.
- **범위 의미(웹).** origin은 엔트리 1 origin 규칙(http/https, 도메인 host, 기본 port 정규화, userinfo·query·fragment·경로 없음)으로 정규화한다. 경로 접두사는 `/`로 시작, 1–512자, `%`·`?`·`#`·`\`·공백·제어문자 없음, `.`·`..` 세그먼트와 `//` 없음; 생략 시 `/`. 판정은 domain 순수 함수 `WebScope::permits(origin, path)`: origin 정확 일치 ∧ (접두사 `/` ∨ path == 접두사 ∨ path가 접두사로 시작하고 접두사가 `/`로 끝나거나 다음 문자가 `/`), 대소문자 구분. 접두사가 `/`가 아니면 path에 `%2F`·`%5C`·`%2E`(대소문자 무관)가 있으면 거절한다. 유효 허용 = 엔트리 1 `check_address` 통과(연결 설정 허용 origin) ∧ 그 사안의 그 연결 활성 grant 중 하나가 permits. 이 판정은 application `PermittedWebScopes::permits(&CheckedAddress)` 하나로만 하고 domain 함수를 호출한다(AD-8 단일 판정).
- **사용 시점 판정.** 미리보기: 엔트리 1 `topic_access` 가벼운 판정 → scope stream 읽기(`LedgerReaderPort::load_events`, 버전 V)와 그 연결 활성 grant 본문 읽기 → 판정 → (엔트리 2 admission → 엔트리 3 자격 증명) → fetch → **반환 직전** `load_events_from(stream, V)`가 비어 있지 않으면 새 상태로 요청 주소를 다시 판정해 허용이 아니면 본문을 버리고 정책 거절 문장(AD-8 비동기 조회 재판정). 등록·`Import again`(이후 엔트리 6 새로고침): 기존 prelude(`person` → 원문 검증 → digest·key → `member_snapshot` → `lookup_idempotent` replay) **뒤**, admission·자격 증명 **앞**에서 snapshot의 scope 상태로 판정하고, commit의 `expected_versions`에 `{connector_scope_stream_id(topic), V}`(V = snapshot 안 그 stream 이벤트 수)를 더해 판정과 commit 사이 철회·허용을 `Conflict`·쓰기 0으로 만든다. replay는 범위를 다시 보지 않고 원래 영수증을 준다(가져오기 0). 요청 digest에는 범위가 들어가지 않는다.
- **같은 거절.** 연결 설정 밖, 활성 grant 밖(같은 origin의 다른 경로 포함), 다른 사안에만 있는 grant, 철회된 grant, 대상 문서가 원본에 있든 없든 — 모두 엔트리 1 문장 `This address is not among the allowed online sources.`, 쓰기 0, 가짜 서버 hit 0(네트워크 전 판정)이며 미확인 등록 대상이 아니다. adapter hop 루프는 매 hop을 `WebFetchRequest.permitted: &PermittedWebScopes`로 다시 판정해 grant 밖 redirect(같은 origin 포함)는 `Refused`, 대상 요청 0이다.
- **자료와 grant.** `ConnectorSource`에 `#[serde(default, skip_serializing_if = "Option::is_none")] grant: Option<Uuid>`를 더한다(canonical None 생략, 엔트리 1·2·3 golden 바이트 불변). 새 등록·엔트리 2 `Import again` 개정은 요청 주소를 허용한 grant(여럿이면 가장 긴 경로 접두사, 같으면 가장 작은 grant id)를 반드시 기록한다(application 보장; domain 검증기는 Some이면 nil 아님). `MaterialRefs::scope_revoked()` = connector 자료이고 현재 버전 출처의 `grant`가 None이거나, 그 grant와 같은 `(connection, scope_sha256)`의 활성 grant가 이 사안에 없을 때 참(같은 범위 재허용은 표시를 닫는다; 좁힌 재허용은 닫지 않는다). 참이면 `excluded()`에 포함되어 엔트리 2의 단일 깔때기(새 근거 인용·AI 첨부·breadth·client relay·생성 산출물·concept 출처·handoff)에서 빠진다. fold가 이 사안 scope 이벤트에서 모순(없는 grant 철회, 같은 grant id 재허용, 다른 사안 topic_id)을 보면 connector 자료 전부 `scope_revoked`(fail closed)이고 connector 읽기·명령은 `Unavailable`이다.
- **철회 효과.** 철회는 `ConnectorScopeRevoked` 하나만 남긴다: 자료 이벤트·`ChangeCauseKind`·주장 재검토·버전 변화 없음, 기존 주장의 인용·자료 버전·저장 사본은 그대로 보인다. 새 미리보기·등록·`Import again`(`The connector scope for this material was revoked.` — 이미 그 자료를 보는 등록자에게만 가는 문장, 가져오기 0)·새 근거 인용(`Material whose connector scope was revoked cannot be cited as evidence`)이 막힌다. S-05 자료 행: `Connector scope revoked`와 `An administrator revoked the scope this material was fetched under. It keeps its recorded versions, but it cannot be imported again, refreshed, or cited as new evidence.`, `Import again` 숨김(`can_import_again` false).
- **누가(3.15 신뢰 경계).** 허용·철회는 CLI에서만 하며 `--as` 계정이 workspace policy stream의 sharing 관리자이고 **동시에** 그 사안 구성원이어야 한다(비관리자 `Denied`, 비구성원·없는 사안 `NotFound`, 사람 아닌 주체 `Denied`). 웹 server fn·HTTP 쓰기 경로는 없다(구성원·소유자는 쓸 수 없음). 순서: `person` → 원문 검증(연결 설정 포함) → digest·key → `topic_command::member_snapshot`(guard 획득) → workspace policy 관리자 확인 → `lookup_idempotent` replay(**인가 뒤**; 3.15 `set_sharing_default`의 replay-먼저 선례를 따르지 않는다) → 본문 읽기·decide → commit(`expected_versions`: workspace policy stream 읽은 버전 + scope stream 버전, `topic_guard: TopicSnapshotGuard::for_topic(topic, snapshot.access.authorization_position)`, content write 0/1, 이벤트 0/1, receipt). 같은 활성 범위 재허용·없는 범위 철회는 각각 이벤트 0(`already granted`)·`Invalid("No active connector scope matches.")`. 사안당 활성 grant 64개 상한(`This topic already has 64 connector scopes. Revoke one first.`). 관리자 지정 해제·구성원 제거는 기존 grant를 철회하지 않는다.
- **읽기 표시.** S-12(`/topics/:topic_id/sharing-settings`)에 읽기 전용 `Connector scopes` 절과 S-05 온라인 입력의 원천 목록은 같은 application 읽기(구성원만, 비구성원·없는 사안 같은 `not found`)를 쓴다: 활성 grant만, 항목은 연결 label(설정에 없으면 연결 id와 `Not configured`)·경계 표지·`{origin}{path_prefix}`. grant id·관리자 UUID·`granted_by`·철회 이력은 DTO에 없다. 엔트리 1 `online_sources`는 활성 grant가 하나라도 있는 연결만 내고 `OnlineSourceWire.origins`를 `allowed_prefixes`(허용 접두사 목록)로 바꾼다.
- **원본 경계 표지(닫힌 어휘).** `SourceBoundary` = `PublicWeb`(`Public web`)·`ConnectionInternal`(`Connection-internal document`)·`PublicChannel`(`Public channel`)·`PrivateChannel`(`Private channel`). 이 엔트리는 앞 둘만 쓰고(연결 설정 `boundary`에서), 채널 두 값은 엔트리 9가 serde 태그·canonical·golden과 함께 더한다(Design Notes 계약). 표지는 자료 등록 시점 연결·제공자 관찰에서 오고 grant가 정하지 않는다.
- **알림.** 새 이벤트의 `notification_topic`은 `Some(topic_id)`, `notification_decision`은 구성원에게 기존 `N::Topic`(topic 범위 `SharingDefaultSet` 선례), 비구성원·제거된 구성원 `None`. 새 `ChangeKind`·attention 항목 없음(범위 철회 attention은 엔트리 11). S-05는 기존 `WORKBENCH_KINDS`(Topic 포함)로, S-12 새 절은 `ChangeKind::Topic` 하나에만 debounce 재조회한다.
- 기존 golden `.hex`(엔트리 1–3 것 포함) 바이트 불변; 새 golden은 정확히 셋: `connector_scope_granted.canonical.hex`, `connector_scope_revoked.canonical.hex`, `workbench_material_registered_web_granted.canonical.hex`.

**Never:** 웹·HTTP로 범위 허용·철회, 구성원·사안 소유자의 허용, 관리자 아닌 CLI 계정의 허용, 범위 판정 전 네트워크 요청, 범위 밖 거절을 대상 유무·원인에 따라 다른 문장·시간·hit로 구분, 범위 밖 결과의 '미확인' 등록, 철회 때 자료 이벤트·재검토 원인·버전 변경·기존 인용 제거, 철회된 자료의 새 인용·다시 가져오기·새로고침, grant id·관리자 UUID·철회 이력·`scope_sha256`의 DTO·DOM·SSE·로그 노출, 연결 설정만으로 사안 범위 표현, grants 가변 테이블·캐시, 구성원별 원본 권한 확인(D4-C, OIDC·DF-3 뒤), Git·Slack·Teams 범위 구현(엔트리 7·9·10; 계약만), 범위 철회 attention·새 `ChangeKind`(엔트리 11), S-04 공유·AI opt-in 변경(엔트리 5), 새 외부 crate, `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden 변경, 사용자 미커밋 파일(`crates/server/src/{main,otel}.rs`, `xtask/src/observe.rs`, `.env.example`, `docs/devcontainer-host-browser.md`) 수정과 공유 파일(`README.md`·`docker-compose.yml`·`Cargo.lock`·`.gitignore`·`crates/server/Cargo.toml`)의 기존 줄 변경.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 허용 | 관리자·구성원 `admin connector-scope grant --as a --topic T --connection fake-docs --origin http://connector-fake:8090 --path-prefix /docs/scoped/` | `ConnectorScopeGranted` 1·content 1·receipt 1; S-12·S-05 원천 목록에 `http://connector-fake:8090/docs/scoped/`; 구성원 SSE `topic` | stdout `connector scope grant recorded` |
| 범위 안 등록 | `…/docs/scoped/a.md` 미리보기·등록 | 엔트리 1 결과 + `connector.grant = G` | — |
| 범위 밖 | 같은 origin `/docs/other.md`(있음)·`/docs/missing.md`(없음), grant 없는 연결 `fake-public`, 사안 U에만 있는 grant, `/docs/scoped/%2E%2E/x`, `/docs/scopedX/a.md` | 모두 같은 정책 거절, 쓰기 0, 가짜 hit 0 | 문장·응답 key 동일 |
| hop | grant 안 문서가 같은 origin grant 밖 경로로 redirect | `Refused` → 정책 거절, 대상 hit 0 | — |
| 철회 | 같은 범위로 `revoke` | `ConnectorScopeRevoked` 1, 자료 이벤트 0; S-05 `Connector scope revoked`; 기존 주장 인용·자료 버전 불변; 근거 후보에서 빠짐; 새 미리보기·등록 거절 | `Import again` → `The connector scope for this material was revoked.`, 가져오기 0 |
| 재허용 | 같은 범위 다시 `grant` | 새 grant id; 표시 닫힘·근거 후보 복귀 | 좁힌 범위 재허용은 닫지 않음 |
| 철회 경쟁 | 등록 fetch 지연 중 철회 commit | 등록 `Conflict`, 쓰기 0 | 미리보기는 반환 직전 재판정으로 정책 거절, 본문 미반환 |
| 권한 | 비관리자 구성원 / 관리자 비구성원 / 없는 사안 / AI 주체 / 웹 `POST /api/grant_connector_scope` | `Denied` / `NotFound` / `NotFound` / `Denied` / 404; 모두 쓰기 0 | CLI는 모두 `connector scope request failed`, exit 1 |
| replay | 같은 command id 재실행 / 같은 id 다른 범위 / 관리자 해제 뒤 같은 요청 | 같은 결과·이벤트 증가 0 / `Conflict` / `Denied`(인가가 replay보다 먼저) | — |
| 입력 | 설정에 없는 연결, 연결 origin 밖, 잘못된 origin·접두사, 65번째 grant, 설정 env 없음 | 각 고정 문장(Design Notes), backend 열기 전 거절(설정 없음은 exit 2) | 쓰기 0 |
| 손상 | 범위 본문 digest 불일치·파싱 실패 / 없는 grant 철회 이벤트 | connector 읽기·명령 `Unavailable` / connector 자료 전부 `scope_revoked` | 건너뛰지 않음 |
| 기존 자료 | 엔트리 1–3 golden·`grant` 없는 connector 자료 | 바이트·decode 불변; `grant` None은 `scope_revoked` | — |

</intent-contract>

## Code Map

- `crates/domain/src/sharing_policy.rs` — 확인: `WORKSPACE_POLICY_STREAM_ID`, `TOPIC_POLICY_NAMESPACE`, `topic_policy_stream_id`(v5 + 예약 id 충돌 루프), `SharingAdminDesignated/Revoked`, `SharingPolicyState { admins, default }::apply`. 새 stream id·관리자 집합 재사용 지점.
- `crates/application/src/services/sharing_policy.rs` — 확인: `designate_sharing_admin`(CLI 전용, 기존 관리자 불요), `set_sharing_default`(receipt 조회 → 관리자 확인 순서 — 이 엔트리는 따르지 않음; `TopicSnapshotGuard::for_topic(topic_id, snapshot.authorization_position)`, workspace·topic policy 두 `ExpectedStreamVersion`), `load_policy`, `read_sharing_policy`(stable head 재시도), `human_id`, `command_key`, `record`, `SharingPolicyError`.
- `crates/application/src/services/topic_command.rs` — 확인: `TopicCommandPorts { commit, reads, ids, .. }`, `person`, `raw_line`, `length_prefixed`, `topic_command_key`, `member_snapshot`(guard + `WorkbenchSnapshot`).
- `crates/cli/src/main.rs` — 확인: `admin()` 분기(`Some("sharing") => admin_sharing`), `parse_sharing_command`(backend 열기 전 전체 검증, 모르는·중복·부적용 flag·빈 값 거절)과 `COMMANDS` 표 테스트, `admin_sharing`(`backend.accounts.account_id(handle)`, `admin_principal`, 실패 `sharing request failed`), `Backend::open`.
- `crates/domain/src/lib.rs` — 확인: `DomainEvent`의 grouped `Concept(concept::ConceptEvent)`·`Delivery(delivery::DeliveryEvent)`와 canonical `enc.field("Delivery", event)`. `crates/domain/src/delivery/events.rs` — 확인: `DeliveryEvent` 묶음·`topic_id()` 선례.
- `crates/domain/src/access.rs` — 확인: `notification_topic`(`SharingDefaultSet` topic 범위 → `Some`), `notification_decision`(`SharingDefaultSet` → 구성원 `N::Topic`).
- `crates/application/src/ports/persistence.rs` — 확인: `workbench_topic_of`. `crates/application/src/testkit/commit_memory.rs` — 확인: `workbench_snapshot`의 `belongs` match(`_ => stream_id == topic_id` fallback). `crates/adapters/src/{pg,turso}/topic_store.rs` — 확인: no-op arm 목록. `crates/adapters/src/{event_wire.rs, ledger_codec.rs}` — 확인: 이름·JSON·`reconstruct_event`·golden 표(:518).
- 교차 집계 exhaustive match — 확인: `crates/domain/src/{comment.rs, artifact/mod.rs, constitution/mod.rs, substrate/mod.rs}`, `crates/domain/tests/round_opened_golden.rs`, `crates/application/src/projections/{artifact,comment,comment_thread}.rs`, `services/{anchoring,round_opening}.rs`.
- `crates/application/src/services/workbench.rs` — 확인: `MaterialRefs::{unavailable, excluded, is_unconfirmed, status}`(:198–252), `Fold::from_snapshot`, 근거 인용 거절(:1463). `excluded()` 소비자 — 확인: `ai_session.rs:1030`, `breadth_depth.rs:391`, `client_relay.rs:825`, `artifact_generated/context.rs:641`, `concept/sources.rs:50`, `delivery/{compare.rs:557, items.rs:303}`.
- `crates/server/src/sse/mod.rs` — 확인: `NotificationDecision` → `ChangeKind` 대응(변경 없음).
- `crates/web/src/sharing_policy.rs` — 확인: S-12 `SharingSettings`(route `/topics/:topic_id/sharing-settings`, `routes.rs:1554`), `PolicyDetails`, `policy_error` 오류 매핑, `read_sharing_policy` server fn. `crates/web/src/workbench.rs` — 확인: `WORKBENCH_KINDS`. `crates/web/src/live_updates.rs` — 확인: `use_minimum`.
- `e2e/support.ts` — 확인: `run`(CLI `IDEAPOT_CLI`), `noLeaks`, `signIn`. `e2e/sharing-defaults.spec.ts` — 확인: 관리자 지정 `run(["admin","sharing","admin","add","--as",…,"--account",…])`과 원래 지정 상태 복원 패턴.

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/connector.rs`(새), `lib.rs` — `CONNECTOR_SCOPE_NAMESPACE`, `connector_scope_stream_id`; `ConnectorScopeEvent::{ConnectorScopeGranted(..), ConnectorScopeRevoked(..)}`(+`topic_id()`), 수동 `CanonicalEncode`(필드 알파벳 순); 범위 본문 `WebScope { origin, path_prefix }`의 `parse_body`/`to_body`/`permits`; `ConnectorScopeState`(활성 grant 표, `apply -> Result`로 모순 감지, `active_with(connection, sha)`); 순수 `decide_grant`/`decide_revoke`(입력: 상태, 해석된 범위, 명령; 중복 → 이벤트 없음, 상한 64, 없는 범위 철회 거절); `DomainEvent::ConnectorScope` arm과 Code Map의 모든 교차 집계 match, `notification_topic`/`notification_decision`(`N::Topic`). `crates/domain/src/source.rs`(엔트리 1 타입) — `ConnectorSource.grant`, 검증기에 nil 금지.
- [ ] Domain 테스트 — `crates/domain/tests/connector_scope.rs`(새): `permits` 표(경계·인코딩·대소문자·`/`), 본문 round-trip·거절 표, fold 모순, decide 표, stream id 결정성·충돌 회피, 알림 판정(구성원·비구성원·제거된 구성원). `crates/domain/tests/connector_scope_golden.rs`(새) + 두 hex, `crates/domain/tests/workbench_golden.rs`에 `workbench_material_registered_web_granted` 한 사례; 기존 hex 무변경·`grant` 없는 JSON decode.
- [ ] **새 이벤트 체크리스트** — `crates/adapters/src/event_wire.rs`(이름 `ConnectorScope`, JSON), `ledger_codec.rs`(`reconstruct_event` + golden 표 두 줄), `crates/adapters/tests/event_wire.rs` round-trip, legacy identity 테스트, PG/Turso `topic_store`(no-op arm과 topic 귀속을 `Delivery` 선례대로), `ports/persistence.rs::workbench_topic_of`, `testkit/commit_memory.rs` `belongs`(그리고 `_ =>` fallback이 숨기는 match 전부 grep), `crates/server/src/sse/tests.rs`에 구성원 `topic` 1·비구성원 0. `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`로 struct literal(`ConnectorSource`, `WebFetchRequest`, `ConnectorPorts`, `OnlineSourceWire`, `OnlineMaterialWire`) 누락을 찾는다.
- [ ] `crates/application/src/services/connector_scope.rs`(새), `services/mod.rs`, `lib.rs` — `ConnectorScopeCommandPorts { commit, reads, ledger, content, ids, clock }`; `grant_connector_scope`/`revoke_connector_scope(ports, config: &ConnectorsConfig, principal, ConnectorScopeRequest { topic_id, command_id, connection, origin, path_prefix }) -> Result<ScopeOutcome::{Granted, AlreadyGranted, Revoked}, ConnectorScopeError::{NotFound, Denied, Conflict, Unavailable, Invalid(String)}>`(Always 순서, 요청 digest = `connector-scope-grant-v1`/`-revoke-v1` ‖ topic 16바이트 ‖ lp(connection) ‖ lp(정규화 origin) ‖ lp(접두사), receipt에 outcome 1바이트); `read_connector_scopes(ledger, access, content, config, principal, topic) -> ConnectorScopesWire`(구성원만); `observe::command`. `PermittedWebScopes::{load(..), permits(&CheckedAddress), grant_for(&CheckedAddress)}`.
- [ ] `crates/application/src/services/connector.rs`(엔트리 1·2·3 파일) — 미리보기·등록·`Import again`에 Always의 판정 위치·expected version·반환 전 재판정; `ConnectorPorts`에 `ledger`; `online_sources`를 활성 grant 기준으로; `WebFetchRequest.permitted`; 등록·개정 출처에 `grant`. `services/workbench.rs` — fold에 `ConnectorScopeState`, `MaterialRefs::scope_revoked()`와 `excluded()` 포함, 인용 거절 문장, `OnlineMaterialWire.scope_revoked`, `can_import_again` false. `testkit/connector_stub.rs`·공용 seed helper `seed_connector_scope`(엔트리 1–3 application 테스트·conformance·server 테스트가 등록 전에 호출하도록 갱신).
- [ ] 응용 테스트 — `crates/application/tests/connector_scope.rs`(새): Matrix 전 행(stub fetch 호출 수 오라클, 이벤트·content·receipt 수 불변), 범위 밖 다섯 경우의 오류 값·문자열 동일, 비관리자·비구성원·AI 주체, 인가 뒤 replay, 관리자 해제 뒤 replay `Denied`, 경쟁 주입(fetch 중 철회 commit → `Conflict`; 미리보기 반환 전 철회 → 거절·본문 없음), 철회 뒤 기존 주장 인용·자료 버전 불변과 새 인용 거절, `excluded()` 소비자별 제외, 재허용 복귀·좁힌 재허용 미복귀, 손상 본문 `Unavailable`, 두 digest의 **독립 오라클**(손으로 쓴 바이트).
- [ ] Conformance — `crates/application/src/testkit/conformance/persistence/connector_scope.rs`(새, `persistence.rs` 등록, memory·PG·Turso): 관리자 지정 → 허용(content 1·이벤트 1·snapshot 귀속·codec 재구성 동일) → 범위 안 등록 → 철회 → `scope_revoked` → 재허용 → commit fault 단계별 rollback → 다른 사안 불변 → 직접 `CommitBatch`로 넣은 손상 본문 `Unavailable`.
- [ ] `crates/adapters/src/connector/web.rs`(엔트리 1) — hop마다 `permitted.permits`; `crates/adapters/tests/connector_web.rs`에 grant 밖 같은 origin redirect `Refused`·대상 hit 0.
- [ ] `crates/cli/src/main.rs` — `Some("connector-scope") => admin_connector_scope`; `parse_connector_scope_command`(`grant|revoke --as --topic --connection --origin [--path-prefix] [--command-id]`, `list --as --topic`; 전부 backend 열기 전 검증, sharing parser와 같은 거절 규칙과 `COMMANDS` 표 테스트); 설정은 엔트리 3의 `IDEAPOT_CONNECTORS_CONFIG` 읽기 재사용; 출력 `connector scope grant recorded` / `connector scope already granted` / `connector scope revoke recorded` / `list`는 `ConnectorScopesWire` JSON; `Invalid`는 `connector scope request failed: {문장}`, 그 밖 `connector scope request failed`(exit 1); 사용법·설정 오류 exit 2. 상위 사용법 문자열에 추가.
- [ ] `crates/wire/src/connector.rs`(엔트리 1) — `ConnectorScopesWire { scopes: Vec<ConnectorScopeWire { source, boundary, allowed }> }`, `OnlineSourceWire.origins` → `allowed_prefixes`, `OnlineMaterialWire.scope_revoked: bool`(`#[serde(default)]`); `crates/server/tests/*`·`crates/wire/tests`·`e2e/*`의 key-set 단언 전부 갱신.
- [ ] `crates/web/src/sharing_policy.rs`, `crates/web/src/online_material.rs`, `crates/web/src/workbench.rs` — server fn `read_connector_scopes(topic_id)`(POST, 오류 매핑은 `policy_error` 선례); S-12에 `section[aria-labelledby="connector-scopes-heading"]` h3 `Connector scopes`, 항목 `{source} — {boundary}: {allowed}`, 빈 상태 `No connector scopes are allowed for this topic.`, 안내 `Connector scopes are granted and revoked only through the CLI by a sharing administrator. A scope never widens what the connection itself can reach.`, 실패 `Connector scopes could not be loaded.`(빈 목록으로 그리지 않음), `ChangeKind::Topic` debounce 재조회; S-05 온라인 입력 `Allowed addresses start with: {allowed_prefixes}`, 활성 grant 없음 `No online sources are allowed for this topic. A sharing administrator can allow them.`; 자료 행 철회 두 줄. 웹 단위 테스트(SSR 문구, 실패 ≠ 빈 목록, 쓰기 form 부재).
- [ ] `crates/server/tests/connector_scope_access.rs`(새) — S-12 읽기·원천 목록 key set과 UUID·`scope_sha256` 부재, 비구성원 `not found`, `/api/grant_connector_scope`·`/api/revoke_connector_scope` 404, 범위 밖 다섯 경우 같은 응답 본문·stub 호출 0, 비구성원 SSE 프레임 없음; 이어서 `ideapot-server` 모든 test target.
- [ ] `e2e/support.ts`(새 helper `grantScope(topic, adminHandle, connection, origin, prefix?)`·`revokeScope(..)`만: 관리자가 아니면 지정 → CLI → 원래 지정 상태 복원, sharing-defaults 패턴), `e2e/online-material.spec.ts`·`e2e/connector-failures.spec.ts`·`e2e/connector-credentials.spec.ts`(등록 전 `grantScope`; 엔트리 1 정책 거절 사례가 같은 경로를 계속 지나도록 `fake-docs`·`fake-public`·`fake-auth-docs`에 `/` 허용; 테스트 수 불변), `e2e/connector-scope.spec.ts`(새, `existing` 등록) — **정확히 3 tests**: (1) 관리자(구성원)·비관리자 구성원·비구성원: 허용 → S-12 절·S-05 원천 목록에 접두사, 구성원 probe `topic`·비구성원 없음, 범위 안 등록 성공(hit 2), 범위 밖 다섯 경우 같은 문장·이벤트 kinds 불변·hit 0, 비관리자·비구성원 CLI 실패와 이벤트 0, 쓰기 endpoint 404, `noLeaks`(관리자 계정 id·grant id); (2) 철회: 등록 → 그 자료를 근거로 주장 기록 → 철회 → S-05 `Connector scope revoked`·주장 인용과 자료 버전 불변·`material` 알림 0·Record claim 근거 후보에 없음·같은 주소 미리보기 거절 → 같은 범위 재허용 → 표시 사라짐·근거 후보 복귀; (3) 경쟁·hop: 지연(`delay_ms`) 문서 등록 중 CLI 철회 → 확정 Conflict 문장·쓰기 0, 미리보기 지연 중 철회 → 정책 거절·본문 미표시, grant 밖 redirect → 거절·대상 hit 0. `settledTopicText`는 S-12가 별도 페이지라 바꾸지 않는다.
- [ ] `README.md`(엔트리 1 온라인 자료 절 안 삽입, 사용자 Observability 절·hunk 금지), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(추가만) — README: 범위 모델(설정 ∩ 사안 허용), CLI 사용법과 권한, 철회 효과, 같은 거절, S-12 표시, e2e 수치 **65 spec files / 64 baseline / stack당 179 tests**. deferred-work: 좁힌 재허용의 자동 재결합, 구성원별 원본 권한(D4-C), 범위 철회 attention(엔트리 11 확인용).

**Acceptance Criteria:**

- Given 연결 설정 허용 origin과 관리자가 사안에 허용한 범위, when 구성원이 범위 안·밖 주소를 미리보거나 등록하면, then 범위 안만 가져와지고 범위 밖(설정 밖, grant 밖, 다른 사안 grant, 철회, 대상 유무 무관)은 네트워크 요청 0·쓰기 0·같은 문장이다.
- Given 범위 철회, when 그 범위로 가져온 자료를 보면, then S-05에 `Connector scope revoked`가 보이고 버전·저장 사본·기존 인용은 그대로이며 새 인용·다시 가져오기·새 가져오기는 막히고, 같은 범위를 다시 허용하면 표시가 닫힌다.
- Given 비관리자·비구성원·AI 주체·웹 요청·관리자 해제 뒤 replay, when 허용·철회하면, then 모두 쓰기 0으로 거부되고 인가가 replay보다 먼저다.
- Given memory·PG·Turso, when conformance·codec·golden을 돌리면, then 같은 transcript·원자성·rollback이고 손상 범위는 `Unavailable`, 기존 golden 불변, 새 golden 정확히 셋이다. e2e는 64 / 63 / 176에서 **65 / 64 / 179**이며 외부 네트워크 없이 통과한다.

## Implementation Notes

## Plan Change Log

**Re-plan 2026-12-14 (baseline aa383d3).** The behaviour decisions of this plan (the Always/Never lists, the I/O matrix and USER-DECISION DEFAULTS 1-11) stand; the code map and verification numbers were written before 11.1-11.3, epic 12, 13.x and 15.1 and are superseded where listed here. Source: Scout114.

- **Types already exist (11.1-11.3):** `ConnectorKind::Web`, `SourceBoundary::{PublicWeb, ConnectionInternal}` and `ConnectorSource` (plus `revision: Option<ContentRef>`) live in `crates/domain/src/source.rs`; `MaterialRevised.connector`, `current_connector`, admission, `import_online_material_again`, credentials (`credential`, `forbidden`, rotation retry in `attempt`) exist. Only the scope events, `ConnectorSource.grant` and the checks are new. `crates/domain/src/connector.rs` is new and owns only the scope module.
- **Config and address API:** `ConnectorsConfig` is v2 (auth); `CheckedAddress` has a private `url` (no public `{ normalized, origin }`) and redirects use `check_redirect`; scope matching adds a deliberate public path/origin accessor. `ConnectorFetchPort` requests keep `credential` and `forbidden`; add `permitted` without weakening them. The source listing today returns every configured connection after membership authorisation; it becomes active-grant based.
- **S-12 and S-05 structure:** S-12 is `SettingsArea` (`settings_area.rs`, `settings_forms.rs`), read by the topic frame (`topic_frame.rs`) with closed refusal codes (`MessageCodeWire`, `refusal::refused`, `topic_read_refusal`), not `SharingSettings`/`PolicyDetails`. The new read follows the frame's refusal/reset and single-flight rules (CONVENTIONS), not `policy_error`. All new visible text goes through `Msg` (next free example index **2349**, English and Korean, experience gate); the raw literals in this plan are the English texts to catalogue.
- **Codec/golden anchors moved** (`ledger_codec.rs` golden table near :541, data-processing cases :602-635); the event checklist is the list in this plan's Execution step plus the recovery items below.
- **e2e numbers:** README says 100 spec files, 333 tests per backend, 89 baseline; one new 3-test spec gives **101 / 90 / 336** (re-check at build time). Register it in the global `testMatch`. Screen structure and locators go in `e2e/support.ts`; no literal component selectors in specs.
- **Recovery record (13.18) — new:** `ConnectorScopeRevoked` reduces what a topic may import, so it is a permission reduction the recovery record must hold; otherwise a dump taken before a revocation resurrects the grant. Add `EffectKind::ConnectorScopeRevoked` (tag 9), a `grant_id` field in `RecoveryEffect` (shape per kind, canonical codec, golden vectors regenerated; no pilot record exists yet, so v1 is extended in place and noted in the plan), `effects_of` mapping, replay planning in `recovery_replay.rs` (read `connector_scope_stream_id(topic)`, skip when the cause is present, no-op when the named grant is absent or already revoked, otherwise append a new `ConnectorScopeRevoked` with the original actor and no content write; never grants; a distinct later grant is never revoked because grant ids are unique), memory/PG/Turso replay coverage and `docs/pilot-operations.md` recovery sections. A grant is not a reduction and is never replayed; after a restore the operator re-grants through the CLI.
- **Size:** at least 41 files; built in three gated batches (one commit, reviewed per the usual loop): (1) authority and recovery: scope domain and events, stream attribution, codec and goldens, CLI grant/revoke/list, recovery effect and replay, conformance for the events; (2) enforcement and material state: checks at preview, register and import-again, per-hop permission in the adapter, race handling, `ConnectorSource.grant`, fold/`scope_revoked` and exclusion consumers, application and server tests; (3) member surfaces and regression: S-12 read-only section and S-05 source list via the frame, catalogue and refusals, CLI-driven e2e and inventory. Enforcement is switched on only in batch 2, after batch 1 gives an operable grant path.
- **Approvals (2026-12-14):** one ticket in three gated batches; recovery effect extends codec v1 in place (tag 9, `grant_id`); e2e grants through a seeded dedicated scope-administrator account (all as recommended).
- **e2e grants (new):** the 64/63/176 inventory in Acceptance and Verification is obsolete (see above). Specs from 11.1-11.3 need grants before registering. They run in the parallel `existing` project, while the sharing-defaults project is serialised because it toggles the shared administrator designations; toggling designations from `existing` specs would race. Plan: a dedicated, seeded e2e scope-administrator account that is a sharing administrator from seed and is admitted to each test topic by the CLI helper; no toggling of shared designations; `sharing-defaults.spec.ts` keeps asserting what it asserts (the DTO never shows a roster).

## Review Triage Log

QuickLens114Auth (authority, enforcement, recovery) and QuickLens114Surface (member surfaces, e2e, operability): 19 findings, 17 accepted and patched in one round, 2 declined.

| # | Finding | Decision |
|---|---|---|
| A1 P1 | Preview rechecked only the original address after the scope stream moved; a redirect through a since-revoked grant still returned a body | Patched: if the stream moved the preview refuses any redirected result and any no-longer-permitted request (hops are not observable) |
| A2 P1 | New citations were not guarded by the scope stream version | Patched: connector evidence adds the scope stream at the snapshot version to `expected_versions`; a revoke in between is a Conflict |
| A3 P1 | Import-again judged eligibility and fetch permission from different reads | Patched: one `load_scopes` read decides both; the material's own grant must be active |
| A4 P1 | Final membership check ran before the scope reload | Patched: it runs after the revalidation |
| A5 P2 | URL normalisation removed encoded-dot evidence | Patched: the raw-path flag travels with `CheckedAddress` and redirect locations; non-root prefixes refuse it |
| A6/S1 P1-P2 | Non-ASCII prefixes never matched the percent-encoded request path | Patched: the path is decoded (after refusing `%2F`, `%5C`, `%2E`, controls, invalid UTF-8) before matching |
| A7 P2 | The grant parser refused origins the configuration accepts (IDN) | Patched: grants go through the configuration's origin parser first |
| A8 P2 | A contradictory scope stream was reported as an ordinary revoke on import-again | Patched: the command path returns `Unavailable` first; the fold keeps the fail-closed flag |
| A9 P2 | Memory snapshot attribution by payload topic | Declined: memory, PG and Turso all attribute by the payload topic; only reachable by writing outside the service |
| A10/S6 P2 | The seed printed the scope administrator's UUID to the container log | Patched: stdout of both seed commands is discarded, stderr and exit status kept |
| S2 P2 | A preview stayed registerable after the refreshed source list stopped permitting it | Patched: the preview is hidden, receipt recovery state untouched |
| S3 P2 | The live source list restarted a plain resource per notification | Patched: single-flight read |
| S4 P2 | No debounce for the Settings scope read | Patched: 300 ms pause for live changes (an explicit reload after a live change also waits, as the attention read does) |
| S5 P2 | `${VAR:?}` made unrelated compose commands require the e2e-only variable | Patched: pass-through, validated inside the seed commands |
| S7 P2 | Out-of-scope refusals were not compared whole | Patched: status and body compared to the first refusal |
| S8 P2 | The narrower-regrant check could pass for the wrong reason | Patched: a material under `narrow/` too; only the identical scope clears the mark |
| S9 P3 | README baseline should be 98 | Declined: the README's existing "baseline" definition (89 before this ticket) is kept and incremented by one |
| S10 P3 | README mixed the not-found and policy refusals | Patched |

## Auto Run Result

**Built (three gated batches, one commit).**
- **Authority and recovery:** `domain::connector` (scope events, `WebScope`, `ConnectorScopeState`, decisions), `DomainEvent::ConnectorScope` with every exhaustive arm, codec, attribution and goldens; `grant_connector_scope`, `revoke_connector_scope`, `read_connector_scopes`; CLI `admin connector-scope grant|revoke|list`; recovery effect `ConnectorScopeRevoked` (tag 9, `RecoveryEffect.grant_id`, codec v1 extended in place) with replay that revokes only the named grant and never grants; persistence conformance scenario on memory, PG and Turso.
- **Enforcement and material state:** every preview, registration and import-again requires an active grant (config allow-list intersected with per-topic grants, per redirect hop, same refusal sentence, zero network, zero writes outside scope), revoke races end in `Conflict` or a dropped preview, `ConnectorSource.grant`, `MaterialRefs::scope_revoked` feeding `excluded()`, the citation guard.
- **Member surfaces and regression:** S-12 read-only `Connector scopes` section and S-05 allowed prefixes and revoked row (`Msg` 2349-2356, EN and KO), a seeded dedicated e2e scope administrator, helpers, the existing connector specs now granting scopes, new `connector-scope.spec.ts` (3 tests); inventory 101 spec files, 336 tests per stack.

**Verification (after the last edit):** `cargo fmt --check`; workspace clippy (pg, turso, test-kit) and wasm clippy; per-crate tests (domain, application, cli, wire, adapters with turso/connector features, server with test-kit, web lib 1467 passed); memory, Turso and PG persistence conformance and replay; `cargo xtask experience-check` and `verify`; e2e full suite on both stacks (see the commit).

**Not covered / residual.** A narrower re-grant does not auto-rebind older materials (they keep the revoked mark until the identical scope is granted); a preview that crossed a redirect while the scope stream moved is refused rather than partially trusted; per-member source permission waits for OIDC/DF-3; scope revocation attention is 11.11; the Git, Slack and Teams scope forms are contracts only (11.7, 11.9).

## Design Notes

**왜 사안별 별도 stream이고 snapshot 귀속인가.** 사안 stream에 쓰면 허용·철회가 사안 version을 올려 진행 중인 구성원 명령(공식화·실행 등 사안 version 기대)을 무관하게 `Conflict`로 만든다(impl-rules 반복 결함). sharing policy처럼 snapshot 밖에 두면 `excluded()`가 37개 `Fold::from_snapshot` 호출처 모두에서 추가 읽기를 요구해 PG advisory lock 부담이 커진다(4.7 교훈). `Execution`·`Concept`·`Delivery`처럼 별도 stream + topic 귀속이면 철회 상태가 기존 단일 snapshot fold로 계산되고, 명령은 scope stream version만 기대해 철회 경쟁을 정확히 그 명령에만 걸린다.

**왜 자료가 grant id를 기록하는가.** 철회 표시를 자료 위치 본문과 범위 본문의 비교로 계산하면 fold마다 content 읽기가 필요하다. grant id와 `scope_sha256`이면 순수 계산이고, 같은 범위 재허용은 `(connection, scope_sha256)` 일치로 표시를 닫는다. 좁힌 재허용이 표시를 닫지 않는 것은 fail closed 쪽 선택이며 엔트리 6 새로고침의 성공 개정이 새 grant로 다시 묶는다.

**Git·채널 범위 계약(엔트리 7·9·10이 구현).** 같은 이벤트의 `kind`와 범위 본문 버전으로 더한다: Git `git-scope-v1\n{repository owner/name}\n{path_prefix}`(경로 규칙은 웹과 같고 `..`·인코딩 우회 거절, ref는 범위가 아님), 채널 `channel-scope-v1\n{provider channel id}`(Teams는 `{team id}/{channel id}`; DM·group DM·chat은 grant 불가). 채널 자료의 `PublicChannel`·`PrivateChannel`은 가져올 때 제공자 정보로 정하고, 비공개 채널은 그 채널을 이름으로 허용한 grant만 통과한다(와일드카드 없음). CLI flag는 `--repository`·`--channel`로 같은 parser에 더한다.

**고정 CLI 입력 문장.** `Choose a configured connection.`, `Enter an origin such as https://docs.example.com.`, `This origin is not allowed for the connection.`, `Enter a path prefix that starts with /.`, `The path prefix cannot contain %, ?, #, \, spaces or control characters.`, `The path prefix cannot contain . or .. segments or //.`, `The path prefix is too long (512 characters at most).`, `This topic already has 64 connector scopes. Revoke one first.`, `No active connector scope matches.`, 설정 없음 `connector configuration is not set (IDEAPOT_CONNECTORS_CONFIG)`.

**compose·override.** 새 서비스·build context·env가 없다(엔트리 3이 playwright에 `IDEAPOT_CONNECTORS_CONFIG`를 둔다; 착수 시 없으면 그 한 줄을 두 playwright 서비스에 **추가**하고 Notes에 적는다). `/tmp/e2e-gate-override.yml`·`/tmp/Dockerfile.e2e` 변경 불필요.

## Verification

구현자는 `local://impl-rules.md`의 build-target·직렬 cargo 정책을 따르고, 검증은 메인 검증자가 한 번 실행한다:

**Commands:**
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: 새 arm·필드 누락 없음.
- `cargo test -p ideapot-domain --test connector_scope --test connector_scope_golden --test workbench_golden --test workbench --test round_opened_golden` -- expected: 통과, 새 golden 3, 기존 hex 변경 0.
- `cargo test -p ideapot-application --lib --test connector_scope --test online_material --test connector_failures --test connector_credentials --test persistence_conformance`, `-p ideapot-adapters --test event_wire`, `-p ideapot-adapters --features connector,connector-fake --test connector_web`, `-p ideapot-cli`, `-p ideapot-server`(모든 target, `--features test-kit` 포함), `-p ideapot-web --features server` -- expected: 통과.
- PG·Turso persistence conformance(impl-rules 명령) -- expected: `connector_scope` 시나리오 통과.
- `cargo fmt --check`, touched crates clippy `-D warnings`(web wasm 포함) -- expected: 통과, 새 `#[allow]` 0.
- PG·Turso compose e2e(게이트 override): `connector-scope`, `online-material`, `connector-failures`, `connector-credentials`, `sharing-defaults`, `attention-list`, `topic-workbench` 뒤 전체 -- expected: 65 spec / 64 existing / stack당 179 tests.

**Manual checks (if no CLI):**
- `git diff README.md`가 삽입과 e2e 수치 줄뿐이고 사용자 hunk가 그대로인지 확인한다.

## USER-DECISION DEFAULTS

1. 승인 D4 A: 가져오기는 연결 설정 허용 목록 ∩ 사안 허용 범위 안에서만 하며, 범위 밖은 대상 존재·원인과 무관하게 엔트리 1의 같은 정책 거절 문장·네트워크 0·쓰기 0이다.
2. 범위 허용은 사안별 ledger 이벤트(`ConnectorScopeGranted`/`Revoked`, 별도 사안 stream, workbench snapshot 귀속)이고 연결 설정·가변 테이블이 아니다. 범위 본문은 `ContentRef`, 비교는 이벤트의 `scope_sha256`.
3. 허용·철회는 CLI 전용이며 3.15 sharing 관리자이면서 그 사안 구성원인 계정만 할 수 있다. 웹 쓰기 경로는 없고, 관리자 지정 해제·구성원 제거는 기존 허용을 철회하지 않는다.
4. 3.15 `set_sharing_default`와 달리 인가(구성원·관리자 확인)가 idempotent replay보다 먼저다(관리자 해제 뒤 replay는 `Denied`).
5. 웹 범위 단위는 연결 id + origin(연결 허용 origin 중 하나) + 경로 접두사(기본 `/`, 세그먼트 경계 일치, 인코딩 우회 거절)다. 사안당 활성 범위 64개.
6. 자료는 자기를 허용한 grant id를 기록하고, 같은 `(연결, 범위)`의 활성 허용이 없으면 `Connector scope revoked`다. 같은 범위 재허용은 표시를 닫고, 좁힌 재허용은 닫지 않는다(fail closed). grant 없는 이전 connector 자료도 철회로 본다.
7. 철회는 자료 이벤트·재검토 원인을 만들지 않고 기존 버전·저장 사본·인용을 그대로 두며, 새 인용·`Import again`·새로고침·새 가져오기만 막는다(`excluded()` 깔때기로 AI·파생 입력에서도 빠짐).
8. 판정·commit 사이 철회는 등록을 `Conflict`로, 미리보기는 반환 직전 재판정으로 거절한다. replay는 범위를 다시 보지 않는다.
9. 구성원은 S-12 `Connector scopes` 절과 S-05 원천 목록에서 활성 범위(원천·경계·허용 접두사)를 읽기만 하며 grant id·관리자·철회 이력은 보이지 않는다.
10. 허용·철회는 구성원에게 기존 `topic` 알림만 보내고 새 `ChangeKind`·attention은 없다(범위 철회 attention은 엔트리 11).
11. 원본 경계 표지는 닫힌 네 값(`Public web`·`Connection-internal document`·`Public channel`·`Private channel`)이고 이 엔트리는 앞 둘만 쓴다. Git·채널 범위와 채널 경계는 Design Notes 계약대로 엔트리 7·9·10이 더한다.
12. 엔트리 1–3의 e2e·application·server 테스트는 등록 전에 범위를 허용하도록 갱신한다(테스트 수 불변). 새 spec 1개·3 tests로 64 / 63 / 176에서 65 spec files / 64 existing / backend stack당 179 tests.
