---
title: 'connector 변경 attention과 알림'
type: 'feature'
ticket: '11'
created: '2026-11-11'
status: done
baseline_revision: '0199e81'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/epic-connector-inputs.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-failures-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-scope-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-sharing-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-refresh-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-git-versions-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/story-connector-slack-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-attention-list-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-attention-plan.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map에서 "확인"으로 적은 경로·심볼은 11.1이 진행 중인 working tree(HEAD `5cc1b11` + 11.1 미커밋 변경)에서 직접 읽은 실제 코드다. **선행 계획 이름**은 아직 코드에 없고 다음 계획이 정의한다. 11.2 `story-connector-failures-plan.md`(`Import again`, `OnlineMaterialWire.can_import_again`, `MaterialVersionRefs.connector`, fold `malformed`), 11.4 `story-connector-scope-plan.md`(`ConnectorScopeEvent::{ConnectorScopeGranted, ConnectorScopeRevoked}`, `connector_scope_stream_id`, fold `ConnectorScopeState`, `MaterialRefs::scope_revoked()`, `ConnectorSource.grant`, `OnlineMaterialWire.scope_revoked`, e2e `grantScope`/`revokeScope`), 11.5 `story-connector-sharing-plan.md`(connector 자료 S-04 공유, audience는 계속 `Registrant`, e2e `shareMaterialWith`), 11.6 `story-connector-refresh-plan.md`(`MaterialUpstreamChanged`, `MaterialAccessRestored`, `MaterialRefs.pending_upstream`, `access_restorations`, `OnlineMaterialWire.{can_refresh, newer}`, e2e `refreshOnline`/`adoptNewer`), 11.8 `story-connector-git-versions-plan.md`(`ReviewedAtSource`, `MaterialState.known_reviewed`, `GitVersionsWire.reviewed_unavailable`), 11.9 `story-connector-slack-plan.md`(`RefreshOutcome::BoundaryChanged`, 이벤트 0), 11.10(Teams, 11.9 규칙 그대로). 이 문서가 새로 제안하는 이름은 `[P]`로 표시하며 모두 계획 전용이다. 착수 시 선행 이름이 실제 코드와 다르면 실제 이름을 따르되 아래 행동·비노출 계약을 지키고 Implementation Notes에 차이를 적는다.

<intent-contract>

## Intent

**Problem:** 11.2–11.10이 끝나면 connector 자료의 원본 쪽 사건(미채택 최신 버전 관찰, Git 검토 버전의 원본 소실, 새로고침이 기록한 접근 상실, 관리자의 범위 철회, 미확인 가져오기)은 S-05 자료 행에만 보인다. 등록자가 그 사안의 S-05를 열지 않으면 채택·다시 가져오기·철회할 일이 있다는 것을 모르고, 공유받은 구성원은 사본의 원본 접근이 끊기거나 범위가 철회되었음을 모른다. D6는 외부 통지 대신 볼 권한이 있는 구성원의 제품 내 attention을 약속했다.

**Approach:** 새 이벤트·저장·SSE 종류 없이, 4.7 `AttentionService::read_topic_once`가 이미 읽는 snapshot s0와 그 fold에서 connector 자료 항목 다섯 종류를 순수 파생한다(AD-5). 각 항목은 S-05가 같은 viewer에게 그리는 상태와 같은 판정 하나로 존재하고, 그 자료를 지금 볼 수 있는 구성원 중 행동할 수 있는 사람에게만 보이며, 범주는 기존 `ChangesAffectingMe`라 4.7 묶음 설정이 그대로 적용된다. 링크는 기존 S-05 자료 anchor `material-{id}`다. live 갱신은 기존 `ChangeKind::{Material, Topic}` 구독으로 충분하다.

## Boundaries & Constraints

**Always:**

- **읽기 계약(4.7·7.11 그대로).** 항목은 매 읽기에 계산하고 저장하지 않는다. 인가가 먼저다: `human_id` → `member_snapshot`(비구성원·없는 사안 같은 `NotFound`) → 판정 → s2 재확인(제거되면 그 사안 항목 전부 제외, scope면 `NotFound`, topic 버전이 다르면 재시도). 사안당 snapshot 수(s0 1 + s2 1)와 하위 서비스 읽기 수, content 읽기 수는 늘지 않는다(이 항목들은 본문을 읽지 않는다). s0에 connector 출처가 있는 `MaterialRegistered`가 없으면 아무것도 계산하지 않는다. 판정 함수는 `ClockPort`를 받지 않는다.
- **판정 하나(S-05 패리티).** 각 항목의 존재 조건은 S-05 DTO가 같은 viewer에게 그 상태를 보이는 조건과 **같은 함수**다(사본 금지). 선행 엔트리가 판정을 wire 조립 안에 inline으로 두었으면 `MaterialRefs`의 `pub(crate)` 메서드로 추출해 S-05와 attention이 함께 호출한다(S-05 바이트 불변). 판정 실패(fold `malformed`, 11.4 scope fold 모순, 손상 출처)는 viewer가 볼 수 있는 자료에 한해 그 사안 읽기의 `Storage` 오류로 전파한다(항목 없음으로 위장하지 않음, 7.11 선례). viewer가 볼 수 없는 자료의 손상은 그 viewer의 판정에 들어가지 않는다.
- **받는 사람(가시성 → 행동 가능).** 후보 자료는 connector 출처가 있고 철회(`withdrawal`)되지 않았으며 `allowed_materials(viewer, s0, fold)`에 든 자료뿐이다. 등록자 전용 정보(최신 버전, 검토 버전 소실, 미확인)는 등록자에게만, 공유받은 사람도 S-05에서 보는 상태(등록자 접근 상실, 범위 철회)는 등록자와 현재 공유받은 구성원에게 보인다. 공유받지 않은 구성원·비구성원·제거된 구성원의 목록·항목 수·응답·DOM·SSE는 등록자 전용 connector 자료가 있든 없든 바이트 단위로 같다(존재 oracle 없음).
- **항목 종류(전부 `AttentionCategory::ChangesAffectingMe`, Normal; kind tag는 `attention/items/tags.rs` 레지스트리에 추가).**
  - **K-S `connector_scope_revoked`**(11.4): `MaterialRefs::scope_revoked()`. 받는 사람: 등록자 + 공유받은 구성원. 끝남: 같은 `(connection, scope_sha256)` 재허용, 자료 철회, 공유 중지·제거. key revision: 그 자료의 grant와 같은 범위를 비활성으로 만든 가장 늦은 `ConnectorScopeRevoked` event id(grant 없는 이전 자료는 현재 버전 이벤트 id). since: 그 이벤트 시각.
  - **K-L `connector_access_lost`**(11.6, Git·Slack·Teams는 11.8–11.10이 같은 이벤트를 씀): 등록자 자신이 보고자인 열린 `MaterialAccessLost`가 있음(새로고침이 기록한 상실). 받는 사람: 등록자 + 공유받은 구성원. 끝남: 등록자의 `MaterialAccessRestored`, 철회, 공유 중지·제거. 다른 구성원의 수동 상실 보고는 이 항목을 만들지도 닫지도 않는다(기존 C2가 인용 주장을 다룸). key revision: 등록자의 가장 늦은 열린 `MaterialAccessLost` event id.
  - **K-U `connector_unconfirmed`**(11.2, 대화는 11.9·11.10): 현재 버전이 미확인이고 `can_import_again`과 같은 판정이 참. 받는 사람: 등록자만. 끝남: `Import again` 성공 개정, 철회, 범위 철회(K-S가 대신 보임). key revision: 미확인 현재 버전을 만든 이벤트 id.
  - **K-N `connector_newer_version`**(11.6 Web·대화, 11.8 Git): `pending_upstream`이 있음. 받는 사람: 등록자만(11.6 비노출: 관찰 표지·digest·시각은 등록자 읽기에만). 끝남: 채택(`MaterialRevised`), 원본이 현재 버전으로 되돌아간 관찰, 철회, 범위 철회. key revision: `pending_upstream` 관찰 이벤트 id(새 관찰 = 새 key = 다시 Unread).
  - **K-R `connector_reviewed_version_unavailable`**(11.8 Git만): 현재 검토 버전 원본 상태가 `Unavailable`(S-05 `GitVersionsWire.reviewed_unavailable`과 같은 판정)이고 `pending_upstream`이 없음. 받는 사람: 등록자만. 끝남: `OnTrackedBranch` 관찰, 채택, 철회, 범위 철회. key revision: 이번 `Unavailable` 구간을 시작한 관찰 이벤트 id.
- **자료당 하나(dedupe).** 한 viewer·한 자료에는 connector 항목이 최대 하나이며 우선순위 K-S > K-L > K-U > K-N > K-R로 고른다(위 단계가 아래 단계의 행동을 막기 때문: 범위 철회는 새로고침·채택·다시 가져오기를, 열린 상실은 채택을 막음). K-N과 Git 검토 버전 소실이 함께면 K-N 하나에 소실 문장을 덧붙인다. 상위 항목이 끝나 하위가 다시 보이면 하위 key는 원래 revision이라 읽음 상태가 유지된다. 기존 C2 `claim_review_needed`(인용 주장 단위)는 그대로 별도 항목이다(다른 행동).
- **문구·누출.** 항목에는 Design Notes의 고정 문장과 버전 번호만 담는다. 자료 제목, 원본 위치(URL·repo·경로·채널), 제공자·연결 이름, 버전 표지(ETag·commit·digest), `ConnectorIssue` 사유 문장, 제공자 오류, 구성원 UUID·handle을 담지 않는다. 링크 anchor `material-{material_id}`는 그 viewer가 이미 보는 S-05 요소 id뿐이다(4.7 C2 `claim-{id}` 선례). 항목 문장이 실시간 안내(`New for you: …`)로 그대로 나가도 같은 규칙이다.
- **live·알림.** 새 `DomainEvent`·`ChangeKind`·`NotificationDecision`·SSE payload·`access.rs` 판정 변경은 없다. 항목을 만들고 끝내는 모든 사실은 이미 기존 알림을 낸다: 관찰·채택·미확인 등록·`Import again`은 등록자에게 `material`(11.1·11.2·11.6), 상실·회복은 자료를 보는 사람에게 `material`(11.6), 범위 허용·철회는 구성원에게 `topic`(11.4), 공유 중지는 받은 사람에게 `access_recheck`(기존). web `ATTENTION_KINDS`는 이미 `Topic`·`Material`을 가지므로 목록은 바꾸지 않고 doc 주석만 connector 항목을 적는다. 외부 메일·push·webhook은 없다(D6).
- 사용자 미커밋 파일(`.env.example` `.gitignore` `Cargo.lock` `README.md` OTel 절 `docker-compose.yml` `xtask/src/observe.rs` `crates/server/{Cargo.toml,src/main.rs,src/otel.rs}` `docs/devcontainer-host-browser.md`)은 고치지 않는다. 예외는 `README.md` attention 절 안 삽입과 e2e 수치 줄뿐이다.

**Never:** 새 `DomainEvent`·golden·migration·projection 열·port 메서드, 새 `ChangeKind`·`NotificationDecision`·`AttentionCategory`·`AttentionScreenWire` 값·알림 설정 필드, 사안당 추가 snapshot·하위 서비스 읽기·content 읽기, 실패한 새로고침 시도·`boundary_changed`(이벤트 0 결과)를 항목으로 만들려고 무엇이든 저장하기, 연결 설정(`ConnectorsConfig`)을 attention 읽기에 넣기, 공유받지 않은 구성원에게 등록자 전용 자료의 어떤 신호, 공유받은 구성원에게 최신 버전·검토 버전·미확인 항목, 항목 문장에 제목·위치·제공자·표지·사유·UUID, 기존 4.7·6.9·7.7·7.11 항목의 판정·key·문구 변경, S-05 문구·DTO 변경, 시계·기한 기반 항목·재알림, 외부 통지, `serde_json::Value`, 새 `#[allow(clippy::...)]`.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 |
|---|---|---|
| 최신 버전 | O 등록(v1), 원본 변경 뒤 O가 Refresh | O: K-N(`…The topic still uses version 1.`), 링크 `material-{id}`; R(공유 안 받음)·비구성원: 목록 바이트 동일 |
| 채택 | O `Adopt this version` | K-N 사라짐; O의 인용 주장에 기존 C2(`Your Only-me material cited here was revised.`) |
| 반복·새 관찰 | 같은 본문 Refresh / 다른 본문 관찰 | key 불변·읽음 유지 / 새 key Unread |
| 되돌아감 | 원본이 v1 본문으로 돌아감 | K-N 사라짐 |
| 공유 중 최신 | 자료가 R에게 공유된 상태에서 관찰 | O: K-N 공유 문장 변형; R: 없음 |
| Git 소실 | force push(본문 같음) | O: K-R; 본문 다름이면 K-N + 소실 문장 |
| 접근 상실 | 403/404 Refresh, R에게 공유 중 | O: K-L 등록자 문장; R: K-L 공유 문장; C(무관) 없음 |
| 회복 | 이후 200 Refresh | O·R 모두 K-L 사라짐(새 관찰이면 O에 K-N) |
| 수동 보고 | R이 수동 접근 상실 보고 | 새 connector 항목 없음(기존 C2만) |
| 미확인 | O `Register as unconfirmed` | O: K-U; `Import again` 성공 뒤 사라짐; 실패는 그대로 |
| 범위 철회 | 관리자 철회, A(공유 중)·B(미확인) | A: O·R K-S; B: O K-S(K-U 숨김) |
| 재허용 | 같은 범위 재허용 | K-S 사라짐; B의 K-U가 원래 key·읽음 상태로 다시 |
| 철회·제거 | O `Withdraw` / R 공유 중지 / R 제거 | 그 자료 항목 전부 사라짐 / R 항목 사라짐 / R의 사안 항목 전부 사라짐 |
| 일시 실패·경계 | 503 Refresh / Slack 공개→비공개 `boundary_changed` | 항목 없음(기록 없음) |
| 설정 | O의 Changes that affect you = Once a day | `announce: false`, 다음 UTC일 요약에 포함 |
| 손상 | viewer가 보는 connector 자료 malformed / scope fold 모순 | 그 사안 읽기 실패 → 목록 `Attention items could not be loaded.` |
| 비구성원 scope | 비구성원·없는 사안 | 같은 `not found` |

</intent-contract>

## Code Map

- `crates/application/src/services/attention/mod.rs` — 확인: `read_reflected`(정렬 `(importance desc, since desc, key)`, `dedup_by(key)`, `announce`, `summaries`), `read_topic_once`(s0 `member_snapshot` → 조건부 하위 읽기 → s2 재확인 → `Fold::from_snapshot(&s0)`·`allowed_materials` → 항목 함수들 → `client_relay_items` → 산출물·전달 항목), `TOPIC_READ_ATTEMPTS`.
- `crates/application/src/services/attention/items.rs` — 확인: `Draft`, `item_key(kind, topic, subject, revision)`(`attention-item-v1`), `link`(screen `Topic`), `TopicRead::{draft, event_time}`, `claim_review_items`(C2: `MaterialRevised`/`Withdrawn`/`AccessLost`를 s0 역순으로 찾는 선례, 문구 `Your Only-me material cited here was revised.`). `items/tags.rs` — 확인: kind tag 레지스트리와 충돌 테스트. `items/artifacts.rs` — 확인: 하위 모듈 선례(7.11).
- `crates/application/src/services/workbench.rs` — 확인: `MaterialRefs::{is_unconfirmed, unavailable, malformed, excluded, ai_excluded, status}`, `MaterialVersionRefs`, `ChangeRefs`(event id 없음 → event id는 s0 스캔), `allowed_materials`, 공유 중 개정 거절의 inline 판정(약 2388–2400행; 11.6 채택이 같은 판정을 씀). 선행 계획 전용: 11.2 `can_import_again`, 11.4 `scope_revoked()`·`ConnectorScopeState`, 11.6 `pending_upstream`·`access_restorations`, 11.8 reviewed-unavailable 판정.
- `crates/application/src/services/access.rs` — 확인: `material_visible`, `sharing_states`. `crates/domain/src/access.rs` — 확인: `MaterialRegistered`/`Revised`(등록자 또는 TopicMembers)/`Withdrawn`/`AccessLost`(`material_visible`)의 `N::Material`, `ShareStopped` → 받은 사람 `N::AccessRecheck`, `ItemShared` → `N::Share`.
- `crates/server/src/sse/mod.rs` — 확인: `NotificationDecision` → `ChangeKind` 1:1 대응, payload는 kind·topic_id·cursor뿐(무변경). `crates/wire/src/lib.rs` — 확인: `ChangeKind`(무변경).
- `crates/wire/src/attention.rs` — 확인: `AttentionItemWire`, `AttentionLinkWire{label, anchor, screen}`, `AttentionScreenWire`(무변경), 모듈 문서의 "material title 없음" 규칙.
- `crates/web/src/attention.rs` — 확인: `ATTENTION_KINDS`(Topic·Material 포함, Share 제외 단언 테스트), `link_href`. `crates/web/src/workbench.rs` — 확인: S-05 `article id="material-{material.material_id}"`(650행). 무변경(목록은 `attention.rs`가 그림).
- 테스트·conformance 선례 — 확인: `crates/application/tests/{attention.rs, artifact_attention.rs, client_relay_attention.rs, notifications.rs}`, `crates/server/tests/{attention_access.rs, artifact_attention_access.rs}`, `crates/server/src/sse/tests.rs`, `crates/application/src/testkit/conformance/persistence.rs`(`artifact_attention`·`client_relay_attention` 등록, 1163·1194행).
- e2e — 확인: `e2e/support.ts` `attention`, `attentionItems`, `itemByKey`, `attentionRead`, `attentionReasons`, `openTopicAttention`, `knownKinds`, `noLeaks`, `probe`, `kinds`, `settledTopicText`, `fakeDocument`, `onlineRegister`; 선행 계획 전용 `grantScope`, `revokeScope`, `shareMaterialWith`, `importAgain`, `refreshOnline`, `adoptNewer`. `e2e/artifact-attention.spec.ts`(3 tests 선례). `README.md` `### Attention list and personal notifications`(738행), e2e 수치 단락(964·1022행: 현재 62 / 61 / 170).

**선행 의존(구현자가 건너뛰면 안 되는 것).**

| 항목·작업 | 필요한 선행 사실·이름 | 선행 |
|---|---|---|
| 후보 자료(`connector` Some) | `MaterialRegistered.connector`, `connector_is_consistent` | 11.1(확인) |
| K-U, 손상 전파 | 미확인 버전·`can_import_again`·`Import again` 개정·fold `malformed` | 11.2 |
| K-S, 우선순위 최상위 | `ConnectorScopeRevoked` 이벤트·scope stream의 snapshot 귀속·`scope_revoked()`·`ConnectorSource.grant` | 11.4 |
| 공유받은 구성원 수신 | S-04 connector 공유, audience `Registrant` 유지, 받은 사람의 S-05 상실·철회 줄 | 11.5 |
| K-N, K-L 끝남(회복), 등록자 보고 상실 | `MaterialUpstreamChanged`·`pending_upstream`·`MaterialAccessRestored`·채택 | 11.6 |
| K-N Git(경로 범위 최신)·K-R | `reviewed_at_source`·`known_reviewed`·`GitVersionsWire.reviewed_unavailable` | 11.7·11.8 |
| 대화 자료의 K-N·K-L·K-U, 경계 전환 무항목 | Slack 새로고침 dispatch·`boundary_changed` 이벤트 0 | 11.9 |
| Teams 자료 | 11.9 규칙 그대로(새 판정 없음) | 11.10 |
| 범주·설정·key·정렬 | `ChangesAffectingMe`, `effective_delivery`, `item_key` | 4.7(확인) |
| 하위 모듈·kind tag 레지스트리·패리티 시험 방식 | `items/artifacts.rs`, `items/tags.rs` | 7.11(확인) |

## Tasks & Acceptance

**Execution:**

- [ ] `crates/application/src/services/workbench.rs` — 다섯 판정을 `MaterialRefs`의 `pub(crate)` 메서드[P]로 두고 S-05 wire 조립이 그것을 호출하게 한다(이미 메서드면 재사용, inline이면 추출; S-05 출력 바이트 불변): `scope_revoked()`(11.4), `registrant_access_lost()`(등록자가 보고자인 열린 상실), `can_import_again()`(11.2 조건), `pending_upstream()`(11.6), `reviewed_unavailable()`(11.8). 공유 중 개정 거절 inline 판정을 `pub(crate) fn material_actively_shared(snapshot, material_id) -> bool`[P]로 추출해 기존 개정 거절·11.6 채택·K-N 문장 변형이 함께 쓴다.
- [ ] `crates/application/src/services/attention/items/connector.rs`[P](새, `items.rs`의 `pub(super) mod connector;`), `items/tags.rs` — `connector_items(read: &TopicRead, fold: &Fold, allowed: &BTreeSet<Uuid>) -> Result<Vec<Draft>, AttentionError>`[P]: 후보 자료마다 Always의 받는 사람·우선순위로 최대 하나, key revision·since를 s0 이벤트 스캔으로(이벤트를 못 찾으면 `Storage`; 지어내지 않음), 링크 `link("Open the material (S-05)", format!("material-{id}"))`. 다섯 kind tag 상수를 레지스트리 `ALL`에 추가(충돌 테스트 자동 포함).
- [ ] `crates/application/src/services/attention/mod.rs` — `read_topic_once`에서 `scope_objection_items` 뒤, `ClientRelay` 블록 앞에 s0에 connector 등록이 있을 때만 `connector_items` 호출(이미 계산된 `fold`·`allowed` 재사용). 새 읽기 없음.
- [ ] `crates/web/src/attention.rs` — `ATTENTION_KINDS` doc 주석에 "connector 관찰·채택·상실·회복·미확인(`Material`)과 범위 허용·철회(`Topic`)"를 적고, 단위 테스트 `connector_changes_refresh_the_list`(Material·Topic 포함, Share 미포함 단언 유지). 목록 값 무변경.
- [ ] `crates/application/tests/connector_attention.rs`[P](새) — stub connector와 실제 서비스로 I/O 표 전 행. 받는 사람 행렬(등록자 O, 공유받은 R, 무관 C, 비구성원, 제거된 구성원): C·비구성원의 `read_reflected` 결과가 등록자 전용 자료 등록·관찰·미확인 전후로 `read_at_micros` 외 동일(존재 oracle 없음). 우선순위 전 조합과 하위 key·읽음 보존, 패리티(같은 viewer의 `TopicWorkbenchService::read` S-05 DTO의 `scope_revoked`/`access_losses`/`can_import_again`/`newer`/`git_versions.reviewed_unavailable`와 항목 집합 일치), 손상 자료 → `Storage`, 공유받은 사람에 K-N·K-R·K-U 없음, 설정 `announce`·하루 요약, 시계 +400일 key·문구 불변, 응답 JSON에 `topic_id`·anchor 안 material id 외 UUID·제목·URL·표지·`describe()` 문장·handle 없음, 사안당 snapshot 1 + 재확인 1 계수(`testkit::inspection` 선례).
- [ ] `crates/application/tests/notifications.rs` — 관찰·회복·범위 철회·미확인 등록 이벤트의 live·replay 결정이 기존 규칙 그대로(C에게 관찰·미확인 `None`, 범위 철회 `Topic`) 행이 없으면 추가(코드 무변경 확인).
- [ ] `crates/application/src/testkit/conformance/persistence/connector_attention.rs`[P](새, `persistence.rs` `artifact_attention` 뒤 등록) — memory·PG·Turso: 등록 → 관찰(K-N) → 공유 → 상실(K-L 두 사람) → 회복 → 미확인 등록(K-U) → 범위 철회(K-S, K-U 숨김) → 재허용, 단계마다 viewer별 (kind tag, 문구, key hex) transcript가 세 backend에서 같고 읽기가 이벤트·receipt를 쓰지 않음.
- [ ] `crates/server/tests/connector_attention_access.rs`[P](새) — 두 주체 이상 `with_request_principal`: 항목 JSON 정확한 key set(기존 `AttentionItemWire` 그대로), C의 응답에 O 항목 key·문구 없음, scope 비구성원·없는 사안 같은 `not found`, 공유 중지·제거 뒤 R 항목 없음, R의 key로 C가 `mark_attention_read` → `not found`·이벤트 0. `crates/server/src/sse/tests.rs`: connector 관찰 commit에 C·비구성원 프레임 0(양성 sentinel 동반). 이어서 `ideapot-server` 모든 test target.
- [ ] `e2e/connector-attention.spec.ts`[P](새, `e2e/playwright.config.ts` `existing` 등록), `e2e/support.ts`(문구 함수만: `connectorReason(kind, who, n)` 등) — **정확히 3 tests**(Design Notes 시나리오).
- [ ] `README.md`(attention 절 안 삽입·e2e 수치 줄만), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(추가만) — README: 다섯 항목·받는 사람·우선순위·끝남·설정 적용·외부 통지 없음·실패 시도와 `boundary_changed`는 항목이 아님, e2e 수치 **72 spec files / 71 baseline / stack당 203 tests**. deferred-work: 일시 실패·경계 전환 attention(기록 사실이 생기면), 수동 상실 보고의 connector 항목, 새 공유 직후 받은 사람 목록 즉시 갱신(`Share` 구독), 연결 설정 삭제 감지 항목.

**Acceptance Criteria:**

- Given 원본 변경 뒤 등록자의 새로고침, when 구성원들이 S-01/S-02 attention을 읽으면, then 등록자에게만 `A newer version …` 항목과 S-05 링크가 보이고, 다른 구성원·비구성원의 목록·응답·DOM·SSE는 등록자 전용 자료가 없을 때와 같으며, 채택·되돌아감 뒤 항목이 사라진다.
- Given 공유된 connector 자료의 접근 상실 또는 범위 철회, when 등록자와 공유받은 구성원이 읽으면, then 둘 다 각자의 문장으로 항목을 보고, 회복·같은 범위 재허용·공유 중지 뒤 사라지며, 무관한 구성원에게는 없다.
- Given 같은 ledger, when S-05와 attention을 읽으면, then 항목 존재는 S-05 상태와 일치하고 어떤 읽기도 이벤트·본문·receipt를 쓰지 않는다. memory·PG·Turso에서 같은 transcript이고 새 golden·이벤트·migration·`ChangeKind`는 0이다.

## Implementation Notes

## Plan Change Log

### Re-plan 2026-12-15 (baseline 0199e81, after 11.1-11.9)

The checkpoint is resolved by adopting the recommended option for every open point (standing instruction: build the chain autonomously). A scout found no blocker needing a user-only fact or a real account. Teams (11.10) is dropped: every Teams row, dependency and variant of this draft is removed. Anchors in the draft are stale; the implementer re-locates symbols by name. The text above stays authoritative except for these amendments:

- **Ticket interpretation recorded.** The ticket text tells 'currently authorized viewers' about a newer version and mentions unconfirmed refresh results. This entry narrows them as the draft does: a newer version, a reviewed-version loss and an unconfirmed material are shown only to the registrant (the only person who can act, and the registrant-only data of 11.6/11.8), loss and scope revoke to the registrant and the members the copy is currently shared with; failed or eventless refresh attempts and the Slack `boundary_changed` outcome record no durable fact and therefore create no item.
- **Fold facts and names today.** Items are derived from the one snapshot the attention read already folds: `pending_upstream`, `known_reviewed`, the registrant's open `access_losses`, `access_restorations`, `unconfirmed`, `scope_revoked()` (11.4), in `services/workbench.rs` (`MaterialRefs`). The Git DTO is `GitMaterialWire.reviewed_at_source` (`Reachable`/`Unavailable`); the draft's `GitVersionsWire`/`OnTrackedBranch` names are stale. Extract the S-05 predicates (`can_import_again`, which are inline today) into reusable `MaterialRefs` methods so an item exists exactly when S-05 draws the state for that viewer. `scope_revoked()` folds a missing grant AND a contradictory scope stream into one boolean: expose enough validity to tell them apart; a contradictory stream yields the existing `Storage`/unavailable result, never a normal revoked item and never a leak of a hidden material.
- **Transition keys.** Item keys derive from the transition event (and grant identity for scope), not from the latest observation: the reviewed-version-unavailable key keeps the start of the current unavailable interval across later observations; the newer-version key follows the pending observation's event; keys are stable across reads and change only on a real new transition. Fold structs lack event ids today: add what is needed to `MaterialRefs` without changing persisted data.
- **Delivery.** Items are derived on read, never persisted; the existing `ChangesAffectingMe` category and 4.7 delivery settings apply; live updates use the existing `Topic` and `Material` kinds (no new `ChangeKind`, no `Share` subscription); no new `DomainEvent` and therefore no recovery effect (a regression test confirms `effects_of` is unchanged for the facts used). Ordering follows the real sort (`redo` before importance/since/key); one connector item per material with priority scope revoke > access loss > unconfirmed > newer version > reviewed version unavailable; the existing C2 cited-claim item is independent.
- **Surfaces and links.** S-09 filters to links reaching impact, so an evidence-only connector item will not appear there; S-03 is the assistance panel; the items appear in the existing home and topic attention lists. The link target is the S-05 material anchor produced by `record_anchor` (not a raw `material-{uuid}`): `topic_links.rs` gets a material anchor translation (it only translates claim and expert anchors today) with a real-navigation test from home and topic.
- **Wording.** Server-built attention sentences stay English per the existing deferred-work decision for attention prose: fixed sentences and version numbers only; no title, location, provider, marker, reason or UUID in an item; Korean catalog entries only for client-built labels, if any are added (`Msg` next free 2518).
- **Numbers.** Start from 106 spec files / 103 baseline / 353 tests per stack after 11.9; this entry adds 1 / 1 / 3: 107 / 104 / 356.
- **Batches (each gated before the next, one commit):** (1) fact and privacy gate plus delivery: `workbench.rs` predicates/fold facts, `attention/items/connector.rs` (new) and `items.rs`/`tags.rs`/`mod.rs`, priority/keys/viewer filtering, application tests, persistence conformance scenario `connector_attention`, server attention-access and SSE tests; (2) navigation and end-to-end: `topic_links.rs` material anchor translation and tests, web attention tests, `e2e/connector-attention.spec.ts` (3 tests over fake Web, Git and Slack), support helpers, README and deferred-work.

## Review Triage Log

Lens1111Authority (privacy, authority, derivation) and Lens1111Surfaces (navigation, e2e, docs): 12 findings, 11 accepted and patched in one round, 1 declined.

| # | Finding | Decision |
|---|---|---|
| A1 P1 | A recipient's item could survive a share stop between the two attention reads | Patched: a share-dependent item forces a retry when the authorization position moved; the recipient gets no item after the share ended |
| A2 P1 | A malformed connector audience (`TopicMembers`) made one unshared registration fail an unrelated member's whole read | Patched: visibility of a connector material comes from the registrant or a current share by that registrant, never from the stored audience; corruption is reported only to those who may see the material |
| A3 P2 | A recipient's loss item carried the version number | Patched: a recipient-worded impact sentence without the number |
| A4, A5 P2 | Per-item rescans of share states and the revocation history | Patched: shares folded once per read, latest revocation indexed per scope, timestamps kept beside event ids |
| A6 P2 | The SSE routing test used a malformed Web-plus-Git history | Patched: a valid Git registration |
| S1 P2 | A contradictory scope stream gave Storage in attention but a normal revoked record in S-05 | Resolved by matching the established 11.4 contract: a contradictory stream marks materials scope-revoked on both surfaces (fail closed, reads keep working); only malformed provenance is `Storage`; the earlier proposal to make S-05 fail was reverted because it broke the 11.4 reads |
| S2 P2 | The e2e privacy fence opened its probes after the private action | Patched: probes before the action, fence cursor required, complete key sets and frame kinds compared |
| S3 P3 | The Git test never shared the copy | Patched: shared with the recipient, unshared bystander as control, stop sharing before adoption |
| S4 P3 | No browser test for revoke and regrant | Patched |
| S6 P3 | Earlier deferred entries still read as pending | Patched: an append-only resolution note |
| S5 P3 | Two material links with the same 12-hex tail open the same record | Declined: the 12-hex tail is the repository-wide record anchor design shared by every record kind |
| e2e | The share helper expected the first reflected cursor while live updates caused later reads | Patched in this spec's share step only |

## Auto Run Result

**Built (two gated batches plus one review patch round, one commit).**
- **Derivation and delivery:** reusable S-05 predicates and transition ids in the workbench fold, five derived connector attention items (scope revoked, access lost, unconfirmed, newer version, Git reviewed version unavailable) with priority, transition-based keys, registrant-only and recipient rules, recheck of share authority, no new event, kind or storage, `connector_attention` persistence conformance, server access and SSE tests.
- **Navigation and end-to-end:** the material anchor translation in the topic links (home and topic lists land on the S-05 record), attention list documentation and tests, `connector-attention.spec.ts` (3 tests over the fake Web, Git and Slack hosts), README and deferred work; inventory 107 spec files, 104 baseline, 356 tests per stack.

**Verification (after the last edit):** `cargo fmt --check`; workspace clippy (pg, turso, test-kit) and wasm clippy; every test target with `--no-fail-fast`; Turso and PG persistence conformance; `cargo xtask experience-check` and `verify`; e2e typecheck and helper check; focused and full e2e on both stacks (see the commit).

**Not covered / residual.** Failed or eventless attempts, Slack boundary changes, manual loss reports by other members and connection removal create no item; recipients created by a new share see items at the next change (no `Share` subscription); two material anchors with the same 12-hex tail would share a link target; items are in-product only (no external notification).


## Design Notes

**왜 파생 읽기이고 새 이벤트·`ChangeKind`가 아닌가.** 항목을 만드는 사실(관찰, 상실, 회복, 철회, 미확인 등록)은 11.2–11.8이 이미 ledger에 남기고, 그 사실마다 볼 권한이 있는 사람에게 기존 `material`/`topic` 알림이 간다. attention은 4.7 원칙대로 그 사실들의 파생이고, 알림 이벤트를 따로 두면 같은 사실의 두 번째 기록이자 AD-5 위반이다. 새 `ChangeKind`는 6.1 exhaustive 체크리스트(`NotificationDecision`, SSE 매핑, `knownKinds`, web 구독 전부)를 요구하면서 정보는 더하지 않는다. 그래서 exhaustive-match 체크리스트는 **해당 없음**이다(무변경 확인: `DomainEvent`, `event_wire`, `ledger_codec`, PG/Turso `topic_store`, `commit_memory`, `NotificationDecision`, SSE 매핑, `AttentionScreenWire` match; 컴파일러 강제 지점은 없다).

**왜 기록되지 않는 결과는 항목이 아닌가(티켓 "미확인 새로고침 결과"와의 차이).** 11.2·11.6은 실패한 가져오기·새로고침과 11.9 `boundary_changed`를 의도적으로 저장하지 않는다(같은 관찰 반복 기록 금지, 재생성 불가 파생물 금지). 그 결과는 요청한 등록자의 화면에만 일시로 보인다. attention이 이를 다루려면 시도 이력을 저장해야 하므로 하지 않는다. 티켓의 "미확인"은 기록된 미확인 자료(K-U)로 다룬다.

**왜 최신 버전은 등록자에게만인가.** 11.6은 관찰 표지·본문·시각을 등록자 읽기에만 두고 관찰 알림도 등록자에게만 보낸다. 채택은 등록자만 할 수 있고, 공유받은 사람은 공유 당시 사본만 본다(11.5 기본안 3). 4.7의 "행동 가능할 때만" 규칙과 11.6 비노출이 같은 결론이다.

**고정 문구**(`{n}` = 현재 버전 번호; 링크는 모두 `Open the material (S-05)` → screen `topic`, anchor `material-{material_id}`):

- K-N Reason: `A newer version of a material you imported was found at its source. The topic still uses version {n}.` / Git 소실 동반 시 끝에 ` The reviewed commit is no longer on the tracked branch.`; Impact: `Nothing changes until you adopt it: your claims that cite this material still rely on version {n}.`; Needed action: `Compare the newer version with the one in use, then adopt it if it should replace it.` / 공유 중: `This material is shared. To adopt the newer version, stop sharing it first, then compare and adopt.`
- K-R Reason: `The reviewed version of a material you imported is no longer on its tracked branch at the source.`; Impact: `The topic keeps using the stored copy of version {n}, but it can no longer be checked against the source.`; Needed action: `Refresh from the source later, or keep relying on the stored copy.`
- K-L Reason: 등록자 `The source of a material you imported no longer gives access to it.` / 공유받은 사람 `The source of a material shared with you no longer gives access to it.`; Impact: `Version {n} stays stored, but it is unavailable as evidence until access is restored.`; Needed action: 등록자 `Refresh from the source when access may be back. If the document was removed at its source, withdraw the material.` / 공유받은 사람 `Do not rely on it as current evidence until access is restored.`
- K-S Reason: 등록자 `The connector scope of a material you imported was revoked.` / 공유받은 사람 `The connector scope of a material shared with you was revoked.`; Impact: `Its recorded versions stay, but it cannot be imported again, refreshed, or cited as new evidence.`; Needed action: 등록자 `Ask a sharing administrator to allow the scope again if you still need this material.` / 공유받은 사람 `Rely only on its recorded versions; it cannot be cited as new evidence.`
- K-U Reason: `A material you imported was recorded as unconfirmed because its source could not be fetched.`; Impact: `It cannot be cited as evidence or used as input until an import succeeds.`; Needed action: `Use Import again on the material when the source may be reachable.`

**e2e 시나리오(정확히 3 tests, 계정 O=`tracer_owner` 등록자, R=`tracer_observer`, C=`tracer_consultant`, 테스트마다 고유 사안·고유 가짜 문서 경로, 등록 전 `grantScope`).** 기대 문구는 `support.ts` 문구 함수로 만들고 존재 단언은 동작 전에 시작한 `attentionRead`로 한다. (1) O가 문서 등록 → R·C 목록 기록 → `fakeDocument`로 변경 → O `refreshOnline` → O에 K-N 정확 문구·`category: "changes_affecting_me"`·링크 `{"Open the material (S-05)", "material-{id}", "topic"}`, 링크 클릭 → S-05 article이 viewport; R·C는 양성 fence(O가 Topic members Markdown 자료 등록 → 둘의 목록 재조회 도착) 뒤 항목 key 집합 불변, `noLeaks`(제목·주소·ETag), `kinds`에 새 종류 없음(`knownKinds`); O `adoptNewer` → K-N 사라짐. (2) O 등록 → R에게 `shareMaterialWith` → 문서 403 → O Refresh → O·R 각자 K-L 문장, C 없음(fence) → 문서 200 → O Refresh → 둘 다 사라짐. (3) O가 문서 A 등록·R에게 공유, 문서 B는 503으로 `Register as unconfirmed` → O에 B의 K-U, R 없음 → `revokeScope` → A: O·R K-S, B: O K-S뿐(K-U 없음) → 같은 범위 `grantScope` → K-S 사라지고 B의 K-U가 처음 key로 돌아옴 → B 문서 200 → `importAgain` → 사라짐.

**남는 위험.** 새 공유 직후 받은 사람의 열린 화면은 `Share`를 구독하지 않아(4.7 비용 결정 유지) 다음 `Material`/`Topic` 알림이나 다시 열 때 항목을 받는다; 공유 중지는 기존 `access_recheck`가 즉시 지운다. K-L은 등록자의 다음 새로고침 전까지 남는다(자동 재확인 없음, D3).

## Verification

구현 후 메인 검증자가 `local://impl-rules.md` 환경·직렬 cargo 규칙으로 실행한다.

**Commands:**

- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo test -p ideapot-application --lib --test connector_attention --test attention --test artifact_attention --test client_relay_attention --test notifications --test connector_refresh --test connector_scope --test connector_failures --test connector_sharing --test connector_git_versions --test persistence_conformance` -- expected: 통과(kind tag 충돌 테스트 포함)
- `cargo test -p ideapot-server --features test-kit --test connector_attention_access --test attention_access --test artifact_attention_access --lib sse::tests`, 이어서 `ideapot-server` 모든 target, `cargo test -p ideapot-web --features server --lib` -- expected: 통과
- PG·Turso persistence conformance(impl-rules 명령) -- expected: `connector_attention` 포함 통과
- `cargo fmt --check`, workspace clippy `-D warnings`(pg,turso), wasm web clippy -- expected: exit 0, 새 `#[allow(clippy::...)]` 0
- PG·Turso compose e2e(게이트 override 그대로): `connector-attention`, `attention-list`, `artifact-attention`, `client-relay-attention`, `connector-refresh`, `connector-scope`, `connector-sharing`, `connector-failures`, `topic-workbench`, `live-updates` 뒤 전체 -- expected: 72 spec / 71 existing / stack당 203 tests
- `git diff --stat -- crates/domain/tests/golden/` -- expected: 이 엔트리 변경 없음

**Manual checks (if no CLI):**

- `connector_items`에 `ClockPort`·content port·`ConnectorsConfig`가 없고, S-05 wire와 attention이 같은 `MaterialRefs` 판정 메서드를 호출하는가. `git diff README.md`가 attention 절 삽입과 수치 줄뿐이고 사용자 OTel hunk가 그대로인가.

## USER-DECISION DEFAULTS

1. 다섯 항목(범위 철회, 접근 상실, 미확인, 최신 버전, Git 검토 버전 소실)을 기존 4.7 attention 안의 파생 항목으로 두고 새 이벤트·golden·migration·`ChangeKind`·`NotificationDecision`은 두지 않는다. 대안: connector 전용 알림 종류.
2. 모두 `ChangesAffectingMe`(Normal)로 4.7 "Changes that affect you" 즉시/하루 요약 설정을 따른다. 대안: 범위 철회를 `DissentAndPremises`(High, 항상 즉시).
3. 최신 버전·검토 버전 소실·미확인은 등록자에게만(행동할 수 있는 유일한 사람, 11.6 비노출). 접근 상실·범위 철회는 등록자와 현재 공유받은 구성원에게 각자의 문장으로 보인다. 대안: 등록자에게만.
4. 접근 상실 항목은 새로고침이 기록한 등록자 보고 상실만 다루고, 다른 구성원의 수동 상실 보고는 기존 C2(인용 주장)에 맡긴다.
5. 자료당 항목 하나, 우선순위 범위 철회 > 접근 상실 > 미확인 > 최신 버전 > 검토 버전 소실; 최신 버전과 소실이 함께면 한 항목에 두 문장. 기존 인용 주장 C2 항목은 별도로 남는다.
6. 실패한 새로고침·가져오기와 Slack/Teams `boundary_changed`는 기록되는 사실이 없으므로 항목을 만들지 않는다(요청자 화면에만). 대안: 경계 변경을 11.6 관찰 사실로 확장한 뒤 항목화(deferred-work).
7. 항목 문장은 고정 문장과 버전 번호만 담고 제목·원본 위치·제공자·버전 표지·실패 사유·UUID는 S-05 링크 대상이 자기 인가로 보인다. 링크는 기존 S-05 anchor `material-{id}` 하나다.
8. live 갱신은 기존 `Material`·`Topic` 구독으로 하고 `Share`는 구독하지 않는다(4.7 비용 결정 유지; 새 공유 뒤 받은 사람 항목은 다음 갱신 때). 외부 통지는 없다(D6).
9. 연결 설정에서 연결이 사라져도 미확인 항목은 남는다(attention은 설정을 읽지 않고, `Import again`이 11.2 문장으로 알린다).
10. 신규 browser spec 1개·3 tests. 선행 계획의 목표 수치 사슬(11.1 실제 62/61/170 → 11.2 63/62/173 → 11.3 64/63/176 → 11.4 65/64/179 → 11.5 66/65/183 → 11.6 67/66/186 → 11.7 68/67/190 → 11.8 69/68/193 → 11.9 70/69/197 → 11.10 71/70/200)에서 **72 spec files / 71 existing / backend stack당 203 tests**를 목표로 하며, 11.10 실제 수치가 다르면 +1 / +1 / +3을 따른다.
