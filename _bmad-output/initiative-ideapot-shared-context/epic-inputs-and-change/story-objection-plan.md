---
title: '근거 이의 기록과 반론 해소(정정 cause와 stale trigger)'
type: 'feature'
ticket: '11'
created: '2026-10-30'
status: 'built'
baseline_revision: '1ad982a6695789d851db6c2479b937487e2b7d78'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-untitled-8-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-ai-stale-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 구성원은 검증된 사실이나 조건부 가정을 포함한 주장에 근거를 들어 이의를 제기할 수 없다. 기존 `Disputes` 관계는 두 주장 사이의 항상 "미해결" 관계라 이의의 상태·행위자·사유·입장을 유지한 사실을 남기지 못한다. 이의가 받아들여져도 주장이 정정됐다는 원인(cause), 정렬·합의 재검토, 그 주장을 쓴 AI 파생물의 stale이 이어지지 않는다.

**Approach:** claim 모듈에 이의마다 하나의 stream을 두고 `ObjectionRaised`, `ObjectionPositionMaintained`, `ObjectionResolved` 세 이벤트를 더한다. 상태는 검토 중 → 수용·미해결·기각이다. 수용은 확인된 근거와 검토 결과를 담은 `ReviewClaim`(`ClaimReviewed`)과 같은 batch로만 기록되고, 근거가 모든 구성원에게 보일 때만 topic 맥락 전진·정렬 무효화(원인 `ClaimCorrected`)가 이어진다. 3.10의 읽기 시점 stale 평가기가 정정 이벤트를 모르는 파생물을 stale로 표시한다. 이의·상태·행위자·알려진 사유는 S-06 주장 카드에 관계 목록과 구분해 보이며 12가 쓸 수 있는 보는 사람별 읽기 모델로 남긴다.

## Boundaries & Constraints

**Always:**

- 이의 대상은 같은 topic의 주장 하나(보고 있던 claim version 포함)이고, 선택적으로 그 주장이 현재 인용한 자료 버전 하나다. 이의 제기·입장 표명·해소는 그 주장을 볼 수 있는 topic 구성원이 한다(`ReviewClaim`과 같은 권한). 행위자는 인증된 주체다. 사유·알려진 이유 본문은 `ContentRef`다. 별도 판정자를 두지 않으며 결과를 팀 합의로 표시하지 않는다.
- 이의 상태: `Reviewing`(제기 때), 해소는 `Accepted` | `Unresolved` | `Rejected`. `Unresolved`는 나중에 `Accepted`·`Rejected`로 해소할 수 있고 `Accepted`·`Rejected`는 되돌릴 수 없다. 해소마다 행위자와 알려진 이유(선택)를 남긴다. 이유가 없으면 "No reason recorded"로 보이며 동기·이유를 생성하거나 추정하지 않는다. 같은 주장에 서로 다른 이의 여러 개를 허용하고 정확히 같은 명령의 재시도만 첫 결과를 replay한다.
- 입장 유지: 구성원이 이의에 대해 "입장을 유지한다"고 명시한 사실(행위자, 선택적 알려진 이유)만 기록한다. 사람당 이의당 한 번이며 침묵이나 기각에서 추론하지 않는다.
- 수용은 하나의 원자 batch다: 이의 stream의 `ObjectionResolved{Accepted, review_event_id}`, 주장 stream의 `ClaimReviewed`, 그리고 반응. 수용에는 지금 읽을 수 있고 인용 가능한(미확인·철회·접근 상실이 아닌) 근거 하나 이상과 비지 않은 검토 결과가 필요하다(결과 상태가 확인된 사실이 아니어도 필요하다). 검토 검증은 기존 `claim::decide_review`와 workbench 인용 검사를 그대로 쓰며 이전 상태는 이력으로 남는다. 정정은 상태·근거·조건·검토 결과의 정정이다(주장 본문은 바꾸지 않는다).
- 반응(수용만): 수용에 쓴 모든 새 근거 자료가 `TopicMembers` 대상일 때만 3.8의 공개 반응 범위를 쓴다 — `TopicContextAdvanced`와 현재 topic version의 `AlignmentInvalidated`를 같은 batch에 쓰고 열린 합의 미리보기는 기존 읽기 경로로 맥락 변경이 표시된다. 새 `ChangeCauseKind::ClaimCorrected`, 대상 `ChangeTarget::Claim{id}`, `event_id` = 그 `ClaimReviewed` 이벤트 id이며 material 필드는 없다. 등록자 전용·직접 공유 자료를 근거로 한 수용은 거부한다("Use evidence that every topic member can see to accept an objection"). 기각·미해결·입장 유지·제기는 `ClaimReviewed`·topic 전진·정렬 무효화를 쓰지 않는다.
- 숨은 근거 보호: 이의의 인용 대상이 보는 사람에게 보이지 않으면 id·제목을 주지 않고 claim 카드의 기존 방식("N cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal")처럼 개수만 보인다. 이의 존재와 사유 본문은 topic 구성원에게 보인다(제기 전에 이 대상을 폼이 명시한다).
- stale(3.10 평가기 확장): 파생물이 쓴 주장 C의 이벤트보다 나중인, 보는 사람이 볼 수 있는 `ClaimReviewed`로서 `ClaimCorrected` cause를 가진 정정 이벤트가 그 파생물의 lineage(`used_event_ids`)에 없으면 stale(원인 "Claim corrected after an objection")이고 전이는 기존 규칙을 따른다. 주장의 최신 이벤트를 쓴 재생성 파생물은 정정 이벤트를 포함하므로 stale이 아니다. `impacted_derivatives(viewer, Claim)`이 같은 규칙을 쓴다. 새 stale 원인을 모든 wire·web 렌더러에 더한다.
- 알림: 이의 이벤트는 기존 `ChangeKind::Claim`으로, 수용의 `TopicContextAdvanced`는 기존 `Topic`으로 topic 구성원에게 간다(새 `ChangeKind` 없음). 알림에는 내용이 없다.
- AD-3/AD-6: 이의는 claim 모듈의 이벤트이고 반응은 topic·alignment 소유 모듈이 같은 batch에 쓴다. 이의 stream·주장 stream·인용 자료 stream·topic snapshot guard로 경합을 원자적으로 막는다. 세 backend(memory·PG·Turso)가 같은 결과를 낸다.
- S-06 표시: 주장 카드에 이의 목록(상태, 제기자와 시각, 대상 인용, 사유, 해소자·알려진 이유, 입장을 유지한 사람), 수용된 이의에는 "Corrected after objection: Uncertainty → Verified fact; result …"와 이전 상태 이력 링크를 보인다. 관계 목록(`Disputes`)과 시각적으로 구분한다. 폼은 대상과 대상 범위("Topic members")를 제출 전에 보인다.
- 12를 위해 application에 보는 사람별 이의 읽기 모델(이의 id, 상태, 사유·이유의 `ContentRef`, 이벤트 id, 대상 주장·인용)을 둔다. AI 맥락 반영은 12다.

**Never:**

- 기존 `Disputes` 관계의 의미·바이트를 바꾸지 않는다. 기존 golden hex와 기존 이벤트 바이트를 바꾸지 않는다(새 이벤트·새 cause kind만 새 golden). migration·새 `ChangeKind`를 만들지 않는다.
- 수용 없이 주장을 정정하거나 stale·topic 전진을 일으키지 않는다. 기각·유지·미해결로 알려지지 않은 동기·사유를 생성하지 않는다.
- AI 응답(12), 불변 조건 영향(13), S-07 사유 문구 정식화(14)를 구현하지 않는다. S-07·S-08은 claim cause를 조용히 버리지 않는 최소 처리(일반 "topic context changed" 표시)만 한다.
- 주장 본문 정정 이벤트를 만들지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 이의 제기 | topic 구성원, 보이는 주장·(선택) 현재 인용 자료 버전, 사유 | `ObjectionRaised` → `Reviewing`; 정정·stale·topic 전진 없음 | 없음 |
| 숨은 대상 | 볼 수 없는 주장·인용, 다른 topic | commit 없음 | NotFound(존재 비노출) |
| 빈 사유 | 사유 공백 | commit 없음 | Invalid |
| 중복 | 같은 주장에 서로 다른 이의 | 각각 별도 id로 기록 | 없음 |
| 입장 유지 | 구성원이 한 번 표명(사유 선택) | `ObjectionPositionMaintained`; 사유 없으면 "No reason recorded" | 같은 사람 재표명 Invalid |
| 수용 | 읽을 수 있는 모든 구성원 공개 근거 + 검토 결과 + 새 상태 | `ClaimReviewed` + `ObjectionResolved(Accepted)` + `TopicContextAdvanced{ClaimCorrected}` + `AlignmentInvalidated`; 이전 상태 이력; 파생물 stale | 없음 |
| 수용(근거 없음·결과 없음) | 근거 0개 또는 결과 공백 | commit 없음 | Invalid |
| 수용(비공개 근거) | 등록자 전용·직접 공유 근거 | commit 없음 | Invalid: "Use evidence that every topic member can see to accept an objection" |
| 기각·미해결 | 해소자, 선택적 알려진 이유 | `ObjectionResolved`만; 주장·topic 변화 없음 | 없음 |
| 해소 후 | `Accepted`·`Rejected` 이의의 재해소 | commit 없음 | Invalid |
| 경합 | 해소 확인 뒤 주장·인용·이의가 바뀜 | commit 없음 | Conflict |
| 재시도 | 같은 명령 재전송 | 첫 결과 replay | 없음 |
| 숨은 인용 viewer | 대상 자료를 못 보는 구성원 | 개수와 "limit of independent review" 문구만 | 없음 |
| stale | 정정 전 주장 이벤트를 쓴 AI 답변·요약 | 정정 후 stale("Claim corrected after an objection"); 재생성하면 stale 아님 | 없음 |
| 무관 topic | 다른 topic | 변화 없음 | 없음 |
| 옛 데이터 | 기존 ledger·golden | 그대로 decode | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/claim.rs`(또는 `objection.rs`), `lib.rs` -- 이의 이벤트 3종·결정·fold, `DomainEvent`·canonical encoding, 모든 exhaustive no-op 목록
- `crates/domain/src/cause.rs`, `topic.rs`, `alignment.rs` -- `ClaimCorrected` kind, claim cause 검증(material 필드 없음), 기존 material 검증 유지
- `crates/domain/src/access.rs` -- 알림(이의 이벤트 → Claim), claim cause 반응
- `crates/application/src/services/workbench.rs` -- Fold(이의), action 3종, 수용 batch(검토 + 해소 + 반응), guard, 이의 읽기 모델(보는 사람별), 숨은 인용 개수
- `crates/application/src/services/ai_impact.rs`, `context_assembler.rs`(읽기 모델 노출만) -- 정정 stale 규칙, 새 원인
- `crates/application/src/services/{agreement,understanding}.rs` -- claim cause를 버리지 않는 최소 표시
- `crates/application/src/{ports/persistence.rs,testkit/commit_memory.rs,testkit/conformance/persistence.rs,projections/*,services/{anchoring,round_opening}.rs}` -- attribution, 세 backend 시나리오
- `crates/adapters/src/{event_wire.rs,ledger_codec.rs,pg/topic_store.rs,turso/topic_store.rs}`, `crates/adapters/tests/*` -- 변형 매핑
- `crates/wire/src/{workbench.rs,lib.rs}`, `crates/web/src/{workbench.rs,sharing.rs}` -- action·읽기 모델·stale 원인·S-06 폼과 목록
- `e2e/objection.spec.ts`(새), `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [x] domain -- 이의 이벤트·상태 기계, `ClaimCorrected` cause와 검증, 새 golden, 옛 바이트 decode 테스트
- [x] application -- action 3종, 수용 원자 batch와 반응, 숨은 인용 개수·읽기 모델, stale 규칙·진입점, 롤백·재시도·경합 테스트, 숨은 근거 짝지은 세계 테스트
- [x] adapters·testkit -- 매핑, attribution, 세 backend conformance 시나리오
- [x] wire·web -- S-06 이의 폼·목록·수용 흐름, stale 원인 렌더링, 오류 매핑
- [x] e2e·README -- 제기·입장 유지·기각·수용(정정·이전 상태·알림·stale), 숨은 근거, 다른 topic 무변화

**Acceptance Criteria:**

- Given 주장과 이의 기록, when 확인된 근거와 검토 결과로 수용하면, then 주장이 정정되고 이전 상태가 보이며 `ClaimCorrected` 원인으로 현재 정렬·합의가 재검토로 표시되고 구성원 알림과 그 주장을 쓴 AI 파생물의 stale이 이어진다.
- Given 이의, when 기각·미해결·입장 유지를 기록하면, then 상태·행위자·알려진 이유만 남고 주장·topic·파생물은 바뀌지 않으며 이유가 없으면 "No reason recorded"다.
- Given 보이지 않는 근거를 인용한 주장, when 다른 구성원이 이의 목록을 보면, then 인용 id·제목은 없고 개수와 "a limit of independent review, not a rebuttal"만 보이며 비공개 근거로는 수용할 수 없다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로 encode·decode된다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- 이의는 claim 모듈의 독립 stream이며 순수 결정 함수는 이벤트 형태의 입력과 별도 `ObjectionError`를 쓴다. claim의 본문/검토 version과 이의 stream version은 섞지 않는다. 명시적 입장 유지는 해소 후에도 사람당 한 번 기록할 수 있다(계약은 최종 해소의 재해소만 금지).
- 수용의 첫 이벤트는 기존 `ClaimReviewed`이고 그 id를 해소의 `review_event_id`와 `ClaimCorrected` cause가 함께 가리킨다. 해소·topic 전진·현재 정렬 무효화와 모든 본문 쓰기는 한 batch다. 세 이의 명령 모두 topic snapshot guard를 쓰며 주장·대상 인용·확인 근거·이의·반응 stream의 버전을 지킨다.
- 일반 `ReviewClaim`과 같이 보는 사람이 읽지 못하는 기존 인용은 지우지 않고 보존한다. 새로 제출한 확인 근거는 하나 이상이며 모두 `TopicMembers`여야 한다. 직접 공유로 읽을 수 있어도 등록자 전용 자료는 수용 근거로 거부한다.
- 3.12용 `TopicWorkbenchService::objections(viewer, topic)`은 사유·알려진 이유의 `ContentRef`, 각 이벤트 id·시각·행위자·상태를 제공한다. 인용 대상은 조회 마지막 권한 확인까지 걸러 id/제목 대신 접근 불가 개수만 남긴다. 이번 스토리는 AI의 이의 응답/맥락 반영을 추가하지 않는다.
- 공용 persistence 시나리오는 기존 `persistence::run`에 등록해 memory·PG·Turso가 같은 수용 batch·이의 attribution·재시도·충돌을 검사한다. 정정은 topic 목록 projection 행을 새로 INSERT하지 않으므로 INSERT 전용 `ProjectionUpdate` fault 대신 실제 쓰는 content/event/idempotency/commit 네 단계의 rollback을 검사한다.
- stale 평가는 구성원 권한·claim target·실제 `ClaimReviewed` source와 ledger 순서를 확인한 `ClaimCorrected`만 쓴다. Claim 영향 진입점도 같은 정정/lineage 규칙을 쓰므로 3.10의 단순 의존 목록 테스트는 정정 없는 경우 빈 집합으로 바꿨다. 새 정정을 아는 재생성은 fresh이고 기존 전이·서버 사용 차단을 재사용한다. AI/공유의 기존 topic·claim version guard가 수용 경합을 이미 막아 guard API는 늘리지 않았다.
- S-07은 추가 읽기 필드 `context_changed`로, S-08은 기존 일반 맥락 변경 표시로 material 필드 없는 claim cause를 보존한다. 구체적인 정정 원인 문구 정식화는 3.14에 남긴다.
- 새 정적 golden은 이의 3종과 claim-cause topic/alignment 반응 2종만 추가했다. `Disputes`·기존 golden·이벤트 바이트·migration·`ChangeKind`는 바꾸지 않았다. 새 review/cause 참조는 UUID 이전 후에 도입돼 legacy numeric 표현이 없으며, 현재 UUID와 혼합 ledger 참조 보존 테스트를 넣었다.
- 지정 검증은 모두 통과했다: domain 189개(기존 golden 포함), application 136개(새 이의 11·영향 4·memory conformance 포함), wire 38개, web(server) 59개, adapter codec/legacy 18개, PG conformance 1개·Turso conformance 7개. 두 backend feature의 workspace all-targets check, 변경 5개 crate all-targets clippy(`-D warnings`), web wasm check, fmt check도 통과했다. 명령·결과 로그는 `/tmp/ideapot-objection-311-OrIJt0/`에 있다. 단순 action round-trip 테스트는 남기지 않고 옛 claim JSON 바이트 호환 테스트만 유지했다.
- 통합 검사에서 conformance의 unit `Conflict` match, 새 cause 변형 변환, codec 테스트 숫자 추론, material-only stale 테스트의 exhaustive match를 보정했다. legacy 테스트는 UUID 행의 authoritative `event_id` column을 채운 올바른 fixture와 mixed ledger로 고쳤다. 생산 legacy rewrite 규칙은 바꾸지 않았다.
- `objection.spec.ts` 세 시나리오를 등록하고 README를 갱신했다. browser/compose 실행, repo-wide gate, 독립 리뷰는 orchestrator에게 남긴다. status/front matter와 intent-contract는 변경하지 않았다.
- 리뷰 보정: e2e의 기존 `Disputes` 상태 기대값을 실제 소문자 `unresolved`로 고쳤고 관계 의미는 그대로 뒀다. spec 전체의 표시 문구·대소문자·폼/접근성 locator를 실제 workbench·understanding·agreement·sharing·로그인 component와 다시 대조했다. 검토 이력 링크의 fragment target을 닫힌 `details` 자체가 아닌 내부 content로 옮겨 브라우저가 이력을 펼치게 했다. e2e는 summary를 직접 누르지 않고 링크를 따라가 이력의 `open`과 이전 상태의 실제 표시를 검사한다.
- 리뷰 보정 재검증: web(server) 59개, web wasm check, web all-targets clippy(`-D warnings`) 모두 exit 0이다. 로그는 같은 폴더의 `review-web-tests.log`·`review-wasm-check.log`·`review-web-clippy.log`다. browser는 실행하지 않았다.
- browser gate 보정: 공유 `Choice`는 select와 option을 label 안에 두므로 Playwright의 exact `getByLabel`이 option 문구까지 포함한 label 텍스트를 비교해 대상을 찾지 못했다. 실제 control은 접근 가능한 combobox이고 대상 option 값은 `material_id:version`이 맞다. spec의 대상 인용·해소 상태·검증 상태 select를 모두 정확한 accessible name의 `getByRole("combobox")`로 바꿨다. 나머지 세 시나리오의 입력 label/role·option 값·상태·오류 문구를 공유 Choice/TextField와 실제 각 component에 다시 대조했으며 생산 component의 권한·값·오류 처리는 바꾸지 않았다. `cargo fmt --all`·`cargo fmt --check` 모두 exit 0(각 `gate-fix-fmt.log`·`gate-fix-fmt-check.log`)이며 browser 재실행은 orchestrator에게 남긴다.

## Plan Change Log

## Review Triage Log

### 2026-10-30 - Review pass
- verdicts: 2 findings - high 0, medium 2, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `e2e/objection.spec.ts`가 기존 `Disputes` 관계의 소문자 상태 `unresolved`를 대문자 "Unresolved"로 기대해 등록된 시나리오가 반드시 실패했다. patch: 기대값을 실제 문구로 바꾸고(관계 의미는 그대로) 전체 spec의 문구·대소문자·locator를 컴포넌트와 다시 대조했다.
  - `[medium]` `[patch]` 정정 후 "View previous state in review history" 링크가 닫힌 `<details>` 자체를 가리켜 이력이 열리지 않았다. patch: fragment 대상을 `<details>` 안쪽 이력 본문으로 옮겼고 e2e가 링크를 눌러 열림과 이전 상태 이력을 확인한다.

## Design Notes

- **이의마다 stream을 두는 이유:** 이의 제기·입장 표명이 공개 claim stream의 버전을 올리면 주장 검토의 expected version과 섞이고(`claim.version`과 stream 길이가 다르다) 불필요한 충돌을 낸다. 이의 stream은 독립 경합 단위이고 12가 안정된 id와 lineage를 얻는다. 수용만 claim stream과 함께 쓴다.
- **기존 `Disputes`를 재사용하지 않는 이유:** 두 주장 끝점이 필요하고 사유·상태·인용 대상이 없으며 읽기 모델이 항상 미해결로 표시한다. 이의는 한 주장에 대한 기록이다.
- **정정이 상태·근거 정정인 이유:** 티켓은 `ReviewClaim`을 거쳐 정정한다고 한다. `ClaimReviewed`에는 본문이 없다. 본문 정정은 주장 버전 모델의 별도 기능이라 이 스토리 밖이다.
- **비공개 근거 수용 거부의 이유:** 숨은 자료에 기댄 정정이 topic 맥락을 전진시키고 구성원 알림·정렬 무효화를 만들면 그 자료의 존재가 드러난다(AD-8). 구성원 공개 근거만 받아 3.8의 공개 반응 범위를 그대로 쓴다. 비공개 근거는 먼저 구성원에게 공개(자료 공유·등록)한 뒤 수용한다.
- **stale이 읽을 때 계산되는 이유:** 3.10의 평가기는 이벤트 id lineage로 판단한다. 정정 `ClaimReviewed`가 주장의 최신 이벤트라 재생성한 파생물의 lineage에 자연스럽게 들어간다. 새 이벤트가 필요 없다.
- **남는 위험:** 이의 사유 본문은 topic 구성원에게 보인다(숨은 자료 내용을 직접 적으면 제기자가 공개하는 것이다 — 폼이 대상을 밝힌다). 주장 본문 정정은 후속이다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite(`pg_workbench`, `pg_ledger`, `pg_context_change`, `pg_sharing`, `pg_access_upgrade`, `pg_ai_session`) -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일만, 수정 없음

## Auto Run Result

- status: built (2026-10-30)
- gate(리뷰 patch 뒤 `/tmp/ideapot-311-gates-run1`, 실패 단계 재실행 `run2`·`run3`): fmt 0(patch 뒤 포맷 수정 후), workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 768 passed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, PG compose e2e 33 passed, Turso compose e2e 33 passed(새 `objection.spec.ts` 세 시나리오 포함). 기존 golden hex 무변경, 새 golden 5개만 추가.
- gate 중 고친 것: (1) 리뷰 patch 뒤 `cargo fmt --check`가 한 줄에서 실패해 포맷했다. (2) 새 e2e 세 시나리오가 `getByLabel("Target cited evidence", { exact: true })`로 `<select>`를 찾지 못했다. 공용 `Choice`가 select와 option 텍스트를 `<label>` 안에 넣어 exact label 비교가 option 문구까지 포함하기 때문이며 컴포넌트의 접근성·값은 맞아서 spec의 여섯 select 상호작용을 `getByRole("combobox", { name, exact: true })`로 바꿨다.
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`)는 3.2 이전부터 있는 실패로 deferred-work에 있다.
- 남은 위험: 이의 사유 본문은 topic 구성원에게 보인다. 주장 본문 정정은 후속이다. 명시적 입장 유지는 최종 해소 뒤에도 사람당 한 번 기록할 수 있다(계약이 최종 해소의 재해소만 금지).
