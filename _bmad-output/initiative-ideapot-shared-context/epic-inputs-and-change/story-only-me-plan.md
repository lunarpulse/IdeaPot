---
title: 'Only-me 자료 개정과 등록자 전용 영향 표시'
type: 'feature'
ticket: '9'
created: '2026-10-29'
status: 'built'
baseline_revision: '02400899dcf3119d0534c884845c70f307963425'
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
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 등록자 전용("Only me") 자료는 지금 새 버전을 낼 수 없다. 도메인(`decide_revise_material`)과 application, `can_revise`가 모두 `TopicMembers` 자료만 허용한다. 그래서 등록자가 비공개로 모은 근거를 고쳐 쓰려면 새 자료를 등록하고 인용을 옮겨야 한다. 그냥 거부를 풀면 직접 공유를 받은 구성원에게 새 버전·이력·사유·알림이 새고, 다른 구성원의 AI 요청이 숨은 개정 때문에 충돌할 수 있다.

**Approach:** 등록자 전용 자료의 등록자 개정을 허용하되, 반응은 `MaterialRevised` 한 이벤트로 끝낸다(topic 맥락 전진·정렬 무효화·합의 표시 없음, 이미 3.8 반응 batch가 `TopicMembers`에만 쓴다). 영향은 새 이벤트 없이 기존 사실에서 계산한다. 원인(cause)은 `MaterialRevised` 이벤트의 id를 가리키는 `ChangeCause{MaterialRevised, Material, event_id}`를 읽을 때 만들어 등록자의 claim 카드에만 보인다. 직접 공유가 살아 있는 동안은 개정을 거부해 수신자의 보이는 버전이 바뀌지 않게 한다.

## Boundaries & Constraints

**Always:**

- 개정 권한은 등록자뿐이다. `TopicMembers` 자료의 기존 개정(권한·검증·반응·바이트)은 바뀌지 않는다. 철회된 자료·오프라인 기록의 개정 거부, 본 버전 확인, 같은 채널 유지, 사유 필수는 그대로 쓴다.
- 등록자 전용 개정이 쓰는 이벤트는 자료 stream의 `MaterialRevised` 하나다. `TopicContextAdvanced`·`AlignmentInvalidated`·합의 미리보기 표시를 쓰지 않는다. 새 이벤트·새 optional 필드·migration·`ChangeKind`는 만들지 않는다. 기존 golden hex는 바뀌지 않는다.
- 활성 직접 공유가 하나라도 있는 등록자 전용 자료의 개정은 거부한다("Stop sharing this material before revising it"). 등록자에게만 보이는 오류다. 공유가 모두 중단되면 개정할 수 있다. 개정 commit은 공유 stream과의 경합을 원자적으로 거부해(3.8 topic snapshot guard 방식) 확인과 commit 사이에 생긴 공유로 수신자에게 새 버전이 열리지 않게 한다.
- 개정 뒤 나중에 직접 공유하면 수신자는 그때의 현재 자료(이력 포함)를 본다. 공유 미리보기가 이미 보이는 자료 범위다.
- 영향 표시(등록자만): 등록자 전용 자료를 현재 근거로 인용한 claim 카드(등록자 또는 다른 구성원이 쓴 것 모두)에 "Cited material revised: vN → vM (your Only-me material) — review needed" 줄을 등록자에게만 보인다. 인용 version과 현재 version은 기존 claim 카드의 version 비교를 쓰고, 문구만 등록자 전용 자료용으로 구분한다. S-05 자료 레코드는 등록자에게 새 버전과 이력·사유를 보인다. claim 상태·합의는 바뀌지 않는다("반박 아님").
- 다른 구성원(공유받지 않음)의 DTO·화면·알림·SSE·`inaccessible_evidence_count`·`evidence_unavailable_count`·topic version은 개정 전과 바이트 단위로 같다. 숨은 자료의 존재·버전·개정 사실을 드러내지 않는다.
- 알림: 등록자 전용 자료의 `MaterialRevised`는 등록자에게만 `ChangeKind::Material`로 간다(공유 수신자가 없으므로 기존 `material_visible` 판정으로 충분한지 접근 테스트로 확인한다).
- AI 경로(AD-8·AD-9): private question·공유 요약이 숨은 등록자 전용 개정 때문에 prompt·context·lineage·fingerprint가 바뀌거나 `Conflict`가 되지 않는다(3.8 AI 보정과 같은 규칙). 요약의 inference 전후 workbench 비교도 요청자에게 보이는 사실만 비교한다. 등록자 자신의 AI는 새 버전을 쓴다.
- 개정 직후 재시도·같은 명령 replay는 첫 결과를 돌려준다. 같은 자료의 다른 topic은 영향이 없다.

**Never:**

- 등록자 전용 개정에 새 persisted cause 객체나 이벤트를 만들지 않는다. topic·alignment stream에 쓰면 존재가 샌다.
- AI 답변·요약의 stale 표시와 재생성 승인(엔트리 10), 근거 이의(11), 불변 조건 영향(13), S-07 사유 표시 정식화(14)를 구현하지 않는다. 이 스토리는 등록자 전용 영향 규칙과 claim 카드·자료 표시만 정한다. 엔트리 10은 이 규칙(등록자에게만 표시)을 따른다.
- 공유 수신자에게 특정 버전을 고정(pin)하는 새 공유 모델을 만들지 않는다. 이 스토리는 공유가 살아 있으면 개정을 거부하는 것으로 경계를 지킨다.
- topic 전체 snapshot guard·공유 미리보기 토큰을 바꾸지 않는다(아래 Design Notes의 남는 위험).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 등록자 전용 개정 | 등록자, 공유 없음, `Registrant` 자료 v1, 새 본문·사유 | `MaterialRevised` v2 하나만 commit; topic version·정렬·합의 그대로; 등록자에게 새 버전·이력 | 없음 |
| 인용 claim | v1을 인용한 claim(등록자 또는 다른 구성원 작성) | 등록자 카드에 "Cited material revised: v1 → v2 … review needed"; claim 상태 그대로 | 없음 |
| 다른 구성원 | 공유받지 않은 구성원 | DTO·알림·count·topic version 전부 개정 전과 같음 | 없음 |
| 활성 공유 | 직접 공유 수신자가 있는 자료 | commit 없음 | Invalid: "Stop sharing this material before revising it" |
| 공유 중단 뒤 | 모든 직접 공유 중단 | 개정 성공 | 없음 |
| 공유 경합 | 개정 확인 뒤 commit 전에 공유 생김 | commit 없음 | Conflict |
| 비등록자 | 다른 구성원, 볼 수 없는 자료 | commit 없음 | NotFound(존재 비노출) |
| 철회·오프라인 | 철회된 자료, 오프라인 기록 | commit 없음 | 기존 Invalid |
| 보지 못한 버전 | 본 version이 현재가 아님 | commit 없음 | Conflict |
| AI 경로 | 다른 구성원의 AI 요청 중 숨은 개정 | prompt·context·lineage·결과 동일, Conflict 없음 | 없음 |
| 재시도 | 같은 요청 재전송 | 첫 결과 replay | 없음 |
| 무관 topic | 다른 topic | 변화 없음 | 없음 |
| 옛 데이터 | 기존 ledger | 그대로 decode | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs` -- `decide_revise_material`의 `Registrant` 거부 제거, 오류 문구 정리
- `crates/application/src/services/workbench.rs` -- `can_revise`, `ReviseMaterial` 핸들러(활성 직접 공유 거부, topic snapshot guard), 등록자용 개정 인용 판정(claim 카드), 반응 batch는 그대로(`TopicMembers`만)
- `crates/application/src/services/{sharing.rs,ai_session.rs,context_assembler.rs}` -- 요약의 inference 전후 비교와 AI fingerprint를 요청자 가시 사실로 한정, 활성 공유 판정 재사용
- `crates/domain/src/access.rs` -- 알림 대상(`MaterialRevised`) 확인
- `crates/wire/src/workbench.rs`, `crates/web/src/workbench.rs` -- claim 카드 등록자 전용 문구, 개정 폼 노출(`can_revise`)
- `crates/domain/tests/context_change.rs`, `crates/application/tests/context_change.rs`, `crates/server/tests/topic_context_change_access.rs` -- 기존 거부 단정을 성공·접근 경계 테스트로 교체
- `crates/application/tests/workbench.rs` -- AI 경로 짝지은 세계·경합 테스트
- `crates/application/src/testkit/conformance/persistence.rs` -- 등록자 전용 개정이 자료 stream 이벤트 하나로 끝나는 시나리오
- `e2e/private-revision.spec.ts`(새), `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [x] domain -- 등록자 전용 개정 허용, 거부 단정 교체, 기존 golden 무변경 확인
- [x] application -- 개정 권한·활성 공유 거부·공유 경합 guard, 등록자 전용 영향 표시 계산, AI 경로 가시 사실 한정, 짝지은 세계 단위 테스트(다른 구성원 DTO·알림 동일), 롤백·재시도·경합 테스트
- [x] wire·web -- claim 카드 등록자 전용 문구, 오류 매핑
- [x] server·conformance -- 접근 테스트(직렬화 DTO·SSE 알림·세부·원본 endpoint), 세 backend 시나리오
- [x] e2e·README -- 등록자 전용 개정, 등록자 카드 영향, 다른 구성원 무변화, 공유 중 거부와 중단 뒤 성공

**Acceptance Criteria:**

- Given 공유하지 않은 Only-me 자료와 그것을 인용한 claim, when 등록자가 새 버전을 등록하면, then 등록자 화면에만 새 버전과 "Cited material revised … review needed"가 보이고 topic version·정렬·합의는 그대로다.
- Given 같은 상황, when 다른 구성원의 workbench 읽기·알림·AI 요청을 개정 전후로 비교하면, then 응답이 같고 Conflict가 없다.
- Given 활성 직접 공유가 있는 자료, when 등록자가 개정하면, then 거부되고 수신자의 보이는 버전은 바뀌지 않으며, 공유를 중단한 뒤에는 성공한다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로 encode·decode된다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- domain/application: 등록자 전용 개정도 기존 `MaterialRevised`를 쓴다. 공유 중 거부는 등록자 권한 확인 뒤에만 하며, 중단되지 않은 직접 공유를 모두 확인한다. 전용 개정 commit에 기존 topic snapshot guard를 적용해 확인 이후의 공유 생성과 충돌시킨다. 공개 개정의 반응 batch와 guard 의미는 유지했다.
- claim 영향은 조회 시 현재 인용과 마지막 개정의 envelope event id에서 `ChangeCause`를 만든다. wire 전용 `private_material_revisions` 목록은 등록자에게만 채우고 빈 목록은 직렬화하지 않아 다른 구성원의 기존 DTO 바이트를 유지한다. ledger 이벤트·필드·migration·golden은 추가·변경하지 않는다. 현재 버전으로 재검토하면 표시가 사라진다.
- 알림은 나중에 새로 공유한 뒤 과거 이벤트를 재생하는 경우까지 고려해 전용 개정의 수신자를 등록자로 제한했다. 나중의 명시적 공유는 현재 본문과 이력을 허용하므로 공유 미리보기·받은 자료 본문도 registration 원문이 아닌 현재 fold의 본문을 사용한다. 공유 토큰·버전 고정 모델은 바꾸지 않았다.
- e2e는 `private-revision.spec.ts`를 등록했다. 비공개 개정 뒤 공개 자료 이벤트를 처리 장벽으로 써 알림 누락/누출을 구분하며, 공유 중 CLI 거부는 비정상 종료와 두 viewer의 DTO 무변화로 확인한다. PG·Turso browser 전체 실행은 orchestrator gate에 맡긴다.
- AI는 topic·주장·불변 조건과 요청자가 볼 수 있는 인용/선택 자료, 그 자료를 허용한 활성 공유 stream만 context fingerprint·expected version에 포함한다. 두 경로 모두 inference 전후에 같은 가시 의존을 다시 비교한다. 숨은 개정은 prompt·context·lineage·충돌 결과를 바꾸지 않으며, 보이는 자료 변경과 공유 중단은 계속 충돌한다. assembly version·AI stale 표시는 바꾸지 않았다.
- 공용 conformance는 전용 개정의 네 실제 쓰기 단계(content·첫 이벤트 이후·idempotency·commit) 실패·복구·replay와 공유 경합을 검증한다. 전용 개정은 topic-list projection을 쓰지 않으므로 해당 fault 단계는 적용 대상이 아니다. 메모리·Turso suite, domain golden 포함 전체 crate, application 지정 109개, server 접근 2개, web 36개 테스트가 통과했다. 상세 command/시간/로그는 구현 보고에 남긴다.
- PG gate에서 이전 시나리오의 pool을 종료하지 않고 끝까지 보관해 연결 한도를 소진하던 harness 결함을 보정했다. 다음 `fresh()` 전에 이전 pool을 닫고 DB 이름은 panic-safe 최종 정리를 위해 유지한다. 8-way 경합을 줄이지 않고 pool 최대 16개도 유지했다. 이어 드러난 `AfterFirstEvent` trigger는 두 번째 INSERT 직전 대신 첫 INSERT 직후에 실행해 단일 이벤트 batch도 같은 fault·hold 계약으로 검증한다. PG 지정 conformance가 새 전용 개정의 네 rollback/replay·공유 삽입·동시 경합 시나리오까지 통과했다(`pg-conformance-complete.log`, `/tmp/ideapot-only-me-39-e6a9uiud/`).
- 리뷰 보정(e2e): DTO 동등성에서는 읽을 때마다 바뀌는 `read_at_micros`만 제외하고, 다른 topic을 새로 탐색한 뒤의 화면 비교에서는 header의 `Read at …`만 제외한다. 저장된 시각·id·count·version은 그대로 비교한다. 동일 페이지의 live cursor·본문·알림 무변화 단정도 유지했다. Playwright는 실행하지 않았으며 compose e2e 전체는 orchestrator gate에 남긴다. 상태/front matter와 intent-contract는 변경하지 않았다.
- gate 보정: AI 경합 테스트 enum의 큰 명령 variant만 `Box`로 감싸 `large_enum_variant`를 해결했다(allow 없음). application 및 PG feature 포함 workspace clippy가 `-D warnings`로 통과했다. `Your shares` 자료 행은 제목 대신 현재 본문 excerpt·수신자를 표시하므로 e2e 공유 중단 locator를 그 두 값으로 고치고 확인 문구·공유 행 제거도 단정했다. 나머지 selector와 공유 중단 뒤 v3·claim 갱신 흐름도 실제 component와 대조했으며 browser 재실행은 하지 않았다.

## Plan Change Log

## Review Triage Log

### 2026-10-29 - Review pass
- verdicts: 1 finding - high 0, medium 1, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` `e2e/private-revision.spec.ts`의 DTO 동등성 비교가 읽을 때마다 `clock.now_micros()`로 바뀌는 `read_at_micros`와 header "Read at …" 문구까지 비교해 개정 격리가 맞아도 실패했다. patch: DTO 비교에서 `read_at_micros`만, 새로 탐색한 화면 비교에서 "Read at …"만 제외하고 나머지 필드·count·version·privacy 단정은 유지한다.
- 구현 중 발견·수정(검토 전): PG conformance harness가 시나리오마다 pool(max 16)을 끝까지 쥐어 서버 연결 100개를 소진해 `PoolTimedOut`이 3.8 gate에서 한 번, 3.9 구현 중 재현됐다. 이전 fixture pool을 다음 `fresh` 시작 때 닫도록 고쳤고(동시성 16은 유지), 단일 이벤트 batch에서 `AfterFirstEvent` fault가 발동하지 않던 harness 불일치도 첫 INSERT 뒤로 맞췄다.

## Design Notes

- **새 이벤트가 없는 이유:** 등록자 전용 자료의 개정을 topic·alignment stream에 쓰면 다른 구성원에게 그 자료의 존재가 드러난다(AD-8). 3.8의 등록자 전용 철회처럼 자료 stream 이벤트만 쓰고, cause는 그 이벤트의 envelope id로 읽을 때 만든다. persisted cause 객체가 필요하다는 해석은 새 이벤트와 새 바이트를 요구하므로 택하지 않았다.
- **활성 공유 중 개정을 거부하는 이유:** 직접 공유(`SharedItem::Material`)는 자료 id만 저장하고 접근은 버전과 무관하게 자료 전체다. 개정을 그대로 허용하면 수신자가 새 버전·이력·사유와 `Material` 알림을 받는다. 버전을 고정하는 공유 모델은 공유 이벤트 바이트나 이력 기반 ceiling 계산과 읽기·첨부·인용·알림·재공유 전 경로의 일관된 적용이 필요한 더 큰 설계다. 공유를 중단한 뒤 개정하게 하면 이 스토리의 경계(수신자에게 아무것도 새지 않음)를 지키고 되돌릴 수 있다.
- **남는 위험(범위 밖, 기존 설계):** topic 전체 snapshot guard(understanding·agreement 쓰기)와 공유 미리보기의 모든 stream 버전 토큰은 숨은 개정에도 재시도 가능한 `Conflict`를 낼 수 있다. 내용은 드러나지 않고 새 자료 등록·3.8 철회 등 기존 숨은 쓰기와 같은 성질이다. 이 가드를 좁히려면 persistence 가드 의미와 두 backend를 함께 바꿔야 해 별도 스토리로 둔다.
- **AI stale 표시와의 경계:** AI 답변·요약이 고정한 자료 버전과 현재 버전을 비교해 stale로 표시하고 재생성 때 다시 승인받게 하는 일은 엔트리 10이다. 거기서도 등록자 전용 자료의 영향은 이 스토리의 규칙(등록자에게만)을 따른다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite(`pg_workbench`, `pg_ledger`, `pg_context_change`, `pg_sharing`, `pg_access_upgrade`) -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음

## Auto Run Result

- status: built (2026-10-29)
- gate(리뷰 patch 뒤 `/tmp/ideapot-39-gates-run1`, 실패 단계 재실행 `run2`~`run4`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 720 passed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, PG compose e2e 26 passed, Turso compose e2e 26 passed(새 `private-revision.spec.ts` 포함). 기존 golden hex 무변경(새 파일 없음).
- gate 중 고친 것: (1) workspace clippy가 test 전용 enum의 `large_enum_variant`로 실패해 큰 변형을 Box로 바꿨다. (2) e2e가 "Your shares" 행을 자료 제목으로 찾았으나 그 행은 본문 발췌와 수신자를 보여 줘서 locator를 바꿨다.
- PG e2e는 gate 두 번 연속(`run2`·`run3`)에서 서로 다른 무관한 spec(alignment-stance, consensus, partial-perspective, topic-workbench)이 5초 expect·30초 test timeout으로 실패했다. 이때 machine load average는 78~114였다. 같은 코드로 `run4`에서 26/26 통과했고 Turso도 26/26이다. 부하에 민감한 기존 timeout이며 3.9 변경과 연결되는 실패 위치는 없었다. 같은 형태의 실패가 3.7(`consensus.spec.ts:166`)에서도 한 번 있었다.
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`)는 3.2 이전부터 있는 실패로 deferred-work에 있다.
- 남은 위험: topic 전체 snapshot guard와 공유 미리보기 토큰은 숨은 개정에도 재시도 가능한 Conflict를 낼 수 있다(Design Notes). 활성 직접 공유가 있는 동안은 개정이 거부된다.
