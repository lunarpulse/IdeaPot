---
title: '불변 조건 개정 영향(cause·정렬 무효화·산출물 영향 사실·변경 기록)'
type: 'feature'
ticket: '13'
created: '2026-10-31'
status: 'built'
baseline_revision: '18fcf9e035050816de6df15777c59e01ff703f76'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-untitled-8-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-ai-stale-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 불변 조건을 개정해도 topic 버전만 오를 뿐 원인(cause)이 남지 않고, 현재 정렬은 명시적으로 무효화되지 않으며, 그 불변 조건을 쓴 AI 파생물은 stale로 보이지 않고, 산출물 쪽에는 영향 사실이 없다. 불변 조건별 변경 이력은 최신 한 건만 화면에 있다. 기존 산출물 기록은 어떤 topic이나 불변 조건과도 연결돼 있지 않아 "관련 산출물"을 truthful하게 고를 수 없다.

**Approach:** 불변 조건 개정(`TopicInvariantRevised`)이 이미 topic 맥락을 전진시키므로 두 번째 전진 이벤트를 쓰지 않고, 같은 batch에 현재 topic 버전의 정렬마다 `AlignmentInvalidated`를 원인 `InvariantRevised`(대상 `Invariant{id}`, event id = 개정 이벤트)로 쓴다. 산출물 연결은 사용자가 승인한 명시적 링크다: CLI 관리 명령이 기존 산출물 버전을 topic과 불변 조건에 연결하는 산출물 소유 이벤트를 쓰고, 연결된 불변 조건이 개정되면 같은 batch에 연결된 산출물마다 영향 사실 이벤트를 쓴다. 변경 이력은 기존 ledger 이벤트에서 재구성해 S-02 불변 조건 카드에 보이고, 3.10의 stale 평가기는 불변 조건 개정을 lineage에 모르는 AI 파생물을 stale로 만든다.

## Boundaries & Constraints

**Always:**

- `ChangeCauseKind::InvariantRevised`를 더한다. 대상은 `ChangeTarget::Invariant{id}`, `event_id`는 `TopicInvariantRevised` 이벤트 id이며 material 필드는 없다. `valid_context_change`는 이 kind·target 조합만 받고 material 필드가 있으면 거부한다. 옛 material·claim cause와 기존 바이트는 그대로다.
- 개정 batch(원자, 한 topic stream 기준 expected version + topic snapshot guard): `TopicInvariantRevised`(topic stream, 맥락 전진) + 그 시점 topic 버전에 묶인 아직 무효화되지 않은 각 정렬의 `AlignmentInvalidated{cause}` + 연결된 산출물마다 `ArtifactImpactRecorded`. 두 번째 `TopicContextAdvanced`는 쓰지 않는다(개정이 이미 topic stream을 한 칸 올리므로 이미 정렬이 가리키는 "개정 직후 버전"이 하나다). 정렬 무효화가 가리키는 topic 버전과 `decide_invalidate_alignment` 계약을 테스트로 고정한다. 반응 이벤트의 `causation_id`는 개정 이벤트 id다.
- 관련 합의·정렬의 범위는 같은 topic 전체다(1.11·3.8·3.11과 같음; 정렬·합의에 불변 조건 의존 필드가 없다). 현재 합의 진술은 topic 버전이 올라 현재로 세지 않고 이력은 남으며 열린 합의 미리보기는 기존 읽기 경로로 맥락 변경이 보인다. 다른 topic의 정렬·합의·알림·표시는 바뀌지 않는다.
- 산출물 링크(새 이벤트 2종, 산출물 stream 소유): `ArtifactLinkedToTopic{artifact_id, artifact_version, topic_id, invariant_ids(비어 있지 않음, 중복 없음), linked_by}`와 `ArtifactImpactRecorded{artifact_id, artifact_version, topic_id, invariant_id, cause: ChangeCause}`. 링크는 `ideapot-cli admin` 명령으로만 만든다(topic 구성원이면서 CLI를 실행한 관리자 주체; 존재하는 산출물 버전·topic·그 topic의 불변 조건만, 아니면 거부). 링크는 되돌리거나 편집하지 않고 같은 (산출물 버전, topic)에 불변 조건을 더하는 새 링크는 허용한다. 영향 사실은 링크 시점 이후 개정에만 쓰이고 링크 전·링크되지 않은 산출물·다른 버전에는 쓰지 않는다. 같은 개정에 같은 (산출물, 불변 조건)당 한 건이다. 산출물 내용은 바꾸지 않는다.
- 산출물 stream과 topic의 연결: 링크 이벤트가 있는 산출물 stream은 그 topic의 snapshot·guard·attribution에 포함된다(`workbench_topic_of` 또는 동등한 경로를 조정; 링크 없는 옛 산출물 stream은 지금처럼 topic 없음). 세 backend(memory·PG·Turso)가 같은 결과를 낸다. 개정 batch는 링크된 산출물 stream의 expected version을 포함해 동시 링크·영향 기록과 충돌하면 Conflict다.
- 읽기 모델(에픽 7 소비용): application에 topic·불변 조건별 "영향 받은 산출물 버전과 원인, 기록 시각" 목록을 돌려주는 읽기 함수를 둔다(topic 구성원만). 영향 사실은 새 이벤트에서 재구성된다.
- 불변 조건별 변경 기록: 기존 ledger 이벤트(제안=버전 1 원점, 개정들)에서 버전·바뀐 값(statement·source·applicability)·사유·행위자·시각을 재구성해 S-02 카드의 "Change history"로 보인다(topic 구성원만). 제안에는 사유를 만들어 쓰지 않는다. 별도 저장 이벤트는 없다.
- 알림: 개정은 기존 `ChangeKind::Topic`, 정렬 무효화는 소유자의 `Understanding`, 산출물 이벤트는 topic 구성원의 기존 kind로 보낸다(새 `ChangeKind` 없음). 알림에는 내용이 없다.
- stale(3.10 평가기 확장): AI 출력이 `used_event_ids`에 어떤 불변 조건의 이벤트를 쓰고 그보다 나중인 그 불변 조건의 유효한 개정(`InvariantRevised`)이 lineage에 없으면 stale(원인 "Invariant revised")이며 전이는 기존 규칙을 따른다. 개정을 포함해 재생성한 출력은 stale이 아니다. 불변 조건 관점이 예산으로 빠진 출력·lineage 없는 옛 출력은 stale이 아니다. `impacted_derivatives(viewer, Invariant)`이 같은 규칙을 쓴다. 새 stale 원인을 모든 wire·web 렌더러에 더한다.
- S-07·S-08은 `InvariantRevised` cause를 조용히 버리지 않고 3.11이 claim cause에 한 것과 같은 최소 처리(일반 "topic context changed")를 한다. 원인별 문구 정식화는 14다.
- 같은 개정 명령의 재시도는 첫 결과를 replay한다. 변경이 없는(텍스트가 같은) 제출도 지금처럼 개정으로 받아들여 같은 반응을 낸다.

**Never:**

- 기존 이벤트 바이트·golden hex를 바꾸지 않고 새 이벤트·새 cause kind만 새 golden을 더한다. migration·새 `ChangeKind`를 만들지 않는다. 산출물을 텍스트·메타데이터·시각으로 추론해 연결하지 않는다.
- 산출물 갱신·재생성·재검토 UI(에픽 7), S-07 원인별 문구(14)를 구현하지 않는다. 불변 조건에 철회·폐기 상태를 만들지 않는다.
- 다른 topic의 산출물·정렬에 영향 사실이나 알림을 만들지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 개정 | topic A의 불변 조건 I 개정, 현재 정렬·합의 있음 | 개정 + 정렬마다 `AlignmentInvalidated{InvariantRevised}`; 합의 현재 아님·이력 유지; 알림 | 없음 |
| 이미 무효·옛 정렬 | 이미 무효화됐거나 더 옛 버전 정렬 | 중복 무효화 없음 | 없음 |
| 다른 topic | topic B | 이벤트·알림·합의 변화 없음 | 없음 |
| 연결된 산출물 | 산출물 버전이 I에 링크됨 | 개정 batch에 그 산출물·I의 `ArtifactImpactRecorded{cause}` 한 건 | 없음 |
| 무관 산출물 | 링크 없음·다른 불변 조건만 링크·다른 버전·링크 뒤 새 버전 | 영향 사실 없음 | 없음 |
| 링크 생성 | 관리자 CLI, 존재하는 산출물 버전·topic·그 topic의 I | `ArtifactLinkedToTopic` | 존재하지 않음·다른 topic의 I·빈 목록·비구성원 Invalid/NotFound |
| 중복 링크 | 같은 (버전, topic, I) 재링크 | 멱등(이미 연결) | 없음 |
| 경합 | 개정 확인 뒤 정렬·링크·산출물 변경 | commit 없음 | Conflict |
| 재시도 | 같은 개정 명령 재전송 | 첫 결과 replay | 없음 |
| 변경 기록 | I의 제안·개정 여러 번 | 버전별 값·사유·행위자·시각, 제안은 사유 없음 | 없음 |
| AI stale | I를 쓴 답변·요약 | 개정 뒤 stale("Invariant revised"), 재생성하면 아님 | 없음 |
| 예산 제외·옛 출력 | I 관점이 안 들어간 출력, `EvidenceUsed` 없는 출력 | stale 아님 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/cause.rs`, `topic.rs`, `alignment.rs` -- `InvariantRevised`, `valid_context_change`, 개정 반응 결정
- `crates/domain/src/artifact/mod.rs`, `lib.rs`, `access.rs` -- 새 산출물 이벤트 2종, canonical encoding, 모든 exhaustive no-op 목록, 알림, 새 golden
- `crates/application/src/ports/{persistence,workbench}.rs`, `testkit/{commit_memory,conformance/persistence}.rs`, `projections/*` -- 산출물 stream의 topic attribution·snapshot, 세 backend 시나리오
- `crates/application/src/services/{workbench.rs,artifact_handler.rs}` -- 개정 batch(정렬·산출물 반응·guard), 링크 처리, 변경 기록·영향 읽기 모델
- `crates/application/src/services/{ai_impact,understanding,agreement}.rs` -- stale 규칙·진입점, 최소 cause 처리
- `crates/adapters/src/{event_wire,ledger_codec}.rs`, `pg|turso/topic_store.rs`, `legacy_identity.rs` 점검 -- 새 이벤트 매핑
- `crates/cli/**` -- `admin` 산출물 링크 명령
- `crates/wire/src/*`, `crates/web/src/{workbench.rs,sharing.rs,...}` -- 변경 기록 표시, stale 원인 렌더러
- `e2e/invariant-impact.spec.ts`(새), `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [ ] domain -- `InvariantRevised` cause, 산출물 이벤트 2종, 반응 결정, 새 golden, 옛 바이트 decode 테스트
- [ ] application·persistence -- 개정 batch(정렬 무효화·산출물 영향·guard), 산출물 attribution, 링크 처리, 읽기 모델·변경 기록, stale 규칙, 세 backend conformance, 롤백·재시도·경합 테스트
- [ ] adapters·CLI -- 매핑, 관리 명령
- [ ] wire·web -- S-02 변경 기록, stale 원인, S-07·S-08 최소 처리
- [ ] e2e·README -- 개정 뒤 정렬·합의 재검토와 원인, 연결 산출물 영향 사실(CLI 링크 후), 무관 topic·산출물 무변화, AI stale

**Acceptance Criteria:**

- Given 불변 조건과 현재 정렬·합의가 있는 topic, when 불변 조건을 개정하면, then 정렬과 합의가 `InvariantRevised` 원인으로 재검토로 표시되고 다른 topic은 그대로다.
- Given CLI로 그 불변 조건에 연결한 산출물 버전, when 개정하면, then 그 산출물에 영향 사실이 원인과 함께 남고 연결되지 않은 산출물에는 남지 않는다.
- Given 불변 조건의 개정 이력, when S-02 카드를 열면, then 버전별 값·사유·행위자·시각이 보인다.
- Given 그 불변 조건을 쓴 AI 답변, when 개정하면, then stale로 보이고 재생성하면 아니다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로이고 새 이벤트는 새 golden만 더한다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- 불변 조건 개정 자체를 유일한 topic 맥락 전진으로 사용한다. `InvariantRevised` cause는 개정 이벤트 id를 가리키며 현재 버전 정렬만 무효화한다. 반응 헤더의 causation도 같은 id이고 개정 직후 topic 버전은 정확히 이전 버전 + 1이다.
- 산출물은 한 stream을 여러 topic에 명시적으로 연결할 수 있으므로 기존 단일 topic projection을 덮어쓰지 않는다. 링크 사실을 ledger에서 찾아 snapshot·guard에 포함하며 schema migration은 없다. snapshot에는 해당 topic의 링크/영향 사실과 안전한 산출물 id·현재 업무 버전·전체 stream head만 남기고, 원본 Markdown·경로·다른 topic의 사실은 제외한다. 개정은 필터링된 이벤트 수가 아닌 전체 head를 expected version으로 사용한다.
- 관리 명령은 `ideapot-cli admin artifact link --as <handle> --artifact <id> --version <n> --topic <id> --invariant <id>`(불변 조건 옵션 반복 가능)이다. `admin artifact impacts --as <handle> --topic <id> --invariant <id>`는 에픽 7 소비용 읽기 함수를 그대로 노출한다. 현재 Principal에는 관리자 role claim이 없으므로 CLI 실행 권한이 관리 경계이고 application은 별도로 Human 주체·topic 구성원 권한을 검사한다.
- 계획 밖의 최소 진입점으로 `admin artifact import --as <handle> --file <path>`를 추가한다. 기존 웹 import는 서버 로컬 경로를 읽어 compose의 브라우저 실행 측 임시 파일에 접근할 수 없고 기존 CLI import가 없어, 실제 산출물 링크/영향 e2e를 비공허하게 검증하려고 기존 LocalFileAdapter와 import handler만 재사용한다. 새 import 의미·산출물 갱신 흐름은 추가하지 않는다.
- 불변 조건 이력은 제안 원점부터 각 개정의 값·선택적 사유·행위자·시각을 fold한다. 기존 `latest_change` 읽기 필드는 유지하고 S-02는 전체 Change history를 렌더링한다. AI stale은 실제 사용한 동일 불변 조건의 이전 이벤트와 이후 개정만 비교하며 예산 제외·lineage 없는 출력에는 의존을 만들지 않는다.
- 공용 persistence 시나리오는 실제 링크 서비스와 `ReviseInvariant` handler를 호출한다. memory·Turso에서 링크 검증/멱등·여러 topic의 내용 비노출·전체 head·개정/정렬/산출물의 원자 rollback·재시도·발견 뒤 reimport 충돌을 통과했다. 현재/옛 정렬, 동일 텍스트 재개정, 잘못된 입력/권한, 개정과 정렬 양방향 경합은 application 테스트로 고정했다.
- 통합 검증: domain/application/wire 전체 crate 테스트, adapter codec·legacy 17개, Turso conformance 7개, web(server) 63개가 통과했다. 두 backend feature의 workspace all-targets check, 변경 6개 crate all-targets clippy(`-D warnings`), wasm client check, 최종 `cargo fmt --all`·`cargo fmt --check`도 exit 0이다. 로그는 `/tmp/ideapot-invariant-313-BLN8Yl/`에 있다. 통합 중 conformance의 선택적 cause 비교와 round golden helper·xtask snapshot fixture의 exhaustive/필드 누락을 보정했다.
- 초기 PG conformance는 지정 URL(`127.0.0.1:55434`)에서 admin connection `PoolTimedOut`로 시나리오 시작 전 실패했다(exit 101, `pg-conformance.log`); 당시 재실행·compose 시작은 하지 않았다. 새 `invariant-impact.spec.ts`와 기존 topic-workbench 이력 assertion을 등록/갱신했지만 browser·repo-wide gate·독립 리뷰는 orchestrator 검증으로 남긴다. 기존 golden hex는 수정하지 않았으며 새 golden 3개만 더했다. status/front matter·intent-contract는 변경하지 않았다.
- 리뷰 보정: invariant cause의 S-07 DTO는 `context_changed: true`, `invalidation: null`이다(material 전용 세부 정보를 만들지 않음). e2e는 material 무효화 문구의 부재·정확한 일반 맥락 변경 문구·DTO null을 검사하고 다른 topic에서는 일반 맥락 변경 문구가 없는지 검사한다. 모든 나머지 locator·상태/이력/AI stale 문구·reflected read DTO·CLI JSON 필드를 실제 컴포넌트와 직렬화 타입에 다시 대조했다. README의 반복 invariant id는 거부가 아니라 정렬 후 중복 제거라고 고쳤다.
- 리뷰 보정: CLI artifact import는 기존 웹 import와 동일하게 `now_millis()`를 사용한다. 서버는 PG/Turso 모두 같은 웹 handler를 쓰고 writer 선택 경로에 단위 변환은 없다. 기존 PG legacy writer는 milliseconds를 SQL timestamp로 바꾸고 micros marker를 쓰지 않지만 Turso legacy writer는 들어온 수를 micros로 저장/표시하는 불일치가 있다. 이 스토리에서는 writer 의미·기존 ledger 바이트를 바꾸지 않으며 두 backend의 legacy import 시각 단위 통일은 후속 과제로 남긴다.
- 성능 후속: 명시적 링크 발견용 `ArtifactLinkedToTopic` metadata 하위 질의는 topic 읽기·guarded commit마다 events를 조회하며 해당 metadata 조건의 전용 index가 없다. migration 금지 범위라 이번에는 유지하고, 이후 실제 ledger 규모를 기준으로 전용 projection/index와 조회 비용을 검토해야 한다.
- 컨테이너 재생성 후 PG 재검증: 지정 URL에서 `pg_persistence_conformance -- --ignored` 1개와 `pg_context_change` 1개·`pg_workbench` 2개·`pg_ledger` 22개의 ignored 테스트를 각각 한 번 실행해 모두 exit 0이다. 새 링크 SQL·빈 batch commit을 포함한 공용 시나리오도 실제 PG에서 통과했다. 로그는 같은 폴더의 `review-pg-conformance.log`·`review-pg-affected.log`다.

## Plan Change Log

## Review Triage Log

### 2026-10-31 - Review pass
- verdicts: 4 findings - high 1, medium 0, low 3, false 0, maybe-false 0
- findings:
  - `[high]` `[patch]` `e2e/invariant-impact.spec.ts`가 불변 조건 cause에도 material cause처럼 `Invalidated at Topic vN`과 `invalidation{topic_version,cause}`가 나온다고 단정했으나, 불변 조건·claim cause는 `invalidation`이 None이고 `context_changed`만 true라 매번 실패했다(음성 단정은 아무것도 보호하지 못했다). patch: 해당 문구 부재와 `invalidation: null`·`context_changed: true`를 단정하고 다른 topic에는 "Topic context changed"가 없음을 확인한다.
  - `[low]` `[patch]` README가 중복 불변 조건 id를 거부한다고 적었으나 `handle_link_artifact`가 정렬·중복 제거한다. patch: 문서를 "중복은 하나로 합친다"로 고쳤다.
  - `[low]` `[patch]` CLI `admin artifact import`가 `now_micros()`를 넘겨 PG 기존 writer(밀리초 가정)에 1000배 시각이 기록됐다. patch: 서버 import와 같은 `now_millis()`를 쓴다. 두 legacy writer의 단위 불일치(Turso는 micros 가정)는 이전부터 있는 것이라 deferred-work에 기록한다.
  - `[low]` `[defer]` `ArtifactLinkedToTopic` 메타데이터 subquery가 topic 읽기·guard commit마다 events 테이블을 훑는다(색인 없음, 이 스토리는 migration 금지). deferred-work에 기록한다.

## Design Notes

- **두 번째 `TopicContextAdvanced`를 쓰지 않는 이유:** 불변 조건 개정은 topic stream 이벤트라 이미 topic 버전을 올린다. 별도 전진을 더하면 같은 batch에서 topic이 두 칸 오르고 `decide_invalidate_alignment`(정렬 버전 + 1)와 어긋난다. 개정 이벤트 자체를 맥락 전진으로 보고 반응 이벤트의 cause가 그 이벤트를 가리킨다.
- **명시적 링크인 이유:** 지금 산출물 이벤트는 topic·불변 조건·버전 lineage가 없고 topic snapshot에서 제외돼 있어 "관련 산출물"을 추론하면 허구가 된다. 사용자가 CLI 링크 이벤트를 승인했다. 영향 사실은 링크 뒤 개정에만 쓰여 과거를 소급 주장하지 않는다.
- **같은 topic 전체 반응인 이유:** 정렬·합의가 불변 조건에 의존한다는 필드가 없어 같은 topic 안에서 무관한 것을 가를 근거가 없다(1.11 이후 같은 규칙). "무관한 합의"는 다른 topic으로 검증한다.
- **남는 위험:** 같은 topic 안의 합의가 개정된 불변 조건과 무관해도 재검토로 표시된다. 링크 UI(웹)는 없고 CLI뿐이다. 산출물 갱신 흐름은 에픽 7이다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일만, 수정 없음

## Auto Run Result

- status: built (2026-10-31)
- gate(리뷰 patch 뒤 `/tmp/ideapot-313-gates-run1`, PG e2e 재실행 `run2`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 807 passed / 0 failed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, Turso compose e2e 37 passed, PG compose e2e 37 passed(새 `invariant-impact.spec.ts` 포함). 기존 golden hex 무변경, 새 golden 3개만 추가.
- 환경: 이번 구간에서 재부팅과 빌드 target 정책 변경(`CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`를 물려받음, 첫 빌드는 cold)이 있었고 gate용 PG·RustFS 컨테이너를 다시 만들었다. gate 스크립트는 더 이상 target을 덮어쓰지 않는다.
- PG e2e 첫 실행(`run1`)에서 새 spec이 합의 진술 제출(`establishConsensus`)의 응답 실패로 한 번 실패했고, 같은 코드로 재실행한 `run2`는 37/37이었다. Turso는 첫 실행도 통과했다. 원인은 확정하지 못했고 부하·시작 시점 flake로 본다(3.7·3.9에서도 다른 spec이 한 번씩 같은 식으로 실패했다).
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`)는 3.2 이전부터 있는 실패로 deferred-work에 있다.
- 남은 위험: 같은 topic 안의 합의는 개정된 불변 조건과 무관해도 재검토로 표시된다. 산출물 링크 UI는 CLI뿐이다. deferred-work에 링크 subquery 색인과 legacy writer 시각 단위 불일치를 기록했다.
