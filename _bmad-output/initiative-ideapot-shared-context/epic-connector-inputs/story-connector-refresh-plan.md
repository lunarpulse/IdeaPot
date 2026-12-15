---
title: '새로고침과 원본 변경·철회·접근 상실의 에픽 3 원인 연결'
type: 'feature'
ticket: '6'
created: '2026-11-11'
status: done
baseline_revision: 'ba6e141'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/ux-ideapot-shared-context/EXPERIENCE.md'
warnings: ['oversized']
deferred: []
---

표기: Code Map에서 "확인"으로 적은 경로·심볼은 HEAD `5cc1b11`과 11.1 진행 중 working tree에서 직접 읽은 실제 코드다. **선행 계획 이름**은 11.1(`story-connector-online-tracer-plan.md`), 11.2(`story-connector-failures-plan.md`), 11.3(`story-connector-credentials-plan.md`), 그리고 아직 계획 중인 11.4(사안별 connector 범위)·11.5(공유·파생 경계)가 정의한다. 11.1 이름 중 `ConnectorSource`, `ConnectorIssue`(8종), `ConnectorVersion`, `OnlineFormat`, `connection_id_is_valid`, `MaterialRegistered.connector`, `connector_is_consistent`, `SourceError::{ConnectorRevision, InvalidConnectorSource}`, `version_is_unconfirmed(attachment, offline, connector)`은 working tree `crates/domain/src/source.rs`에서 확인했다. 그 밖의 11.1–11.5 이름(`services/connector.rs`, `ConnectorFetchPort`, `WebFetchOutcome`, `check_address`, `ConnectorAdmission`, `ConnectorIssue::{ConnectionNotConfigured, CredentialsMissing}`, `MaterialRevised.connector`, `MaterialState.connector`, 11.2가 `workbench.rs`에서 뽑아낼 자료 개정 반응 공용 helper, `import_online_material_again`, `OnlineMaterialWire`, `OnlineMaterialCommands`, e2e helper `fakeDocument`·`fakeRemove`·`fakeHits`·`onlinePreview`·`onlineRegister`·`importAgain`, 11.4의 범위 판정과 철회 문장)은 **선행 계획 전용**이다. 이 문서가 새로 제안하는 타입·이벤트·함수·필드·DTO·server fn·문구·spec(`MaterialUpstreamChanged`, `MaterialAccessRestored`, `MaterialRevised.source_revision`, `refresh_online_material`, `adopt_online_material_version`, `connector-refresh.spec.ts` 등)도 모두 **계획 전용**이다. 착수 시 11.1–11.5의 실제 구현을 다시 읽고 이름이 다르면 실제 이름을 따르되 아래 `<intent-contract>`의 행동·보안 계약을 보존하고 차이를 Implementation Notes에 적는다. 결정 D3·D4·D5·D6은 사용자가 2026-11-11 권장안으로 승인했다.

<intent-contract>

## Intent

**Problem:** 11.1–11.5가 끝나면 connector 자료는 등록 시점 사본으로 고정된다. 원본이 바뀌거나 접근이 막히거나 삭제돼도 제품은 알 길이 없고, 알게 되더라도 그것을 에픽 3의 원인 기록(`MaterialRevised`·`MaterialWithdrawn`·`MaterialAccessLost`, `ChangeCauseKind`, 3.9 비공개 파생물 영향, 3.10 AI stale, 5.8 재논의)으로 이을 경로가 없다. 원본 변경을 바로 개정으로 쓰면 잦은 웹 변경이 판단을 대량 무효화하고(D6 B 기각), 접근 상실은 기존 모델에서 닫을 수 없다(`MaterialState.access_lost_by`는 보고자별로 더해지기만 함).

**Approach:** 등록자가 S-05에서 실행하는 `Refresh from source`가 11.1–11.4의 판정·예산·자격 증명 경로로 원본을 한 번 가져와 정규화 본문 SHA-256으로 현재(채택) 버전과 비교한다. 결과는 네 가지로만 기록된다. (1) 변경은 material stream의 새 관찰 사실 `MaterialUpstreamChanged`로만 남고 사안 맥락은 그대로다. 같은 관찰이 반복되면 기록하지 않는다. (2) 등록자가 그 관찰을 `Adopt this version`으로 채택하면 기존 `MaterialRevised`와 기존 반응 경로를 탄다. (3) 거부·없음(403/401·404/410)은 기존 `MaterialAccessLost`에 제품 고정 사유 문장을 붙여 기록한다. (4) 이후 성공하면 새 `MaterialAccessRestored`가 그 등록자의 접근 상실을 닫는다. 원본 삭제는 등록자가 기존 `Withdraw`로 확인할 때만 `MaterialWithdrawn`이 된다. 일시 실패는 아무것도 바꾸지 않는다.

## Boundaries & Constraints

**Always:**

- **누가 하나.** 새로고침과 채택은 그 자료의 등록자만 할 수 있다. connector 자료는 항상 `MaterialAudience::Registrant`이고(11.1 검증기), 자료를 볼 수 있지만 등록자가 아닌 사람은 `Only the member who registered this material can refresh it.`(채택도 같은 틀: `… can adopt a newer version.`)을 받는다. 보이지 않거나 없는 자료는 구별 없이 11.2의 `The material is not available. Reload the workbench.`이다. 행위자는 요청한 구성원이다(AD-8, D3). 예약·백그라운드 새로고침은 없다.
- **비교 규칙(D6).** 비교 기준은 현재 버전 connector 출처의 `body_sha256`(정규화 본문의 SHA-256)이다. 버전 표지(ETag 원문 또는 `sha256:<hex>`)는 기록하고 보여 주지만 같음 판정에는 쓰지 않는다. 그래서 본문이 같으면 ETag나 형식이 바뀌어도 변경이 아니다. domain `MaterialState`는 `known_upstream`(가장 최근에 기록된 원본 상태의 digest: 등록·채택·Import again 개정·관찰 중 가장 나중 것)과 `pending_upstream`(현재 버전 뒤의 가장 최근 관찰로, digest가 현재 버전과 다를 때만 존재)을 가진다. 성공한 가져오기는 digest ≠ `known_upstream`일 때만 `MaterialUpstreamChanged`를 만든다. 그러므로 같은 관찰은 몇 번 반복해도 이벤트가 0이다. 원본이 현재 버전 내용으로 되돌아가면 그 사실도 관찰로 기록되며(digest = 현재), 그러면 `pending_upstream`이 사라진다.
- **관찰이 바꾸지 않는 것.** `MaterialUpstreamChanged`는 `ChangeCause`가 아니다. 그래서 `TopicContextAdvanced`, 정렬 무효화, 재논의, AI stale, 근거 변경 표시, 재사용·전달 비교의 "변경"을 만들지 않는다. 사안 버전, 정렬, 주장 재검토, 근거 후보, AI 맥락 판정은 채택 전까지 바이트 그대로다. 관찰 본문은 `pending_upstream`로만 보이고 현재 본문(`MaterialRefs.body`)을 바꾸지 않는다.
- **채택 = 기존 개정.** `MaterialRevised`(version+1, 관찰 본문의 새 `ContentRef` 사본, 고정 reason `Adopted the newer version found at the source.`, 관찰의 `ConnectorSource`, 관찰의 버전 표지 → 새 선택 필드 `source_revision`)는 11.2가 추출한 자료 개정 반응 공용 helper로 commit한다. 이 helper는 기존 `ReviseMaterial`과 같은 helper이며 복사하지 않는다. 그래서 반응은 그 자료의 audience 규칙을 그대로 따른다. Registrant 자료(모든 connector 자료)는 사안 맥락을 전진시키지 않고(`workbench.rs` 반응 필터), 등록자의 인용 주장에 3.9 표시(`Cited material revised: v1 → v2 (your Only-me material) — review needed`)가 붙고, 3.10 `ai_impact`가 그 자료를 인용한 등록자의 AI 파생물을 stale로 표시하며, 기존 topic guard 규칙이 적용된다. S-04 공유가 활성인 자료에는 기존 개정 규칙 `Stop sharing this material before revising it`을 그대로 적용한다. 11.5 계획자에게 이 규칙을 통지했다. 채택은 원본을 다시 가져오지 않으므로 admission·자격 증명 읽기·외부 요청이 0이다.
- **접근 상실·회복의 닫는 규칙.** 새로고침 결과가 `AccessDenied` 또는 `NotFound`이면 새로고침한 사람 = 등록자를 보고자로 하는 기존 `MaterialAccessLost`를 기록한다. 판정은 11.3 회전 재시도가 끝난 뒤의 최종 결과로 한다. 사유는 고정 문장 `The source denied access or no longer has this document.`의 version 1 `ContentRef`이며, 401·403·404·410을 구별하지 않는다(D6). 기록은 기존 `decide_report_access_lost`와 helper의 `MaterialAccessLost` 반응을 거친다. 등록자가 이미 보고자 집합에 있으면(`AccessLossAlreadyRecorded`) 이벤트 0, 결과는 `still_unavailable`이다. 성공한 가져오기에서 등록자가 보고자 집합에 있으면 `MaterialAccessRestored { restored_by }`를 기록한다. **닫는 규칙: 회복은 `restored_by`와 같은 보고자의 열린 상실 하나만 닫는다**(`access_lost_by.remove`, fold의 열린 상실 목록에서 그 보고자 항목 제거). 다른 구성원의 수동 보고는 그대로 열려 있고 자료는 계속 unavailable이다. EXPERIENCE `source-record`에 따르면 접근 상실은 그 사람의 접근 한계다. 회복은 원인이 아니므로 사안 맥락·재검토·AI stale을 되돌리거나 새로 만들지 않는다. 상실 때 생긴 재검토 필요는 사람이 검토할 때까지 남는다. 닫힌 뒤 다시 실패하면 새 상실을 기록할 수 있다. 회복과 변경이 함께 관찰되면 한 batch에 `[MaterialAccessRestored, MaterialUpstreamChanged]` 순서로 넣는다.
- **철회는 등록자 확인.** `NotFound`로 상실이 기록된 자료의 S-05에 등록자에게만 `If the document was removed at its source, you can withdraw this material.`를 보이고, 등록자가 기존 `Withdraw` 폼(사유 필수)을 쓸 때만 `MaterialWithdrawn`이 된다. 자동 철회는 없다. 철회된 자료는 새로고침·채택을 기존 `Withdrawn` 문장으로 거절한다.
- **상태를 바꾸지 않는 결과.** `TimedOut`, `RateLimited`, `ProviderError`, `InvalidResponse`, `TooLarge`, `UnsupportedFormat`, 11.3의 `CredentialsMissing`(원본 관찰이 아님), 11.2의 `ConnectionNotConfigured`(fetch 0), 11.2 admission 거절, 11.1 정책 재판정 거절, 11.4 범위 밖·철회 거절은 이벤트·content·receipt가 0이고, 응답만 보낸다(`Could not refresh: {describe}. Nothing was changed.` 또는 각 엔트리의 거절 문장). 채택된 버전·본문·`pending_upstream`·상실 집합이 그대로다.
- **명령 순서(인가가 replay보다 먼저, `topic_command.rs` 규약).** 새로고침: `person`(`Only a person can refresh online material.`) → 원문 검증(`deny_unknown_fields`, `expected_version ≥ 1`) → 요청 digest(Design Notes)와 `topic_command_key(principal, "RefreshOnlineMaterial", topic, command_id)` → `member_snapshot`(비구성원·없는 사안은 같은 `not found`) → `lookup_idempotent` replay(fetch 0) → 자료 가시성·등록자·철회·connector 자료 여부(아니면 `This material has no online source to refresh.`) → 현재 버전이 미확인이면 `This material's current version is unconfirmed. Use Import again.` → `expected_version` 불일치 `Conflict` → 저장된 `original_location` 읽기(없으면 `Unavailable`) → `ConnectionNotConfigured` → 11.1 정책 재판정 → 11.4 범위 판정 → 11.2 admission → 11.3 자격 증명 → fetch → 정규화·digest(11.1 함수) → domain 판정 → 원자 commit. 채택: `person`(`Only a person can adopt a newer version.`) → 원문 검증(`sha256` 64자리 소문자 hex) → digest와 key `"AdoptOnlineMaterialVersion"` → `member_snapshot` → replay → 가시성·등록자·철회 → 활성 공유 → 11.4 범위(철회됐으면 11.4 문장) → 등록자의 열린 상실(`The source is unavailable to you. Refresh it before adopting a newer version.`) → `pending_upstream` 없음(`There is no newer version to adopt.`) → 요청 sha ≠ 최신 관찰 sha(`A newer version was found since you reviewed it. Review it before adopting.`) → `expected_version` 불일치 `Conflict` → 관찰 본문·표지 읽기(없으면 `Unavailable`) → `decide_revise_material` → helper commit. full snapshot은 요청당 한 번이다.
- **commit 모양과 경쟁.** 관찰·회복만 있는 commit은 expected `{topic: snapshot.access.facts.version, material: 현재 stream head}`이고 `topic_guard: None`이다(11.1 등록 선례: 가져오는 동안 구성원 제거·사안 변경은 `Conflict`, 쓰기 0). 관찰의 content write는 2개(본문, 표지)이며 provider `ContentRef`는 등록 것을 다시 쓴다. 상실·채택은 helper가 정하는 expected·guard(기존 규칙: Registrant 개정과 비개정 원인은 topic guard)를 쓰고 content write는 각각 1개(사유)와 3개(본문 사본·reason·표지)다. 같은 자료에 대한 새로고침·채택·철회·Import again이 겹치면 material stream expected version으로 하나만 성공하고 나머지는 `Conflict`다. 같은 구성원의 동시 새로고침은 11.2 admission이 먼저 거절한다. 이벤트가 있는 결과만 receipt를 남긴다. 이벤트가 없는 결과는 receipt가 없으므로 같은 `command_id`로 다시 보내면 새 시도가 된다(11.2 선례). 상태는 dedupe 덕분에 변하지 않는다.
- **새 이벤트 checklist(6.1, 두 변형).** domain `DomainEvent`·canonical·golden; `access.rs`의 `notification_topic`·알림 판정; `persistence.rs` topic 귀속; `event_wire`(kind 이름·to_value); `ledger_codec` 재구성(11.2의 `try_from` 검증 포함); PG/Turso `topic_store`; `testkit/commit_memory.rs`(`_ =>` fallback 포함); `legacy_identity.rs`; 아래 Design Notes 표의 모든 소비자 arm; conformance; sse 테스트. 저장된 새 이벤트가 검증에 실패하면(관찰의 issue Some, sha 없음, kind·connection 불일치, `compared_version` 0, 회복자가 등록자가 아님 등) decode 때 실패하고, 사안 읽기는 `Unavailable`이다(건너뛰지 않음).
- **비노출.** 관찰 본문·표지·digest·최신 수집 시각은 등록자 읽기에만 있다. 공유받은 구성원에게는 열린 상실·회복 줄만 기존 `access_losses`처럼 보인다(handle만, UUID 없음). 제공자 오류 본문·헤더·URL·secret은 어디에도 저장·반환·로그하지 않는다(11.2·11.3 규약). 11.3 반향 방어로 secret이 든 본문·ETag는 `InvalidResponse`가 되고 아무것도 기록하지 않는다. 새 span 필드는 없다(`observe::command`만).
- **웹 명령.** 새로고침과 채택은 응답이 유실될 수 있는 명령이다. 11.1의 안정 컴포넌트(`OnlineMaterialCommands`, 자료 행 밖)가 `crate::command::use_controller`로 두 retained request를 소유한다. 채택 request의 `sha256`·`expected_version`은 클릭한 순간의 값이며, live 갱신·Reload가 바꾸거나 지우지 않는다(6.4 diff 기준선 교훈). 확정된 `Conflict`/`Invalid`만 identity를 초기화한다. 폼 밖에 `crate::command::Recovery`를 둔다.
- 기존 golden `.hex`(11.1–11.5 것 포함)의 바이트는 바꾸지 않는다. 새 golden은 정확히 세 개다: `material_upstream_changed_web`, `material_access_restored`, `material_revised_web_adopted`.

**Never:** 원본 변경의 자동 채택(D6 B), 새 `ChangeCauseKind`(D6 C), 관찰만으로 재검토·stale·사안 전진 만들기, 비등록자의 새로고침·채택, 예약·백그라운드·webhook 동기화(D3), 자동 철회, `CredentialsMissing`·일시 실패·정책·범위 거절을 접근 상실로 기록하기, 403과 404의 구별, 다른 보고자의 상실을 회복으로 닫기, 수동 상실 보고의 닫기 UI(deferred-work), 공유 중인 자료의 채택, 채택 때 원본 재가져오기, 실패 시도 이력 저장, 버전 간 diff 화면(11.8), attention 항목·새 `ChangeKind`·알림 묶음(11.11), Git·Slack·Teams 적용(11.8–11.10), 11.2 `Import again` 계약 변경(이 엔트리는 그 개정에 `source_revision`을 채우는 것만 바꾼다), `serde_json::Value`, 새 `#[allow(clippy::...)]`, 기존 golden 변경, `std::fs`·`std::time` 직접 사용, 사용자 WIP 파일(`crates/server/src/{main,otel}.rs`, `xtask/src/observe.rs`, `.env.example`, `docs/devcontainer-host-browser.md`)의 수정, 공유 WIP 파일(`README.md`·`Cargo.lock`·`docker-compose.yml`·`.gitignore`·`crates/server/Cargo.toml`)의 기존 줄 변경·재정렬. 이 엔트리는 `docker-compose.yml`·Dockerfile·`/tmp` override를 바꾸지 않는다.

## I/O & Edge-Case Matrix

| 상황 | 입력 / 상태 | 결과 | 오류 처리 |
|---|---|---|---|
| 최신 그대로 | 등록 v1(sha A), 원본 A | `up_to_date`, 이벤트 0, hit +1 | `The source has the version this topic uses. Nothing was changed.` |
| 변경 관찰 | 원본 B(ETag `"v2"`) | `MaterialUpstreamChanged`(compared 1, sha B), content 2, receipt 1; S-05 등록자에게 두 버전 표시; 사안 버전·정렬·주장 표시·근거 후보 불변 | 다른 구성원 응답·DOM·SSE에 없음 |
| 반복 관찰 | 원본 B 그대로 다시 | 이벤트 0, `still_newer` | `The newer version found earlier is still the latest. Nothing was changed.` |
| ETag만 바뀜 | 본문 A, ETag 변경 | 이벤트 0, `up_to_date` | — |
| 되돌아감 | 관찰 B 뒤 원본 A | 관찰(sha A) 1, `pending_upstream` 없음, `up_to_date` | — |
| 채택 | `Adopt this version`(sha B, expected 1) | `MaterialRevised` v2 + helper 반응; 등록자 인용 주장에 3.9 표시; 등록자 AI 파생물 stale; `Adopted as version 2.` | 공유 중 `Stop sharing this material before revising it`, 오래된 sha는 newer-found 문장, 관찰 없음은 no-newer 문장, 버전 불일치 `Conflict`; 모두 쓰기 0 |
| 거부·없음 | 403/401/404/410(11.3 재시도 뒤) | `MaterialAccessLost`(보고자 = 등록자, 고정 사유) 1; 자료 unavailable(근거·후보 제외) | `The source no longer gives access to this document. Access loss was recorded.` |
| 상실 지속 | 다시 404 | 이벤트 0 | `The source still gives no access. Nothing was changed.` |
| 회복 | 이후 200 sha A / sha C | `MaterialAccessRestored` 1 / `[Restored, UpstreamChanged]`; 등록자 상실 닫힘 | `Access to the source was restored.` (+ newer 문장) |
| 다른 보고자 | 공유받은 구성원의 수동 보고가 열린 상태에서 등록자 회복 | 등록자 것만 닫힘, 자료는 계속 unavailable | — |
| 원본 삭제 | 제어 API `DELETE` | 상실 기록 + 등록자 철회 안내; `Withdraw`로만 `MaterialWithdrawn` | 철회 뒤 새로고침·채택은 `Withdrawn` 문장 |
| 일시 실패 | 503·429·지연·크기 초과·`text/html`·`CredentialsMissing` | 이벤트·content·receipt 0, 상태 불변 | `Could not refresh: {describe}. Nothing was changed.` |
| 거절 | 연결이 설정에서 사라짐 / 정책 / 11.4 범위 철회 / admission | fetch 0, 쓰기 0 | 11.2·11.1·11.4·11.2 문장 |
| 미확인 현재 버전 | 11.2 미확인 자료 | fetch 0 | `This material's current version is unconfirmed. Use Import again.` |
| 권한 | 비인증·비구성원·없는 사안 / 보이지 않는 자료 / 비등록자 | `not found` / not-available 문장 / registrant 문장; fetch 0 | 제거된 구성원의 replay는 `not found` |
| 재시도 | 같은 key·같은 요청 / 다른 요청 | 인가 뒤 같은 결과, fetch 0 / `Conflict` | 이벤트 없는 결과는 receipt가 없어 새 시도 |
| 경합 | 가져오는 동안 채택·철회·구성원 제거 | `Conflict`, 쓰기 0 | — |
| 손상 저장 | 관찰에 issue, sha 없음, 다른 connection; 회복자 ≠ 등록자; 비connector 자료의 관찰 | decode 실패 → 사안 읽기 `Unavailable` | '없음'·성공으로 보이지 않음 |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs` — 확인: `MaterialState { material, version, body, attachment, withdrawn, access_lost_by: BTreeSet<Uuid> }`, `evolve`(AccessLost는 `insert`만 함), `MaterialRevised { schema_version, material_id, topic_id, version, body, reason, revised_by, attachment(skip_if_none) }` 수동 canonical, `decide_revise_material`, `MaterialWithdrawn`, `MaterialAccessLost { reported_by, reason }`, `decide_withdraw_material`(등록자만), `decide_report_access_lost`(`AccessLossAlreadyRecorded`), 11.1 `ConnectorSource`·`ConnectorIssue::describe`·`connector_is_consistent`·`connection_id_is_valid`.
- `crates/domain/src/cause.rs` — 확인: `ChangeCauseKind::{MaterialRevised, MaterialWithdrawn, MaterialAccessLost}`, `ChangeTarget::Material`, `valid_context_change`. 바꾸지 않는다.
- `crates/domain/src/lib.rs` — 확인: `DomainEvent` 변형 목록(203–206행 material 이벤트)과 canonical tag. `crates/domain/src/access.rs` — 확인: `notification_topic`(401행)과 알림 판정의 `MaterialRevised`(등록자 또는 TopicMembers), `MaterialWithdrawn`/`MaterialAccessLost`(`material_visible`) arm(606–647행). `crates/domain/src/{comment.rs, artifact/mod.rs, constitution/mod.rs, substrate/mod.rs}` — 확인: material 이벤트의 no-op arm.
- `crates/application/src/services/workbench.rs` — 확인: `MaterialVersionRefs`·`MaterialRefs::{unavailable, excluded, status}`(180–252행), fold의 material arm(362–416행), `WithdrawMaterial`/`ReportMaterialAccessLost` 경로(2433–2495행), `changed_material` → 반응 필터(audience TopicMembers만, 2853–2911행), reconsideration 연결(3040–3085행), topic guard 규칙(3136–3149행), 공유 중 개정 거절(2324–2337행), `private_material_revision`(3176행). 11.2가 이 반응 경로를 공용 helper로 추출한다.
- `crates/application/src/services/context_reason.rs` — 확인: `material_source`, `valid_cause`, `resolve`(material 원인 문장). `impact.rs` — 확인: S-09 그룹은 `TopicContextAdvanced` 원인에서만 생긴다(394–448행). `ai_impact.rs` — 확인: 인용 뒤 `MaterialWithdrawn`/`MaterialAccessLost` stale 사유(273–281행). `premise.rs` — 확인: TopicMembers 자료만 전제 반응(102행), `_ => None`.
- `crates/application/src/services/{context_assembler.rs(212–216행 visible_evidence_changes), reuse_candidates.rs(405–416·494–512행), delivery/compare.rs(525–546행), attention/items.rs(389–403행), anchoring.rs, round_opening.rs}`, `projections/{artifact,comment,comment_thread}.rs` — 확인: material 이벤트 분류 지점이며, 몇몇은 `_ =>` fallback을 쓴다.
- `crates/application/src/services/access.rs` — 확인: `material_visible`, `sharing_states`. `crates/application/src/services/topic_command.rs` — 확인: `length_prefixed`, `person`, `topic_command_key`, `member_snapshot`. `ports/persistence.rs` — 확인: topic 귀속 표(322–324행), `TopicSnapshotGuard::for_topic`.
- `crates/adapters/src/{event_wire.rs(63–65·120–122행), ledger_codec.rs(398–407행), pg/topic_store.rs(1281–1283행), turso/topic_store.rs(383–385행), legacy_identity.rs}`, `crates/application/src/testkit/commit_memory.rs`(730–732행) — 확인: 새 이벤트 checklist 지점.
- `crates/wire/src/workbench.rs` — 확인: `MaterialWire { source_revision, can_report_access_lost, withdrawal, access_losses: Vec<ChangeReasonWire>, .. }`, `ChangeReasonWire { reason, changed_by, changed_at_micros }`, `MaterialVersionWire`. `crates/wire/src/connector.rs` — 확인(11.1 진행 중): `OnlineMaterialPreviewWire`, `OnlineExpectationWire`.
- `crates/web/src/workbench.rs` — 확인: S-05 `Original location unavailable (reported by … on …): …`(651행), `Original version: {source_revision}`(715행), 주장의 `Cited material revised: v… → v… (your Only-me material) — review needed`(419행), `Not current: cited evidence changed…`(422행).
- `crates/domain/tests/workbench_golden.rs`, `crates/domain/tests/golden/` — 확인: 11.1 `workbench_material_registered_web{,_unconfirmed}`. `crates/application/src/testkit/conformance/persistence.rs` — 확인: 철회·상실 conformance 선례(3156–3176행). `crates/application/tests/{context_change.rs, premise_reactions.rs, reconsideration.rs, attention.rs, private ...}` — 확인: 상실·철회 반응 테스트 선례.
- `e2e/support.ts` — 확인: `expectTopicVersionOf`, `settledTopicText`, `noLeaks`, `probe`, `events`, `kinds`, `loseNextResponse`. `e2e/withdrawal.spec.ts`, `e2e/private-revision.spec.ts`, `e2e/ai-stale.spec.ts` — 확인: 회귀 대상.

## Tasks & Acceptance

**Execution:**

- [ ] `crates/domain/src/source.rs` — 새 `MaterialUpstreamChanged { schema_version: 1, material_id, topic_id, observed_by, compared_version: u64, body: ContentRef, source_revision: ContentRef, connector: ConnectorSource }`, `MaterialAccessRestored { schema_version: 1, material_id, topic_id, restored_by }`. 둘 다 수동 `CanonicalEncode`(필드 알파벳 순)와 serde이며, 11.2의 raw 미러 + `try_from` decode 검증을 받는다. `MaterialRevised.source_revision: Option<ContentRef>`(`#[serde(default, skip_serializing_if = "Option::is_none")]`, None이면 canonical 생략). `MaterialState`에 `known_upstream: Option<ContentDigest>`, `pending_upstream: Option<MaterialUpstreamChanged>`를 더하고, `evolve`는 Approach·Always 규칙대로 처리한다. AccessRestored는 `access_lost_by.remove`한다. 판정 함수: `decide_observe_upstream(state, ObserveUpstream) -> Result<Option<MaterialUpstreamChanged>, SourceError>`(등록자·connector 자료·미철회·현재 확인 버전·`compared_version == state.version`·같은 kind/connection/provider/boundary·issue None·sha·표지 필수; digest = `known_upstream`이면 `Ok(None)`). `decide_restore_access(state, RestoreMaterialAccess) -> Result<Option<..>, _>`(등록자·connector 자료만; 집합에 없으면 `Ok(None)`). `decide_revise_material`에 규칙 추가: `source_revision`은 issue 없는 connector 개정에만 허용하고 이 엔트리 경로에서는 필수다. decode는 11.2 시기 이벤트를 위해 없음을 허용한다. 새 `SourceError::{RefreshDenied, NotOnlineMaterial, UnconfirmedVersion}`. 단위 테스트: evolve·dedupe·되돌아감·닫는 규칙(다른 보고자 유지)·재상실·decide 거절 표·decode 거부 표.
- [ ] `crates/domain/src/lib.rs`, `access.rs`, `comment.rs`, `artifact/mod.rs`, `constitution/mod.rs`, `substrate/mod.rs` — `DomainEvent::{MaterialUpstreamChanged, MaterialAccessRestored}`와 canonical tag. `notification_topic` = `topic_id`. 알림: UpstreamChanged는 `registered_by == principal && material_visible`일 때만 `Material`, Restored는 `MaterialAccessLost`와 같은 규칙이다. 나머지는 no-op arm이다.
- [ ] `crates/domain/tests/workbench_golden.rs` + golden 세 개(`material_upstream_changed_web`, `material_access_restored`, `material_revised_web_adopted`). 기존 hex는 바꾸지 않는다. 11.2 `material_revised_web` JSON이 `source_revision` 없이 decode되는지 확인한다.
- [ ] 새 이벤트 checklist — `crates/adapters/src/{event_wire.rs, ledger_codec.rs, pg/topic_store.rs, turso/topic_store.rs, legacy_identity.rs}`, `crates/application/src/{ports/persistence.rs, testkit/commit_memory.rs, lib.rs}`, `crates/adapters/tests/event_wire.rs` round-trip과 재구성 동일성. Design Notes의 소비자 표대로 `projections/*`, `services/{anchoring, round_opening, reuse_candidates, context_assembler, delivery/compare, premise, ai_impact, attention/items}.rs`를 처리한다. `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`가 찾지 못하는 `_ =>` fallback은 grep `MaterialAccessLost`로 전수 확인한다.
- [ ] `crates/application/src/services/workbench.rs` — fold: `MaterialAccessRestored`는 그 보고자의 열린 `access_losses` 항목을 제거하고 `access_restorations: Vec<ChangeRefs>`에 더한다. `MaterialUpstreamChanged`는 `MaterialRefs.pending_upstream`만 바꾼다. `MaterialVersionRefs.source_revision`은 현재 버전 표지를 `MaterialWire.source_revision`에 쓴다. 현재 버전 connector 출처는 11.2의 `MaterialVersionRefs.connector`를 쓴다. 11.2 helper의 반응 판정이 `MaterialRevised` 채택을 기존 개정과 똑같이 다루는지 테스트로 고정한다.
- [ ] `crates/application/src/services/connector.rs`(11.1–11.4 파일) — `refresh_online_material(ports, principal, RefreshOnlineMaterial { topic_id, command_id, material_id, expected_version }) -> RefreshOutcome`, `adopt_online_material_version(ports, principal, AdoptOnlineVersion { topic_id, command_id, material_id, expected_version, sha256 }) -> AdoptReceipt`. 둘 다 `observe::command`를 쓰고 순서·commit 모양은 Always를 따른다. 11.2 `import_online_material_again` 성공 개정에 `source_revision`(11.1 표지 규칙)을 채운다(다른 계약 불변). `RefreshOutcome::{UpToDate, NewerVersion, StillNewer, AccessLost, StillUnavailable, AccessRestored { newer: bool }, Unchanged { issue }}`. 이벤트가 있는 변형만 receipt `result_bytes`가 된다.
- [ ] `crates/wire/src/connector.rs`, `crates/wire/src/workbench.rs` — `RefreshOnlineMaterialRequestWire { topic_id, command_id, material_id, expected_version }`, `AdoptOnlineVersionRequestWire { .., sha256 }`(요청은 `deny_unknown_fields`). `RefreshOnlineMaterialWire { outcome: "up_to_date"|"newer_version"|"still_newer"|"access_lost"|"still_unavailable"|"access_restored"|"unchanged", newer: bool, version: u64, reason: Option<String>, cursor: Option<String> }`, `AdoptOnlineVersionWire { version, cursor }`. `OnlineMaterialWire`에 `#[serde(default)] can_refresh: bool`, `#[serde(default, skip_serializing_if = "Option::is_none")] newer: Option<NewerOnlineVersionWire { observed_at_micros, version_kind, version, sha256 }>`(등록자만), `#[serde(default, skip_serializing_if = "Vec::is_empty")] access_restored: Vec<ChangeReasonWire>`(reason = `The source answered again when refreshed.`)를 더한다. 관찰 본문은 기존 자료 상세 읽기에 `newer_body`(등록자만, 선택)로 둔다. UUID 필드는 추가하지 않는다. key-set 단언(`crates/server/tests/*`, `crates/wire/tests`, `e2e/*`)을 전부 갱신한다.
- [ ] `crates/web/src/online_material.rs`, `crates/web/src/workbench.rs` — server fn `refresh_online_material`, `adopt_online_material_version`(POST, 인증 → application, 오류 매핑은 11.1 선례). S-05 온라인 group에 Design Notes 문구, `section[data-component="newer-version"]`, `Show the newer version`(`details` 안 `pre`, Markdown 렌더 안 함), 회복 줄, 철회 안내를 넣는다. 11.1 `OnlineMaterialCommands`가 두 controller와 Recovery를 소유한다. 웹 단위 테스트: 버튼 노출 조건(등록자·확인 버전·미철회), retained adopt request가 live 갱신 뒤에도 같은 sha를 유지, 확정 Conflict만 초기화, SSR 문구.
- [ ] 테스트 — `crates/application/tests/connector_refresh.rs`(새, 11.1 stub): Matrix 전 행에서 이벤트·content·receipt·fetch·credential 읽기 수를 단언한다. 그 밖에: 관찰 전후 사안 버전·정렬·주장 review need·근거 후보·`excluded()`·AI 첨부 판정 바이트 동일; 무관한 TopicMembers 자료와 그 인용 주장 불변(KF-3); 채택 뒤 3.9 표시·`ai_impact` stale; 회복 닫는 규칙(공유받은 보고자 유지, 수동 보고 뒤 등록자 회복); 공유 중 채택 거절; 11.4 철회 뒤 새로고침·채택 거절과 fetch 0; 동시 새로고침·채택·철회 경합 `Conflict`; replay는 fetch 0; 제거 뒤 replay `not found`; refresh·adopt 요청 digest의 **독립 오라클**(손으로 쓴 바이트); 표지·본문·secret이 다른 구성원 읽기·오류 문자열에 없음. `crates/application/src/testkit/conformance/persistence/connector_refresh.rs`(새, `persistence.rs` 등록, memory·PG·Turso): 등록 → 관찰 → 반복 0 → 채택(helper 반응 포함) → 상실 → 회복 → codec 재구성 동일, commit fault rollback, 손상 payload `Unavailable`. `crates/server/tests/online_material_access.rs`(11.1 파일에 추가): 두 명령의 인증·비구성원·unknown field·DTO key set·UUID 부재·공유받은 구성원 JSON에 `newer` 없음. `crates/server/src/sse/tests.rs`: 관찰은 등록자에게만, 회복은 자료를 볼 수 있는 사람에게 `material`, 다른 구성원 0, 재연결 재전송도 현재 판정.
- [ ] `e2e/connector-refresh.spec.ts`(새, `existing` 등록), `e2e/support.ts`(새 helper `refreshOnline`, `adoptNewer`만; 11.1·11.2·11.4 helper 재사용) — **정확히 3 tests**: (1) 등록자 v1 등록·자기 주장 인용, 다른 구성원의 무관한 Topic members 자료와 주장 → 문서 변경 → Refresh → 두 버전·`Show the newer version` 본문, `expectTopicVersionOf`로 사안 버전 불변, 주장에 review 표시 없음, `kinds` 증분은 `material` 1(등록자) → 반복 Refresh는 hit +1·이벤트 0 → Adopt 응답 유실(`loseNextResponse`) → live 갱신·Reload 뒤 `Retry adopting the newer version` 요청 바이트 동일 → `Adopted as version 2.`, 개정 1개뿐, 주장에 `Cited material revised: v1 → v2 (your Only-me material) — review needed`; 다른 구성원 화면·SSE에 아무것도 없음(`noLeaks`, 양성 fence). (2) 403 → Refresh 응답 유실 → Retry → 상실 1개, S-05 고정 사유 줄, 근거 후보에서 빠짐 → 404 → `still gives no access`·이벤트 0 → 503 → `Could not refresh: … Nothing was changed.`·이벤트 0 → 복구 → `Access to the source was restored.`, 상실 줄이 사라지고 회복 줄이 보이며 근거 후보에 돌아옴. (3) `fakeRemove` → 상실과 철회 안내 → 기존 `Withdraw`로 철회 → Refresh 버튼 없음, 다른 구성원 SSE·DOM 무변화. 예산·타이밍 값은 `../config/input-budget.json`에서 읽는다.
- [ ] `README.md`(11.1 온라인 자료 절 안에 삽입만, OTel 절 근처 금지), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`(추가만) — README: 새로고침·비교 규칙·관찰은 사안을 바꾸지 않음·채택·접근 상실/회복 닫는 규칙·철회 확인·상태를 바꾸지 않는 결과·공유 중 채택 불가, e2e 수치 줄. deferred-work: 버전 diff(11.8), 수동 상실 보고 닫기, TopicMembers connector 자료가 생길 때 회복의 맥락 의미 재검토, 관찰의 attention(11.11), 예약 새로고침(D3 B).

**Acceptance Criteria:**

- Given 확인된 connector 자료와 바뀐 원본, when 등록자가 새로고침하면, then 관찰 사실 하나만 기록되고 사안 버전·정렬·주장 재검토·근거·AI 판정이 그대로이며, 반복 새로고침은 이벤트를 늘리지 않는다.
- Given 관찰된 최신 버전, when 등록자가 채택하면, then 기존 `MaterialRevised`와 기존 반응 경로로 등록자의 인용 주장만 재검토가 표시되고 다른 구성원과 무관한 자료·주장은 바뀌지 않는다.
- Given 403/404, then 고정 사유의 `MaterialAccessLost`가 등록자 보고로 한 번만 남는다. 이후 성공은 `MaterialAccessRestored`로 그 등록자의 상실만 닫는다. 일시 실패는 아무것도 바꾸지 않는다. 원본 삭제는 등록자의 `Withdraw`로만 철회된다.
- Given memory·PG·Turso, when conformance·codec·golden을 돌리면, then 같은 transcript·원자성이고 새 golden은 정확히 세 개, 기존 hex 변경은 0이다.
- e2e: 11.5 완료 시점의 실제 수치(11.3 목표 64 spec / 63 existing / stack당 176 tests에 11.4·11.5 증분을 더한 값)에서 **+1 spec / +1 existing / +3 tests**. 두 backend에서 외부 네트워크 없이 통과한다.

## Implementation Notes

## Plan Change Log

### Re-plan 2026-12-15 (baseline ba6e141, after 11.1-11.5)

The checkpoint is resolved by adopting the recommended option for every open point (standing instruction: build the chain autonomously). A scout compared this draft with main; the Code Map anchors are stale in many places, so the implementer re-locates symbols by name. Amendments that override the text above:

- **No `MaterialRevised.source_revision` field (Decision 12 is dropped).** The marker already lives in `ConnectorSource.revision: Option<ContentRef>` (`domain/source.rs`), `import_online_material_again` already writes it and S-05 already resolves the current marker from it with a registration fallback. Adoption writes the observed `ConnectorSource` (with its marker) into `MaterialRevised.connector`; `MaterialUpstreamChanged` carries its marker only inside its own `connector: ConnectorSource` (no separate `source_revision` field). The existing `material_revised_web` golden bytes do not change; `material_revised_web_adopted` uses the existing nested marker representation. Goldens stay exactly three new ones.
- **Scope stream in every event-producing commit.** Observation, restoration, loss and adoption commits expect `{topic, material, scope stream}` as `import_online_material_again` already does (a concurrent 11.4 revoke is a `Conflict`, writes 0). The scope check (material's own active grant) runs before fetch and before adoption. `excluded()` is NOT a blanket command gate: an access-lost material must stay refreshable so it can recover; an unconfirmed, withdrawn or scope-revoked one is refused with the existing sentences.
- **Recovery.** Observation, restoration and adoption are not permission-reducing: no new recovery effect, no replay grant. `MaterialAccessLost` and `MaterialWithdrawn` keep their existing effects. Regression tests: loss then restoration, loss then adoption, through recovery export/replay (a backup taken while the loss is open re-applies it; a later restoration is not replayed from the restriction record).
- **Adoption guard.** Adoption explicitly enforces the existing active-share refusal (`Stop sharing this material before revising it`); the Import-again path does not establish it. Refresh, loss and restoration stay allowed while shared. After 11.5 a shared stored copy shows the CURRENT version's marker, which adoption changes only after the share is stopped.
- **11.5 interaction.** Observation content (body, marker, digest) is registrant-only and never reaches lineage, AI, handoff, sharing selection or recipients; the landed `ConnectorLineage`, `SourceNotSent` and the sharing projections stay untouched. Adoption goes through `WorkbenchBatch`/`commit_workbench_batch` (already the shared helper; no new extraction).
- **Validation split.** Intrinsic fields are validated at decode (raw mirror + `try_from`); cross-event invariants (restorer is the registrant, same connection as the registration, observation only on a connector material) are checked when the material stream is folded and read, returning `Unavailable` on contradiction; they are not claimed to hold at standalone decode.
- **Extra consumers to decide at compile time** (beyond the table): `delivery/read.rs`, `claim_drafts.rs`, `artifact_generated/context.rs`, `services/anchoring.rs`, `round_opening.rs`, `projections/{artifact,comment,comment_thread}.rs`; observation never enters content enumeration or derived inputs.
- **Web owner.** The retained command owner is `OnlineMaterial`/`use_online_material` in `web/src/online_material.rs` (not `OnlineMaterialCommands`); S-05 rendering is `web/src/materials.rs`; strings go through `Msg` from 2372 (last used 2371) in English and Korean.
- **e2e numbers.** Start from 102 spec files / 91 existing / 339 tests per stack; this ticket adds 1 / 1 / 3 for 103 / 92 / 342.
- **Batches (each gated before the next, one commit):** (1) durable facts: domain events, goldens, every exhaustive arm, adapters codecs, memory/PG/Turso, fold and recovery regression; (2) services: refresh and adopt commands, wire, application and server tests, conformance scenario; (3) member surface: web controllers, S-05 section, Msg, e2e spec, README and deferred-work.

## Review Triage Log

Lens116Authority (authority, races, disclosure) and Lens116Surfaces (UI, tests, catalogue): 19 findings, 12 accepted and patched in one round, 7 declined.

| # | Finding | Decision |
|---|---|---|
| A1/S1 P2 | The adopt digest came from the list but the displayed body from an independent detail read | Patched: the body shows and Adopt enables only when the detail's digest equals the list's; the detail is re-read when the digest changes |
| A2 P2 | An eventless refresh result (up to date, still newer, still unavailable, transient) was returned from the pre-fetch snapshot | Patched: topic, material and scope heads are re-read after the fetch; a moved head is `Conflict` with no receipt and no writes |
| A3 P2 | A pending observation under a since-revoked grant made every refresh `still_newer` and every adoption refused | Patched: a successful refetch records a fresh observation under the grant that currently permits the URL |
| A4 P3 | Observation and restoration were applied by payload id without checking stream and topic | Patched: stream and registration topic are checked in the fold; a mismatch is malformed |
| A5 P3 | A restoration that closes no loss was recorded as a recovery line | Patched: it is contradictory and marks the material malformed |
| S2 P2 | Adopt stayed enabled after withdrawal or scope revoke | Patched: the action needs `can_refresh`; the observation text stays |
| S3 P3 | Refresh verdict and adopt result lines contradicted each other | Patched: an adoption clears that material's superseded refresh verdict |
| S4 P3 | A refusal and an unknown outcome were drawn for one request with the same id | Patched: one state per request |
| S5 P3 | The refresh recovery text promised nothing is refreshed twice | Patched: EN and KO say the same request is sent again and a recorded change is not recorded twice |
| S6 P3 | Busy labels showed on every material | Patched: derived from the retained request's material |
| S9-S11 P3 | e2e SSE baseline, fixed provider reason and response-body capture | Patched |
| S12 | The focused e2e probe counted the connection's `resync` frame | Patched in the spec helper, the exactly-one `material` assertion stays |
| S7 P3 | Server access test calls the application commands, not the web server functions | Declined: the same precedent as the 11.4 and 11.5 access tests; authentication and mapping of the web functions are covered by the e2e spec |
| S8 P3 | No AI derivative is seeded to prove the observation leaves AI impact unchanged | Declined: a connector material is `ai_excluded`, so no AI output can cite it; the oracle compares the exclusion decisions and claim state |
| S10, A6 P3 | Conformance scenario does not inject a commit fault into the combined restoration and observation batch | Declined: atomic batch rollback is a commit-port property covered by the existing conformance scenarios; recorded in deferred work |
| S13 | README `existing` count | Declined: the inventory counts follow the established method used by 11.4 and 11.5 and the registration guard passes |

## Auto Run Result

**Built (three gated batches plus one review patch round, one commit).**
- **Durable facts:** `MaterialUpstreamChanged` and `MaterialAccessRestored` (decode validation, canonical encoding, three new goldens, notification policy), every exhaustive consumer arm, adapter codecs and topic attribution, memory, PG and Turso conformance scenario `connector_refresh`, the material fold (pending observation, reporter-specific restoration, contradiction handling), recovery regression tests (no new effect).
- **Services:** `refresh_online_material` and `adopt_online_material_version` (authorization before replay, scope and admission before the fetch, the 11.3 rotation retry, loss and restoration by the registrant, observation without any cause, adoption through the existing revision reaction path, share guard, scope stream in every commit), wire types and registrant-only `newer`, `newer_body` and `can_refresh`.
- **Member surface:** S-05 `Refresh from source`, the newer-version section with the stored text and `Adopt this version`, restoration lines and the withdraw hint, retained refresh and adopt requests with lost-response recovery, `Msg` 2372-2397 in English and Korean, new `connector-refresh.spec.ts` (3 tests); inventory 103 spec files, 342 tests per stack.

**Verification (after the last edit):** `cargo fmt --check`; workspace clippy (pg, turso, test-kit) and wasm clippy; every test target with `--no-fail-fast` for domain, wire, application, cli, adapters, server and web; Turso and PG persistence conformance; `cargo xtask experience-check` and `verify`; e2e typecheck and helper check; e2e on both stacks (see the commit).

**Not covered / residual.** An observation sees only the registrant; per-material attention for a newer version waits for 11.11; a version diff waits for 11.8; closing another member's manual access report and restoring context for TopicMembers connector materials are deferred; a topic-stream write during the fetch makes an eventless result a `Conflict`.

## Design Notes

**왜 사실(event)이고 파생 읽기가 아닌가(AD-5).** AD-5의 파생물은 "ledger와 원문 저장소에서 다시 만들 수 있어야" 한다. 원본의 특정 시각 상태는 ledger 밖 세계의 관찰이라 다시 만들 수 없다. 또 채택 대상(사람이 본 바로 그 본문)이 저장돼 있어야 "채택한 것 = 본 것"이 성립한다(11.1 미리보기 digest 재제출 원칙). 그러므로 관찰은 ledger 사실이고 본문은 `ContentRef`다(AD-4). 반대로 "최신 버전 있음" 표시와 `pending_upstream`은 그 사실들의 파생 읽기이고 따로 저장하지 않는다. 실패 시도는 사실로 쌓지 않는다(11.2 원칙). 같은 관찰을 반복 기록하지 않기 때문에 ledger는 원본의 서로 다른 상태 전이만큼만 자란다.

**왜 SHA-256으로 비교하나.** 11.1의 버전 표지는 ETag 또는 digest이고, ETag는 같은 본문에서도 바뀔 수 있다(약한 ETag, 서버 재배포). 우리가 저장하고 근거로 쓰는 것은 정규화 본문이므로 본문 digest가 같으면 판단 근거가 같다. 11.8 Git은 commit SHA를 표지로 쓰더라도 같은 규칙(경로 blob 내용)을 적용한다.

**왜 `MaterialRevised.source_revision`을 더하나.** S-05의 `Original version`은 등록 이벤트의 표지를 보여 준다. 채택 뒤에도 그것을 보이면 화면이 거짓이 된다. 현재 버전의 표지를 개정 이벤트에 두는 것이 가장 좁은 해결이다. 선택 필드라 기존 바이트·golden이 그대로다.

**채택이 S-09에 그룹을 만들지 않는 이유(티켓 verify와의 차이).** 티켓 verify는 "채택하면 … S-09에 원인이 보이며"라고 쓴다. 그러나 실제 코드에서 S-09 그룹은 `TopicContextAdvanced` 원인에서만 생기고(`impact.rs`), 개정 반응은 `audience == TopicMembers`인 자료에만 사안 맥락을 전진시킨다(`workbench.rs` 2896–2899행). connector 자료는 11.1에서 항상 Registrant다. 따라서 이 계획은 기존 원인 경로를 그대로 쓴다. 원인은 등록자의 3.9 비공개 개정 표시, 3.10 AI stale, S-05 버전 이력의 reason으로 보인다. 다른 구성원과 S-09는 바뀌지 않는다. 이것은 KF-3의 "무관한 주장·정렬 불변"을 가장 강하게 지키는 결과이고, 새 반응 의미(Registrant 자료의 사안 전진)를 만들지 않는다. 기본안 6.

**`_ =>` fallback·소비자 표.** 

| 지점 | UpstreamChanged | AccessRestored |
|---|---|---|
| `context_assembler::visible_evidence_changes`, `ai_impact`, `attention/items.rs` 원인 탐색, `premise` | 무시 | 무시(회복은 원인 아님; 상실이 만든 표시는 유지) |
| `reuse_candidates::changed_kinds`·재사용 이벤트 필터 | 무시(맥락 불변) | `Material` 변경과 함께 포함(가용성 변화; 보수적) |
| `delivery/compare.rs` `material_event` | `None` | `Some(material_id)`(보수적) |
| fold·`MaterialState` | `pending_upstream`/`known_upstream` | 열린 상실 제거 |
| 알림 | 등록자만 `Material` | `material_visible` → `Material` |
| projections·domain no-op arm | no-op | no-op |

**요청 digest 배치(독립 오라클 대상).** 새로고침: SHA-256(`b"online-refresh-v1"` ‖ topic_id 16바이트 ‖ material_id 16바이트 ‖ expected_version u64 BE). 채택: SHA-256(`b"online-adopt-v1"` ‖ topic_id ‖ material_id ‖ expected_version u64 BE ‖ sha256 원시 32바이트).

**고정 UI 문구**(11.1–11.2 문구는 그대로 둔다). 버튼 `Refresh from source`(진행 `Checking the source…`), `Adopt this version`, `Show the newer version`. 결과: `The source has the version this topic uses. Nothing was changed.` / `A newer version was found at the source. The topic still uses version {n} until you adopt it.` / `The newer version found earlier is still the latest. Nothing was changed.` / `The source no longer gives access to this document. Access loss was recorded.` / `The source still gives no access. Nothing was changed.` / `Access to the source was restored.` / `Could not refresh: {reason}. Nothing was changed.` / `Adopted as version {n}.`. 최신 버전 블록(`role="group" aria-label="Newer version at the source"`): `Found at the source on {utc}. The topic still uses version {n}.`, `Version in use: {marker}`, `Latest at the source: {marker} · SHA-256 {prefix}…`. 회복 줄: `Original location available again (confirmed by {handle} on {utc}).`. 철회 안내: `If the document was removed at its source, you can withdraw this material.`. 복구: `Outcome unknown: the refresh may have been recorded.` / `Retry refreshing the online material`, `Outcome unknown: the newer version may have been adopted.` / `Retry adopting the newer version`. 서버 문장은 Always에 있다. 고정 사유 `The source denied access or no longer has this document.`, 채택 reason `Adopted the newer version found at the source.`.

**다른 엔트리와의 상호작용.** 11.2 `Import again`은 미확인 현재 버전 전용이고 새로고침은 확인된 현재 버전 전용이라 둘은 겹치지 않는다. Import again은 상실·회복을 기록하지 않는다(11.2 계약 유지). 성공하면 `known_upstream`이 새 digest가 된다. 11.3의 회전 재시도가 끝난 뒤의 결과만 판정에 쓴다. `CredentialsMissing`은 상태를 바꾸지 않는다(11.3 기본안 4를 받음). 11.4 범위 철회는 새로고침과 채택을 같은 11.4 문장·fetch 0으로 막지만 철회(`Withdraw`)는 막지 않는다. 11.5 공유 수신자는 공유 시점의 현재 버전만 보며, 활성 공유 중 채택(과 Import again)은 기존 개정 규칙(`workbench.rs` "Stop sharing this material before revising it")으로 막힌다. 11.5 계획자와 합의했고, 11.5 미리보기 문장은 `To adopt a newer version later, you must stop sharing it first.`이다. 11.11은 이 엔트리의 fold 사실(`pending_upstream`, 열린 상실, 회복)을 attention 입력 계약으로 쓴다.

## Verification

구현 후 메인 검증자가 `local://impl-rules.md`의 환경·직렬 cargo 규칙으로 실행한다.

**Commands:**
- `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: 새 변형·필드의 match·struct literal 누락 0.
- `cargo test -p ideapot-domain`(source 단위, `--test workbench_golden --test workbench`) -- expected: 새 golden 정확히 3, 기존 hex 변경 0.
- `cargo test -p ideapot-application --lib --test connector_refresh --test online_material --test connector_failures --test connector_credentials --test context_change --test premise_reactions --test reconsideration --test attention --test workbench --test persistence_conformance` 및 11.4·11.5 test target -- expected: 통과.
- `cargo test -p ideapot-adapters --test event_wire`, `-p ideapot-adapters --features connector,connector-fake --lib`, `-p ideapot-wire`, `-p ideapot-server`(모든 target, `--features test-kit` 포함), `-p ideapot-web --features server` -- expected: 통과, key-set 단언 갱신.
- PG·Turso persistence conformance(impl-rules 명령) -- expected: `connector_refresh` 시나리오 통과.
- `cargo fmt --check`, touched crates clippy `-D warnings`(web wasm 포함) -- expected: 새 `#[allow]` 0.
- PG·Turso compose e2e(게이트 override 그대로, 이 엔트리는 compose·Dockerfile·`/tmp` override를 바꾸지 않음): `connector-refresh` 다음 `online-material`, `connector-failures`, `connector-credentials`, 11.4·11.5 spec, `withdrawal`, `private-revision`, `ai-stale`, `invariant-impact`, `topic-workbench`, `consensus`, `attention-list`, 이어서 전체 -- expected: 11.5 실제 수치 +1 / +1 / +3.

**Manual checks (if no CLI):**
- `git diff README.md`에서 사용자 OTel hunk가 그대로이고 이 엔트리의 변경은 삽입과 e2e 수치 줄뿐인지 확인한다.

## USER-DECISION DEFAULTS

1. 승인 D6 A: 원본 변경은 관찰 사실 `MaterialUpstreamChanged`로만 남고 사안 맥락을 바꾸지 않는다. 사람이 채택할 때만 기존 `MaterialRevised` 원인 경로가 시작된다. 새 `ChangeCauseKind`는 없다.
2. 새로고침과 채택은 등록자만 한다(11.2 `Import again`·기존 개정·철회와 같은 주체). 연결 자격 증명은 구성원 모두에게 같으므로(D2) 다른 구성원의 새로고침은 새 정보를 주지 않으면서 상실 반응만 일으킨다. 대안은 자료를 볼 수 있는 모든 구성원이다.
3. 같음 판정은 정규화 본문 SHA-256이다. ETag·형식만 바뀌면 변경이 아니고, 원본이 현재 버전으로 되돌아가면 그 관찰도 기록해 '최신 버전 있음'을 닫는다.
4. 관찰 때 정규화 본문을 등록자 전용 content로 저장해 채택 대상(본 것 = 채택하는 것)을 고정하고, 채택은 원본을 다시 가져오지 않는다. 채택 본문은 새 `ContentRef` 사본으로 쓴다.
5. 401·403·404·410(11.3 회전 재시도 뒤)만 고정 사유의 `MaterialAccessLost`다. 일시 실패·`TooLarge`·`UnsupportedFormat`·`CredentialsMissing`·연결 없음·정책·범위·admission 거절은 상태를 바꾸지 않는다.
6. 접근 상실은 보고자별이고, `MaterialAccessRestored`는 새로고침한 등록자 자신의 열린 상실만 닫는다. 다른 구성원의 수동 보고는 남고, 그것을 닫는 경로는 deferred-work다. 회복은 원인이 아니어서 상실이 만든 재검토 필요를 지우지 않는다.
7. 티켓 verify의 "S-09에 원인이 보이며"는 기존 audience 규칙상 Registrant connector 자료에는 성립하지 않는다. 채택 원인은 등록자의 3.9 비공개 개정 표시·3.10 AI stale·S-05 버전 이력으로 보이고, S-09와 다른 구성원은 바뀌지 않는다. 대안은 Registrant 자료에 사안 전진 반응을 새로 만드는 것인데, 새 의미이므로 권하지 않는다.
8. S-04 공유가 활성인 자료는 기존 규칙대로 공유를 멈춘 뒤에만 채택할 수 있다. 새로고침·상실·회복은 공유 중에도 된다(11.5에 통지).
9. 원본 삭제는 자동 철회가 아니라 접근 상실이고, 등록자가 S-05 안내를 보고 기존 `Withdraw`로 확인할 때만 `MaterialWithdrawn`이 된다.
10. 최신 버전 표시는 S-05(등록자)에만 둔다. attention 항목·알림 묶음은 티켓 11(11.11)이 이 엔트리의 fold 사실로 만든다. 이 엔트리의 알림은 기존 `ChangeKind::Material`만 쓴다: 관찰은 등록자에게만, 회복은 자료를 볼 수 있는 사람에게 간다.
11. 버전 간 diff 화면은 11.8로 미루고, 이 엔트리는 두 버전 표지와 새 본문 보기만 제공한다.
12. 현재 버전 표지를 보이려고 `MaterialRevised.source_revision` 선택 필드를 더하고, 11.2 `Import again` 성공 개정도 이를 채운다. 11.2 시기 이벤트의 필드 없음은 decode에서 허용한다.
13. e2e는 새 spec 1개·정확히 3 tests다. 시작 수치는 11.4·11.5가 끝난 뒤의 실제 값(11.3 목표 64 / 63 / 176 + 11.4·11.5 증분)이고, 목표는 +1 / +1 / +3이다. 공유 중 채택 거절·11.4 범위 철회·경합은 application·server 테스트로만 검증한다.
