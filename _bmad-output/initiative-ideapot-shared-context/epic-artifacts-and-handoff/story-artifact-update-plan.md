---
title: '영향 부분 비교·갱신과 산출물 공식 표시'
type: 'feature'
ticket: '3'
created: '2026-11-07'
status: 'built'
baseline_revision: '208a562514c0b4dfd771a5209a77ed5bc99ea690'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/epic-artifacts-and-handoff.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-tracer-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-artifacts-and-handoff/story-artifact-impact-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/spec-ideapot-shared-context/spec-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
warnings: ['oversized']
deferred: []
---

표기: 아래 기존 코드 심볼은 엔트리 1의 현재 working tree에서 확인했다. 엔트리 2는 아직 구현 전이며 그 판정·필드와 이 계획에서 새로 제안한 타입·명령·이벤트 이름은 모두 **계획 전용**이다. 구현 시 엔트리 2의 실제 이름을 사용하고 차이를 Implementation Notes에 기록한다. 엔트리 2 완료 후 착수한다.

<intent-contract>

## Intent

**Problem:** 현재 PRD는 전체 본문과 부분 계보만 있고 입력 변경 후 영향 부분의 전후 비교와 부분 갱신, 사람이 검토한 특정 산출물 버전의 명시적 공식 표시가 없다. 기존 stale 표시를 없애거나 새 결정·검증으로 오인하면 과거 내용과 현재 맥락의 차이를 숨긴다.

**Approach:** 엔트리 2의 명시 계보 판정과 현재 결정적 템플릿의 부분별 입력 차이를 합쳐 영향 범위와 이유를 보여 준다. 사용자가 영향 부분을 갱신하면 이전의 무관 부분을 바이트 그대로 보존한 새 초안을 만들고, 관련 구성원이 검토한 최신의 현재 버전만 별도 행동으로 산출물 공식 표시한다.

## Boundaries & Constraints

**Always:**

- CAP-26/27, 승인 D2/D3: PRD만, AI 없는 결정적 템플릿. 각 생성·부분 갱신은 새 `Draft`다. 산출물 공식 표시는 개인의 명시 기록이며 S-08 결정 합의·S-02 공식 결정·사실 검증·고객 수용이 아니다. 조건부 가정·if·불확실성·이견과 원래 공식 결정의 출처를 유지한다.
- 읽기와 갱신은 현재 사안 구성원에게 허용한다. 공식 표시는 **현재 구성원이면서 현재 관련 구성원**인 사람 누구나 가능하다(`TopicAccessFacts.members`와 `related`). 보기 권한과 별도다. 두 명령 모두 사람 확인→순수 입력 검증→`member_snapshot`→행동별 현재 권한→멱등 replay→상태/expected 판정→원자 commit 순서다. replay는 이후 버전 변화보다 우선하지만 구성원/관련성 상실보다 우선하지 않는다. 다른 digest의 같은 command id는 Conflict다.
- 엔트리 1의 공통 가시 source·철회/접근 상실·ContentStore 누락 안전 차단을 이전 버전, 새 버전, diff, 계보 및 명령에 동일 적용한다. 비구성원과 없는 사안은 동일 `not found`; 보호 소스의 본문·원인·존재·개수와 내부 이벤트/소스/content/member UUID를 DTO·DOM·오류·SSE에 내보내지 않는다. 사람은 `member_name`의 현재 handle 또는 `a former member`. 읽기는 하나의 full workbench snapshot과 반환 전 최대 한 번의 light access 재확인이다.
- 영향은 엔트리 2의 정확한 lineage 원인 및 동일 snapshot에서 각 템플릿 부분이 **실제 소비하는** source identity/version/state/내용 참조·순서의 변화로만 찾는다. 새 공통 가시 근거/조건부 가정, 공식 재공식화, 추가·제거도 현재 입력 집합과 기록된 부분별 집합을 비교해 해당 부분에만 연결한다. 없는 관계를 추측하지 않는다. 단순 topic version 증가나 우연한 문자열 유사도만으로 모든 부분을 영향으로 표시하지 않는다. 직접 연결 원인은 안전한 문구·버전과 함께 표시한다.
- 전역 stale와 부분 미확정은 특정 부분의 증거가 아니다. 미확정 원인 또는 구버전 lineage 결손 때문에 영향을 배제할 수 없다면 자동 갱신·공식 표시를 거부하고 `Affected part: undetermined`과 미완료를 남긴다. 원천 접근불가도 새 본문 없이 차단한다. 엔트리 2의 기존 import `ArtifactImpactRecorded`는 그 import의 당시 버전 사실이지 generated PRD의 부분이라는 근거가 아니다.
- 생성 stream event count와 PRD business version은 별개다. 각 부분의 원본 바이트와 실제 입력 lineage 및 당시 기준을 유지한다. 과거 생성 이벤트 및 기존 golden은 재작성하지 않는다. 새 본문은 원자 `ContentWrite`와 `ContentRef`만 이벤트에 담는다. 새 이벤트·기존 이벤트 모두 본문 inline 금지. 읽기 DTO에는 인가된 본문/차이와 안전한 버전·문구·handle만 있으며 내부 식별자/ref는 없다.
- 갱신 판단 중 새 공통 가시 입력·공식화·구성원/공유 변경을 놓치지 않도록 생성과 같은 `TopicSnapshotGuard::for_topic`의 All guard 및 topic, official stream의 `OfficialState.version`, generated stream, 사용 source stream expected를 원자 commit에 선언한다. 공식 표시는 검토 대상의 현재성·권한이 commit 전 바뀌지 않도록 같은 snapshot의 All guard와 관련 expected를 선언한다. 이 두 명령 외 다른 쓰기에는 guard를 넓히지 않는다.

**Never:** 전체 문서를 재생성해 무관 부분의 바이트를 바꾸지 않는다. 영향이 없는 부분을 임의로 갱신하거나 범위 미확정을 자동으로 전체 영향이라 부르지 않는다. 실패·Conflict 시 이전 버전/미완료를 지우지 않는다. 합의·공식 결정·재논의·실행·정렬·사실 상태를 쓰지 않는다. 새 attention·외부 전송·다른 산출물·수동 편집은 범위 밖이다. 기존 import ledger나 golden `.hex`를 고치지 않으며 새 `serde_json::Value`와 새 `#[allow(clippy::...)]`는 금지한다.

## I/O & Edge-Case Matrix

| 시나리오 | 입력 / 상태 | 결과 / 오류 |
|---|---|---|
| 부분 갱신 | 최신 v1, 접근 가능한 관련 근거 변경; 다른 부분 무관 | 영향 부분만 현재 템플릿으로 렌더해 v2 초안; 나머지 바이트·계보·부분 기준 동일, v1 보존; 전후·원인 표시 |
| 새 근거/가정/재공식화 | 신규 공통 가시 증거, 조건부·if 전제 또는 공식 기록 변경 | 실제 소비 부분을 비교해 표시·갱신; 새 source가 이전 lineage에 없다는 이유로 누락하지 않음; 조건·불확실성 보존 |
| 영향 미확정/lineage 결손 | 엔트리 2 범위 미확정, 옛 필드 부재, 설명할 수 없는 stale | 자동 범위 추측 없이 `Affected part: undetermined`, 갱신·공식 표시 거부, 이전 본문과 미완료 유지 |
| 영향 없음 | 확정 영향 0, 미확정 0 | 새 버전·본문·이벤트 없이 명확한 no-op 거부; 명시 생성 기능은 기존대로 별개 |
| 동시 변경 | 낡은 base/expected, commit 직전 source·공유·관련 구성원 변경 | Conflict, 본문·이벤트·receipt 원자 rollback; reload 후 재검토 |
| 명시 공식 표시 | 현재 관련 구성원이 최신 v2를 검토하고 명시 확인, 현재 입력에 대한 영향/미확정 없음 | v2만 `Official-marked artifact`; actor handle·버전 기록, 결정/검증은 불변 |
| 새 초안 또는 다시 바뀐 입력 | v2 이후 v3 초안 존재 또는 v2 source 재변경 | 과거 v2 공식 표시 요청은 Conflict; 최신 v3는 Draft. 변경된 최신 버전의 공식 표시도 거부; 이미 공식 표시한 v2는 과거 표시 사실을 보존하되 stale/새 버전 존재를 별도 표시 |
| 재시도 / 권한 | 성공 후 응답 유실 및 live/Reload, 같은 ID·요청; 이후 관련성/구성원 상실 | 현재 행동 권한을 먼저 확인한 뒤 기존 receipt; 상실 시 replay 거부, 다른 요청 digest는 Conflict; 이벤트/본문 중복 0 |
| 소스 차단 | 철회·공통 가시성 상실 또는 이전/새 body 누락 | `Source unavailable; draft cannot be displayed.`; 양쪽 diff·원인·부분·개수 미노출, 쓰기 0 |
| 분리 | 다른 사안 또는 import artifact만 영향 | 해당 generated PRD에 허위 영향 없음; 다른 사안·import·결정·합의·실행 불변 |

</intent-contract>

## Code Map

- `crates/domain/src/artifact/generated/{events,state,decide}.rs` — 실제 `GeneratedArtifactEvent::DraftGenerated`, `DraftGenerated`, `GeneratedArtifactState`, `DraftRecord`, `DraftSection` 5개와 `generated_artifact_stream_id`; body는 현재 문서 전체 `ContentRef` 하나, lineage는 section별이며 stream event count와 business version이 다르다. 기존 import는 `crates/domain/src/artifact/mod.rs`에 별도다.
- `crates/application/src/services/artifact_generated/{commands,context,render,read,digest}.rs` — 실제 `generate_artifact`, `collect`, `render_prd`, `ArtifactService`, `fold_generated`; `render_prd`는 하나의 String을 작성하고 `read.rs`의 `SECTIONS`는 표시 제목/lineage만 나눈다. 임의 사용자 text는 quote block이므로 섹션 경계를 안전하게 다뤄야 한다.
- `crates/application/src/services/{topic_command,official,impact}.rs` — `member_snapshot`, 공식 내용·`current_official`, S-09. `official.rs`는 `facts.related.contains`를 replay 전에 검사하는 기존 전례다. 엔트리 2의 공유 부분 영향 판정은 계획 전용이다.
- `crates/wire/src/artifact.rs`, `crates/web/src/artifacts.rs` — 실제 `ArtifactsWire`, `ArtifactDraftWire`, `DraftStandingWire`, `ArtifactRecords` 안정 controller와 `DraftItem`, reflected read·300ms 갱신. `crates/web/src/command.rs`가 retained request 전례다. `e2e/artifact-prd.spec.ts`의 `route.fetch()` 후 abort 및 `e2e/support.ts` 기존 helper를 따른다.
- `crates/domain/src/access.rs`, `crates/adapters/src/{event_wire,ledger_codec,legacy_identity}.rs`, `crates/application/src/ports/persistence.rs`, `crates/application/src/testkit/commit_memory.rs`, `crates/adapters/src/{pg,turso}/topic_store.rs`, `crates/server/src/sse/` — 새 이벤트 귀속·codec·알림 및 세 backend 일관성.

## Tasks & Acceptance

**Execution:**

- [ ] **부분 경계와 호환.** renderer를 기존 `render_prd`의 정확한 UTF-8/LF 산출을 바꾸지 않는 고정 preamble + `DraftSection` 순서별 byte slice 렌더로 분리한다. 옛 `DraftGenerated`의 단일 전체 body도 고정 템플릿의 정확한 경계를 검증해 읽는다. quote된 사용자 제목을 경계로 취급하지 않고 누락·중복·순서 오류 시 안전 차단한다. 무관 부분은 이전 body에서 정확한 byte range를 복사하고 해당 lineage 및 **그 부분 자체의 생성 기준**을 보존한다. 새 버전은 전체 body `ContentRef`와 각 부분 기준/lineage, 기준 버전, 변경 대상 및 원인 참조를 내부 typed metadata로 보유한다. 새로 렌더된 부분만 현재 기준을 얻는다. 문서 전체의 단일 official/topic 기준으로 혼합 버전 전체를 현재라고 표기하지 않는다. 기존 이벤트 스키마/바이트는 보존하고 혼합 lineage를 기존 전체 recompute와 비교하는 `read.rs::standing`을 부분 기준 기반으로 교체해, 갱신 직후 무관 과거 부분이 가짜 stale이 되거나 남은 stale이 지워지지 않게 한다.
- [ ] **영향 결합.** 엔트리 2 판정에 `collect`의 실제 부분 입력 집합 비교를 결합한다. 현재 렌더에서 사용하는 official wording/conditions/uncertainty·premise 및 조건·evidence·open dissent 등과 새로 들어온 항목/제거를 각각 실제 소비 `DraftSection`에만 연결하고 영향 원인의 event/version과 안전한 문구를 보존한다. 같은 source가 여러 부분에 실제 쓰이면 모두 포함한다. metadata만 변경되고 렌더 결과가 같더라도 영향과 검토 이유를 유지한다. 각 부분에서 처리한 source 기준/원인만 새 기준으로 전진하며 다른 부분의 계보는 복사한다. 공식 재공식화 시 문서 내 official 관련 내용과 그 official을 실제 소비하는 부분 각각을 비교한다. 엔트리 2의 직접 인용 정정·대체, invariant, 열린 재논의 후속 원인 및 undetermined를 누락하지 않는다. 새 입력과 과거 부분을 한 시점의 전체 문서였던 것처럼 표현하지 않는다.
- [ ] **Domain과 명령.** 계획 전용 `DraftPartsRegenerated`와 `ArtifactVersionOfficialMarked`를 기존 `GeneratedArtifactEvent`에 추가하고 기존 stream 하나에 둔다. 갱신 이벤트는 base/new business version, 생성자, 혼합 부분 기준·lineage, 영향 부분/원인, 새 body ref를 기록하며 순서·topic·section 중복·ref·overflow를 검증한다. 공식 표시 이벤트는 정확한 version과 actor를 기록한다. `GeneratedArtifactState::evolve`는 별도 이벤트 수와 PRD version을 계산하고 비존재/중복 공식 표시·순서 위반을 거부한다. 계획 전용 갱신 요청은 topic/command id, base business version 및 화면에서 본 topic·official stream·generated stream expected를 받고, 서버가 같은 snapshot의 영향 집합을 계산한다(클라이언트가 원인이나 범위를 신뢰해 지정하지 않음). base는 최신만 허용. `ContentWrite`, event, receipt 및 expected/guard는 한 batch; 모든 오류와 commit fault에 기존 body/상태 유지. 명령 type별 digest에 모든 요청 필드와 버전을 포함한다.
- [ ] **공식 표시.** 계획 전용 요청은 topic/command id, 사용자가 명시 검토한 business version과 topic·official stream·generated stream expected를 받는다. 현재 관련 구성원 검사 후 replay, 그 다음 최신 버전인지·source readable인지·각 부분 현재성 및 미확정 영향이 없는지 재판정한다. 클라이언트의 확인 행동은 해당 버전에 대한 검토 확인이지 독립 검토 증명이 아니다. 이미 표시된 버전의 새로운 command id는 명확한 no-op 거부(동일 id replay는 기존 receipt). 이전 버전은 새 버전이 있으면 표시 불가; 이후 source 변경이나 새 draft는 과거 표시 이벤트를 지우지 않으며 과거로 내려간다. 생성·갱신이 자동 공식 표시하지 않는다.
- [ ] **상태와 diff.** S-10 각 버전에 서로 독립적인 생성/표시 사실과 현재성, 최신 여부를 표시한다: `Artifact status: Draft`, `Artifact status: Official-marked artifact`, `Artifact status: Superseded`, `Review needed`, `Affected part: undetermined`. 최신 공식 표시 버전에 입력 변경이 있으면 공식 표시 사실과 `Review needed`를 함께 표시하고 현재 입력으로 사용하지 않는다. 새 버전이 있으면 이전 버전은 `Superseded`와 과거 공식 표시 사실을 함께 표시한다. `Official-marked artifact is a member's artifact label, not an S-08 official decision, agreement, or fact verification.`를 항상 인접 표시한다. 엔트리 1의 본문 자체 `Draft — not official content`는 생성 시점 사실로 보존하고 상태 표지와 모순되지 않게 설명한다. 각 갱신 버전에서 base 번호, 부분 제목·`Before`/`After`의 인가된 정확한 텍스트, `Changed`/`Unchanged`, 안전한 원인·source version 및 검토 미완료를 표시한다. 텍스트가 같은 영향 부분도 원인과 함께 표시한다. 기준 본문이나 어느 쪽 lineage라도 접근 불가면 전체 diff를 숨긴다. 원본에 없는 base diff는 꾸미지 않는다. fixed key 및 `deny_unknown_fields` 기존 wire 규약을 따르고 내부 ID/ref는 숨긴다.
- [ ] **Web 복구.** 실제 `ArtifactRecords`를 안정 소유자로 확장해 갱신·공식 표시 각각의 controller, command id, 전체 요청·expected 및 해당 draft version과 **diff baseline**을 함께 보존한다. 반영 데이터 교체·live·Reload가 retained request나 그 baseline을 바꾸거나 scope를 unmount하지 않는다. unknown outcome 중 같은 명령의 새 시도는 막고 폼 밖 `Retry artifact update to confirm` / `Retry artifact official mark to confirm`으로 보존 요청을 바이트 동일하게 전송한다. 확정 Conflict만 identity/baseline을 폐기하고 새로 읽은 버전 기준으로 다시 검토한다. 요청이 성공했으나 응답이 유실된 후 base가 교체되거나 diff가 빈 값으로 지워지는 두 경우 모두 기존 요청을 재계산하지 않는다. 권한 상실 시 보호된 본문·diff는 즉시 비우되 recovery 경로는 재인가를 거쳐 안전하게 거부한다.
- [ ] **이벤트 exhaustive checklist와 알림.** 새 이벤트별 domain canonical 및 각각 새 golden `.hex`만 추가한다. `DomainEvent`와 domain artifact/access/comment/constitution/substrate 등 exhaustive/no-op fold, application projections·anchoring·round_opening, `event_wire` serde/reconstruction·`ledger_codec`·`legacy_identity`, `ports/persistence.rs::workbench_topic_of`, memory `commit_memory`의 `belongs`와 `_ =>` fallback 앞 명시 arm, PG/Turso `topic_store` 귀속·projection/no-op, cause/impact의 fallback, 공유 conformance를 모두 확인한다. 기존 `.hex`는 수정하지 않는다. 두 이벤트 모두 기존 `NotificationDecision::Artifact` / `ChangeKind::Artifact`의 내용 없는 `artifact` envelope을 재사용하며 현재 사안 구성원만 수신한다. replay·live 전달 때 현재 접근 재판정, 본문·원인·사람 ID 없음. 새 SSE kind·attention·외부 알림 없음. S-10은 엔트리 2가 요구하는 `ClientRelay`를 포함한 실제 source 종류만 약 300ms debounce·reflected cursor로 재조회한다.
- [ ] **테스트·conformance.** 표 전체 및 부분별 byte range/preamble/quote heading·라인 끝/빈 부분, 이전 single-body 호환과 legacy lineage 결손, 여러 부분에 닿는 원인, 무관 새 입력, 동일 텍스트 다른 lineage, source 추가/제거, 조건부 가정·if·재공식화, stale 재변경 및 더 최신 draft, 권한·관련성 상실 후 replay, 다른 digest·expected·All guard 경합, 각 commit fault rollback, no-op 및 overflow를 domain/application/server에서 고정한다. 기존 결정·합의·재논의·실행·import와 다른 topic 불변, DTO/DOM/오류의 UUID·비공개 원천 누출 부재를 양성 fence와 함께 검증한다. 공용 `crates/application/src/testkit/conformance/persistence.rs`에 실제 principal 및 공식 기록·소스 seed를 사용한 생성→영향→부분 갱신→두 구성원 diff→관련 구성원 표시→재변경/새 버전→replay/권한 박탈·경합·rollback 시나리오를 등록하고 memory·PG·Turso에서 같은 body 바이트·lineage·stream/receipt 및 topic 귀속을 검증한다.
- [ ] **Browser·문서.** 신규 `e2e/artifact-update.spec.ts` 정확히 4 tests: (1) 새 근거·조건부 가정·재공식화의 연결 부분과 무관 부분 바이트, 원인 및 Before/After, 최신 초안·관련 구성원의 공식 표시와 S-08/검증 불변; (2) 미확정·소스 철회·비구성원/비관련 구성원, 낡은 버전·새 draft/다시 변경 및 다른 사안의 거부·보호; (3) 갱신 응답을 `route.fetch()` 뒤 abort하고 live에 의해 diff baseline이 **교체**된 뒤 Reload·복구하여 전송 body가 최초와 동일하고 draft/receipt가 하나임을 검증; (4) 같은 응답 유실 뒤 갱신 반영으로 diff가 **비워진** 경우에도 동일 요청과 결과 하나를 검증하고 공식 표시 응답 유실 replay 및 관련성 상실도 확인한다. 닫힌 폼·reflected read·noLeaks 및 최소 helper는 `e2e/support.ts`를 재사용한다. `e2e/playwright.config.ts` 등록, `README.md`에 상태·갱신·권한·검증 아님 및 spec 수를 갱신한다. 엔트리 2 목표 51/50/133에서 +1 spec/+1 existing spec/+4 tests = 전체 **52 specs**, existing **51 specs**, backend stack당 **137 tests**.

**Acceptance Criteria:**

- 부분별 명시 원인과 현재 입력 차이에 근거한 갱신만 수행하며 비영향 부분의 byte·lineage·기준은 동일하고 전후 차이와 미완료가 검토 가능하다. 범위 미확정·오류·경합은 이전 기록을 보존한다.
- 현재 관련 구성원의 버전 지정 명시 표시만 산출물 공식 표시를 만든다. 최신성·접근성·현재 영향이 검증되며 상태 표지는 S-08 합의 및 사실 검증과 혼동되지 않는다.
- 세 backend에서 권한 선행 replay, 원자 저장·rollback·부분 바이트·콘텐츠 비노출 및 event notification 귀속이 같다. 잃어버린 응답의 두 diff-baseline 회귀가 동일 요청을 복구한다.

## Implementation Notes

- 선행 이름 재확인: 7.1/7.2의 실제 코드를 기준으로 구현했다(`artifact/generated/`, `services/artifact_generated/{commands,context,render,read,digest,impact}`, `LineageState::Premise{state,depth}`, `LineageSource::{Invariant,ClientCitation,ImpactBasis}`, `OmissionKind::{Evidence,Invariants,Citations}`, `ArtifactDraftWire.impacts`/`impacts_unavailable`, `invariant_ordinals`, 결정적 렌더/계보 실패의 `Invalid` 매핑). 새 영속 상태·migration·projection은 만들지 않았고 기존 golden `.hex`는 불변이며 신규 golden 2개(`artifact_draft_parts_regenerated`, `artifact_version_official_marked`)만 추가했다.
- 도메인(`artifact/generated/{events,state,decide}.rs`): 기존 `GeneratedArtifactEvent`에 `DraftPartsRegenerated`/`ArtifactVersionOfficialMarked`를 추가했다. 기존 `DomainEvent::GeneratedArtifact` 변형과 stream 하나를 재사용하므로 `DomainEvent` 수준의 exhaustive 위치(access 알림, comment/constitution/substrate/artifact fold, projections·anchoring·round_opening, `workbench_topic_of`, `commit_memory::belongs`, PG/Turso `topic_store`)는 코드 변경 없이 새 이벤트를 포함하고 `GeneratedArtifactEvent` 안의 위치(`topic_id`, canonical, `evolve`)만 늘었다. `PartBasis{rendered_version, topic_version, official_event_id/version, wording_version, official_topic_version}`·`DraftPart{section, basis, lineage}`·`PartCause{section, event_id?, kind}`(`PartCauseKind`: `InputsChanged`, `InvariantRevised`, `StatementCorrected`, `StatementSuperseded`, `ReconsiderationChange`; 번호·버전만, 본문·사람 ID 없음). 갱신 이벤트는 다섯 부분 모두(복사 또는 재렌더)와 재렌더 부분의 원인을 담고, fold가 복사 부분이 base와 정확히 같은지·재렌더 부분만 이 draft의 기준(`rendered_version == version`, 갱신 시점 topic version)인지·재렌더 부분마다 원인이 있고 그 밖에는 없는지·base가 최신인지를 검증한다. `DraftRecord`는 `generated`(정규화된 전체 draft 모양: 계보는 부분 연결, 공식 필드는 `Official decision` 부분 기준, 생성자·topic version은 갱신의 것), `parts`, `origin`을 갖고 과거 `DraftGenerated`는 같은 기준의 부분 5개로 풀어 읽는다. 공식 표시 이벤트는 `version`, `marked_by`, `marked_topic_version`이고 fold는 그 시점의 최신 버전에 대한 단 한 번의 표시만 받는다. stream 이벤트 수와 PRD 버전은 분리된다(표시는 버전이 아니다). 새 오류: `NotRelated`, `NotLatest`(→Conflict), `NoSuchVersion`, `AlreadyMarked`(→명확한 no-op Invalid).
- 렌더 경계(`render.rs`): `render_prd`를 `PREAMBLE` + `render_section` 5개로 분리했다(출력 바이트 불변, 기존 golden 렌더 테스트 통과). 사용자 텍스트는 항상 `> ` 인용이거나 들여쓴 목록이므로 줄 시작 `## `는 템플릿 제목뿐이다. `split_prd`는 정확한 preamble·다섯 제목의 순서와 유일성과 그 밖의 `## ` 줄 부재를 검증하고 어긋나면 `BadBoundaries`로 거절한다(읽기는 diff를 숨기고 명령은 고정 문장으로 거절). 갱신은 영향 부분이 읽는 body만 로드·재렌더하고 나머지 부분은 이전 본문의 byte slice를 그대로 복사한다.
- 판정(`judge.rs`, 읽기·갱신·표시 공용): (1) 부분별 입력 집합 비교: 저장된 부분 계보와 같은 snapshot의 `collect(..).lineage()` 중 같은 section을 비교하고(공식 event id가 달라지면 `Official decision`도) 다르면 `InputsChanged`. 새 source·제거·변경·공식 재공식화·조건부/if 가정·인용·불변 조건은 모두 계보 항목이라 이전 계보에 없어도 잡히고, 같은 source가 여러 부분에 쓰이면 각 부분이 따로 비교된다. (2) 7.2의 `derive`를 부분별 기준으로 일반화했다: 각 부분을 그 부분을 렌더한 draft의 ledger 위치/topic version부터 판정하고(복사 부분은 재기준화하지 않고 재렌더 부분은 새로 시작한다), `DraftImpact`가 숫자뿐인 `PartCauseKind`를 함께 싣는다. 부분을 지목하지 못하는 원인(예: 공식 재논의 개시)은 `undetermined`이고 갱신·표시를 거부한다. 재렌더된 부분 뒤의 개정이 가짜 미확정이 되지 않도록 `ChangeTarget::{Invariant, ClientStatement}`를 계보의 정확한 id로 부분에 연결한다. 7.2의 "마커 없는 이전 draft" 규칙은 부분 단위(`part_marked`: 재생성 부분은 항상 표시됨, 생성 부분은 해당 생성의 `ImpactBasis`)로 유지하며 표시 안 된 부분이 하나라도 있으면 식별자 기반 부분 연결을 하지 않는다.
- 명령(`revise.rs`, `digest.rs`): 순서는 사람 → (표시만) → digest/키 → `member_snapshot` → (표시만 `facts.related`, `official.rs` 전례대로 비관련은 `Invalid`) → replay → `Conflict`(topic/official stream/generated stream expected, 낡은 base·이전 버전) → 최신 draft·읽을 수 있는 본문(`readable_body`) → `judge` → 렌더/검증 → 원자 commit(`ContentWrite`+이벤트+receipt, 생성과 같은 topic·official·generated·사용 source expected와 `TopicSnapshotGuard::for_topic` All guard). 갱신/표시 digest는 각각 `artifact-update-v1`/`artifact-mark-v1`에 모든 필드를 포함하고 명령 type(`UpdateArtifact`/`MarkArtifactOfficial`)이 달라 키가 분리된다. 소스 차단·미확정·영향 없음·검토 필요·이미 표시는 고정 문장의 `Invalid`(쓰기 0), 낡은 expected/이전 버전은 `Conflict`, 없는 버전은 `Invalid`.
- 읽기(`read.rs`)·wire: `standing`을 부분 기준 비교(`parts_current`)로 교체했다. 새 wire: `ArtifactDraftWire.{status, superseded, mark?, update?, pending?}`, `ArtifactSectionWire.basis`, 요청/결과 4개(`deny_unknown_fields`). `update`는 이전 본문과 본문의 부분 byte slice에서 재렌더된 부분만 정확한 `before`/`after`와 숫자 원인 문장을 싣고, 기준 본문·계보 접근 불가나 경계 불일치면 `diff_hidden`으로 전체를 숨긴다. `pending`은 최신이며 읽을 수 있는 draft에 아직 반영되지 않은 부분·원인(없으면 생략)이다. 읽기는 full snapshot 1개 + light access 1회다.
- Web/e2e(`crates/web/src/artifacts.rs`, `e2e/artifact-update.spec.ts`): 안정된 `ArtifactRecords`가 갱신·표시 controller와 요청·expected·검토 기준(draft 버전과 pending 부분·원인)을 함께 보존하고, 폼 밖 `Retry artifact update to confirm` / `Retry artifact official mark to confirm`이 보존 요청을 바이트 동일하게 재전송한다. 신규 spec 정확히 4 tests, README 52 spec files / existing 51 / 137 tests per stack 갱신.
- 보수적 선택: (1) 공식 재논의 개시처럼 부분을 지목하지 않는 원인은 가장 오래된 부분 기준 이후이면 미확정으로 남아, 부분 갱신 뒤에도 재논의가 닫힐 때까지(또는 명시적 전체 생성으로 새 draft를 만들 때까지) 갱신·표시가 거부된다. (2) 복사 부분과 새 부분의 계보 합이 256을 넘으면 `InvalidLineage`→고정 문장으로 거절한다. (3) 이미 표시된 버전은 새 command id에서 명확한 no-op 거부이고, 표시 후 입력 변경은 표시를 지우지 않고 `Official-marked artifact`와 `Review needed`를 함께 보인다. (4) 공식 표시 권한(관련성)은 읽기 DTO에 싣지 않는다(요청자 본인만 오류로 안다). (5) 소스 body 누락·증거 비가시는 읽기와 같은 `readable_body` 기준으로 기준 draft 전체를 차단한다.
- 테스트: domain `generated_artifact` +6(golden 2·serde 태그·갱신 fold/거부·표시 규칙·태그)·access 알림 확장, application 단위 `render` +2·`digest` +1, 통합 `artifact_generated` +16(부분만 재렌더·바이트 보존, 다부분 원인과 무관 입력, 재공식화와 부분 기준 혼합, 소스 차단/누락 body, 권한 선행 replay·다른 digest, 전 단계 commit fault, 경합, 표시 권한·최신성·재변경, 원인 보존, 다른 사안/결정 불변), notifications +1, 공용 conformance `artifact_update`(memory·Turso·PG 통과), adapters `event_wire` +1·`legacy_identity` +1, server SSE 확장·`artifact_access` 확장, wire/web 단위 추가.
- 리뷰 후속(7.3): (1) 보존된 `Reviewed` 기준은 요청 재전송용으로 내부에 유지하되 해당 draft가 `SourceUnavailable`이면 부분·원인·개수 없이 고정 문장만 표시한다(web 테스트; e2e 보강은 보존 요청과 철회를 한 시나리오에 묶는 비용이 커서 하지 않았다). (2) 각 draft의 `Review needed`는 `pending`뿐 아니라 `impacts`가 남아 있으면 표시한다(최신이 아닌 draft 포함; web 테스트, e2e 배지 계산 동기화; 응용 쪽 근거는 `a_recorded_cause…` 테스트가 이미 이전 draft의 영향 유지를 고정). (3) 표시 없는(옛 인코딩) 부분이 하나라도 있으면 `judge`가 범위를 미확정으로 판정해 갱신·표시를 거부한다(응용 테스트). (4) 공식 표시도 본문 경계(`split_prd`)와 소비한 입력 본문 전체 로드를 검증하고 고정 문장으로 거부한다. 경계 문장 `The stored PRD draft text no longer has the template's section boundaries; generate a new PRD draft instead.`는 갱신에도 쓴다. (5) 부분을 지목하는 원인이 다른 공식 기록으로 렌더된 부분을 그 렌더 뒤에 닿으면 버리지 않고 미확정으로 남긴다(`unplaced`, 단위 테스트; 렌더 뒤의 원인은 올바르게 제외). (6) 영향 판단 실패 시에도 계보 판정으로 `pending`을 만들고 범위를 미확정으로 표시해 "갱신할 부분 없음"이라 말하지 않는다. (7) `update_wire`는 전체 함수(없으면 `diff_hidden`). (8) `check_regenerated`는 재렌더된 모든 부분이 같은 기준이며 그 공식 필드가 `Official decision` 부분과 같음을 요구한다(도메인 테스트). (9) draft가 없으면 `There is no PRD draft yet.`만 표시(web·e2e). (10) 갱신의 계보 합 한도 초과는 별도 고정 문장 `The updated PRD draft would exceed the lineage limit; generate a new PRD draft instead.`로 거절하고 도메인에서 계보·원인 예산 거절을 테스트했다(응용 통합 테스트는 한도에 이르는 복사 부분을 만들 수 없어 단위/도메인으로 갈음). (11)(12) 손상 본문·소스 철회 후 비교 숨김 응용 테스트 추가, (13) 낡은 expected는 `Conflict`, 앞선 base는 `Invalid`로 고정, 영향 판단 실패 시 `pending` 확인. (14) 공용 conformance `artifact_update`에 표시 후 재변경→새 draft(과거 표시 보존)를 추가했다. "관련성만 잃은 현재 구성원"의 replay는 멤버십에 관련 해제 동작이 없어(`Admit/Remove/Relate`뿐) 하네스에서 만들 수 없으므로 제거된 구성원의 `not found` replay로만 검증한다.

## Plan Change Log

- 2026-11-08: 리뷰 반영으로 옛 인코딩(표시 없는) draft의 범위를 미확정으로 취급하고, 갱신 한도 초과·본문 경계 불일치에 각각 고정 거절 문장을 두었다.
- 2026-11-08: `DraftGenerated`의 단일 기준을 바꾸지 않고 `DraftRecord`에 부분 기준 투영(`parts`/`origin`)을 추가해 모든 draft를 같은 모양으로 읽는다(기존 이벤트 바이트 불변).
- 2026-11-08: 갱신 이벤트에는 영향 원인을 숫자뿐인 `PartCauseKind`로 저장한다(7.2의 S-09 문장은 viewer별이라 저장하지 않음). 계획의 "원인 참조"는 이 형태로 구현했다.
- 2026-11-08: 7.2 `derive`를 부분별 기준으로 일반화하고 `ChangeTarget::{Invariant, ClientStatement}`를 계보 id로 부분에 연결하도록 확장했다(한 번에 생성된 draft에 대한 7.2 동작은 동일).
- 2026-11-08: 계획의 "기존 `read.rs::standing` 교체"는 `lineage_matches`에 부분별 `marked` 인자를 추가하고 `judge.rs::parts_current`로 비교를 옮겨 구현했다.

## Review Triage Log

- 독립 검토(`bmad-code-review` thorough; 구현자 sonnet-5.5와 다른 gpt-6.1-sol: edge-case-hunter·intent-alignment, glm-5.3: blind-hunter·verification-gap).
  - 수정: source unavailable 뒤 retained 기준의 부분·원인 노출 차단(web), 대체된 초안의 outstanding 영향으로 review-needed 배지 유지, 표식 없는 legacy 초안의 update·mark를 미확정으로 거절, mark의 본문 경계·소비 입력 읽기 검증, 재논의 원인이 부분에 귀속되지 않을 때 미확정 처리, 영향 평가 실패 시에도 pending을 lineage 판정에서 도출, `update_wire` 위치 인덱스 panic 제거, `check_regenerated` 공통 basis 검증, 초안 없음 문구, 갱신 한도 초과의 별도 고정 문장, 손상 본문 갱신 거절·base 숨김 diff·정확한 stale 오류·mark 이후 재변경 연속 테스트.
  - 부분 수용: 재논의 원인 귀속(#5)은 지적된 경로가 아니라 "원인보다 먼저 다른 공식 기록으로 렌더된 부분"만 미확정으로 추가.
  - 보류(`deferred-work.md`): `InputsChanged`의 구체 원인 부재, e2e 배지 helper 중복, 본문 복제 할당, `revise.rs::batch` 중복(7.12), 사전 After 미리보기 없음, 일부 e2e·시나리오 미구성.
- 게이트: 첫 실행에서 PG `topic-workbench.spec.ts:15`(기지의 전체 suite flake)와 Turso `client-relay-attention.spec.ts:122`(60초 `waitForResponse` 시간 초과)가 각 1회 실패했다. 두 스펙을 Turso에서 `--repeat-each=3`으로 12/12 통과시킨 뒤 e2e 두 단계를 재실행해 모두 통과했다.

## Design Notes

- 현재 저장 모델은 전체 body 하나와 단일 기준을 쓰므로, 부분을 새로 렌더해 전체 본문을 조합하는 것만으로는 과거 부분의 출처/현재성을 정확히 판정할 수 없다. 새 이벤트에 부분별 기준을 보존하고 과거 이벤트는 변경하지 않는다. 고정 템플릿 섹션 경계를 신뢰할 수 없는 과거 body는 추측해 자르지 않는다.
- 부분 영향이 미확정이면 무관 부분 바이트 보존과 빠진 영향의 안전성을 동시에 보장할 수 없다. 따라서 임의 전체 재생성이 아니라 명시적 미완료로 남긴다. 새 source 추가는 기존 lineage에 없더라도 현재 템플릿 입력 집합 비교로 감지한다.
- `Superseded`는 최신 버전이 아니라는 파생 표시이며 이전 공식 표시 이벤트의 삭제가 아니다. `Review needed`는 그것과 독립이며 공식 표시 이후 입력이 바뀌어도 과거의 표시 사실은 유지된다.

## Verification

구현자는 `local://impl-rules.md`의 target 환경·직렬 cargo 정책과 검증 규칙을 따른다. 구현 후 메인 검증자가 한 번 실행: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`, 관련 domain/application/wire/adapter/server/web 테스트, memory·PG·Turso 공용 conformance, fmt·clippy, 신규 browser 4건과 `artifact-prd`, `artifact-impact`, `ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus` 회귀 및 두 backend 전체 e2e. 기존 golden은 유지한다.

## USER-DECISION DEFAULTS

1. PRD 갱신은 현재 구성원 누구나 할 수 있고, 공식 표시는 현재 관련 구성원 누구나 자신이 검토했다고 명시한 특정 최신 버전에만 할 수 있다. 표시는 S-08 결정·합의·사실 검증이 아니다.
2. 최신 버전을 기준으로 확정 영향 부분만 현재 결정적 템플릿으로 다시 렌더하고 무관 부분의 바이트·lineage·부분 기준은 그대로 옮겨 새 초안을 만든다.
3. 엔트리 2의 명시 영향과 새 근거·조건부 가정·재공식화 등을 포착하는 실제 부분 입력 집합 비교를 결합한다. 범위 미확정이나 lineage 결손은 추측하지 않고 갱신·공식 표시를 보류한다.
4. 공식 표시는 최신 버전의 source가 읽히고 현재 미해결 영향이 없을 때만 허용한다. 새 버전이나 이후 입력 변경은 기존 공식 표시 사실을 삭제하지 않으며 각각 superseded 또는 review-needed를 함께 표시한다.
5. 새 부분 갱신과 공식 표시 이벤트를 기존 generated stream에 기록하고 본문은 ContentRef만 사용한다. 두 명령은 현재 행동 권한 확인 후 replay하며 현재 snapshot과 expected/All guard로 경합을 막는다.
6. diff는 기준과 새 버전의 인가된 부분 텍스트·원인·참조 버전을 보여 주며 어느 쪽 source라도 접근 불가면 전체 diff를 숨긴다. 안정 controller가 요청과 diff baseline을 함께 보존한다.
7. 기존 content-free `artifact` SSE를 재사용하며 새 attention·외부 알림은 없다. 신규 browser spec 4건을 더해 전체 52 specs / existing 51 specs / backend stack당 137 tests를 목표로 한다.

## Auto Run Result

- status: built. 기준 revision `208a562`.
- 게이트: fmt, clippy(workspace, s3, extract), workspace test 2303 passed, local/s3 blob, extraction, pg_ignored, conformance(memory/Turso/PG), xtask verify, wasm build/clippy, license 통과.
- e2e: PG 137 passed, Turso 137 passed(첫 실행의 각 1회 flake는 위 Review Triage Log 참고). README 기준 52 spec files / 51 `existing` / 137 tests per stack.
- 새 이벤트 2개(`PartsRegenerated`, `VersionOfficialMarked`), 새 golden 2개(`artifact_draft_parts_regenerated`, `artifact_version_official_marked`), 기존 golden 변경 없음.
- 리뷰: 구현자 sonnet-5.5와 다른 모델(gpt-6.1-sol, glm-5.3)의 `bmad-code-review` thorough. 보류 항목은 `deferred-work.md`.
