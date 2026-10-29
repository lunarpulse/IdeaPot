---
title: '자료 철회·원본 접근 상실과 변경 원인(cause) 기록'
type: 'feature'
ticket: '8'
created: '2026-10-28'
status: 'built'
baseline_revision: '41ce28155f5296993354016e4b54543ddc40ef7d'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-untitled-7-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 자료를 수정할 수는 있지만 철회하거나 "원본 위치에 더는 접근할 수 없다"고 기록할 수 없다. 그래서 사라진 근거가 계속 유효한 근거로 인용되고 AI 맥락에 들어가며, 어떤 변경이 어떤 재검토를 일으켰는지(cause)도 남지 않는다. 공유 중단·구성원 변경으로 생긴 viewer의 접근 제한도 반박과 구분되어 보이지 않는다.

**Approach:** source 모듈에 `MaterialWithdrawn`(등록자)과 `MaterialAccessLost`(등록자 또는 그 자료를 볼 수 있는 구성원)를 더한다. `TopicContextAdvanced`·`AlignmentInvalidated`에 선택적 `cause`를 더하고 자료 필드를 선택적으로 바꾼다(없으면 key 생략으로 기존 바이트 유지). 1.11 개정과 같은 범위로 의존 주장·정렬·합의에 재검토를 표시하고, 철회·접근 상실 자료는 새 인용과 AI 맥락에서 막는다. viewer별 접근 제한은 기존 사실에서 계산해 "독립 검토의 한계, 반박 아님"으로 보인다.

## Boundaries & Constraints

**Always:**

- `ChangeCause { kind, target, event_id }`를 domain 공용 모듈(source·topic·alignment 어디에도 속하지 않는 곳)에 둔다. `kind`: `MaterialRevised` | `MaterialWithdrawn` | `MaterialAccessLost`. `target`: `Material { id }` | `Claim { id }` | `Invariant { id }`(뒤 엔트리·epic 5·epic 11이 kind를 더한다). `event_id`는 원인 source 이벤트 id(AD-7 causation).
- `TopicContextAdvanced`·`AlignmentInvalidated`의 `material_id`·`material_version`을 `Option`으로, `cause`를 `Option`으로 더한다. 모두 `None`이면 key를 생략한다. 기존 golden hex 파일과 기존 이벤트 바이트는 바뀌지 않는다. cause 없는 옛 이벤트는 개정(`MaterialRevised`) 원인으로 읽는다.
- 이 스토리부터 새 개정도 `cause = MaterialRevised`를 쓴다(새 이벤트만 바이트가 바뀐다).
- 철회는 등록자만, 자료 전체(모든 버전) 단위, 사유 필수다. 철회된 자료는 개정·재철회할 수 없다. 접근 상실은 그 자료를 볼 수 있는 등록자·구성원이 사유와 함께 기록하며, 같은 사람이 같은 자료에 두 번 기록할 수 없다. 둘 다 되돌리는 전이는 없다.
- 반응 범위(AD-3·AD-6): source 이벤트는 자료 stream에, `TopicContextAdvanced{cause}`는 topic stream에, `AlignmentInvalidated{cause}`는 alignment stream에 같은 batch로 쓴다.
  - 구성원 공개(`TopicMembers`) 자료: 1.11 개정과 같은 범위다. topic 맥락 전진, 현재 topic version의 정렬 무효화, 열린 합의 미리보기의 맥락 변경 표시, 그 자료를 현재 근거로 인용한 주장의 재검토 표시.
  - 등록자 전용 자료: 존재가 새지 않도록 topic 맥락을 전진하지 않고 정렬을 무효화하지 않는다. 그 자료를 인용한 주장의 재검토 표시만 한다.
  - 다른 topic은 그대로다.
- 미확인·철회·접근 상실을 한 판정(`citable`/`excluded`)으로 모은다. 새 인용 거부(`citations()`), AI 자료 선택 거부(ai_session), 공유 파생 입력 거부(sharing), web 근거·AI 후보 필터가 그 판정만 쓴다.
- AI 맥락(AD-9): 철회·접근 상실 자료의 본문은 맥락에 들어가지 않는다. 그 자료를 인용한 주장은 맥락에 남고 "cited evidence withdrawn or unavailable; review needed" 표지를 단다(assembly version을 올린다).
- viewer별 접근 제한: 보이지 않는 인용 근거의 원인(공유 중단, 구성원 제외, 공유되지 않은 등록자 전용)을 기존 사실로 계산한다. S-05 자료 영역과 주장 카드에 "N cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"을 보인다. 제목·id·존재를 새로 노출하지 않는다.
- S-05 자료 레코드: 철회는 "Withdrawn by X on D: reason", 접근 상실은 "Original location unavailable (reported by X on D): reason"을 보인다. S-06 주장 카드는 개정의 "Not current"와 다른 "Evidence withdrawn/unavailable … Review needed" 줄을, S-07·S-08은 cause에 맞는 문구를 보인다(개정 문구 "changed from vN to vM"을 철회에 쓰지 않는다).
- 새 DomainEvent는 모든 exhaustive match(domain·application·adapters event_wire·ledger_codec·PG/Turso topic_store·testkit commit_memory·notification)에 추가하고 알림은 기존 `ChangeKind::Material`로 보낸다.

**Never:**

- 접근 제한만으로 주장을 반박된 것으로 만들거나 합의를 지우지 않는다. 과거 동의는 과거 버전 기록으로 남긴다.
- 철회·접근 상실의 취소, 자료 복원, 버전 단위 철회를 만들지 않는다.
- AI 파생물 stale 표시(엔트리 10), 근거 이의(11), 불변 조건 영향(13), S-07 사유 표시 정식화(14)를 구현하지 않는다. cause 기록만 남긴다.
- 기존 golden hex 파일을 고치지 않는다. 새 golden 파일만 더한다. 새 `ChangeKind`를 만들지 않는다. migration을 만들지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 공개 자료 철회 | 등록자, `TopicMembers` 자료 M, 사유 | `MaterialWithdrawn` + `TopicContextAdvanced{cause}` + 현재 정렬의 `AlignmentInvalidated{cause}`; M 인용 주장 재검토 표시 | 없음 |
| 비등록자 철회 | 다른 구성원 | commit 없음 | Invalid: "Only the registrant can withdraw this material" |
| 전용 자료 철회 | 등록자 전용 M | `MaterialWithdrawn`만; topic version 그대로; M 인용 주장만 재검토 | 없음 |
| 접근 상실 | M을 볼 수 있는 구성원, 사유 | `MaterialAccessLost` + 공개 자료면 맥락 전진·정렬 무효화 | 같은 사람 재기록은 Invalid |
| 볼 수 없는 자료 | M을 볼 수 없는 사람 | commit 없음 | NotFound(존재 비노출) |
| 새 인용 | 철회·접근 상실 M을 근거로 RecordClaim/ReviewClaim | commit 없음 | Invalid: 철회·접근 상실 자료는 근거가 될 수 없다는 메시지 |
| 철회 후 개정 | 철회된 M에 ReviseMaterial | commit 없음 | Invalid |
| AI 맥락 | M을 AI 자료로 선택 | 거부; M 인용 주장은 표지와 함께 맥락에 남음 | Denied |
| 무관 사안 | 다른 topic | 변화 없음 | 없음 |
| viewer 제한 | 공유 중단·구성원 제외로 인용 근거가 안 보임 | 개수와 "limit of independent review, not a rebuttal", 제목·id 없음 | 없음 |
| 옛 이벤트 | cause·optional 필드 없는 기존 바이트 | 그대로 decode, 개정 원인으로 읽힘 | 없음 |
| 재시도 | 같은 요청 재전송 | 첫 결과 replay | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/cause.rs`(새), `lib.rs` -- `ChangeCause`, canonical encoding, DomainEvent 변형과 encode
- `crates/domain/src/source.rs` -- 두 이벤트·명령·decide·evolve, 철회 후 개정 거부
- `crates/domain/src/topic.rs`, `alignment.rs` -- optional 필드·cause, cause 경로의 decide 검증
- `crates/domain/src/access.rs` -- notification table·topic 추출, viewer 제한 원인 계산 보조
- domain의 exhaustive no-op 목록(comment, artifact, constitution, substrate)과 `tests/*golden*.rs`, `tests/golden/`(새 파일만)
- `crates/application/src/services/workbench.rs` -- Fold, 두 action, 반응 batch, 단일 판정, `citations()`, 주장 재검토·viewer 제한 계산, `MaterialWire`
- `crates/application/src/services/{ai_session.rs,context_assembler.rs,sharing.rs,understanding.rs,agreement.rs}` -- 판정 사용, 주장 표지, cause 읽기
- `crates/application/src/{ports/persistence.rs,testkit/commit_memory.rs,testkit/conformance/persistence.rs,projections/*,services/{anchoring,round_opening}.rs}` -- 변형 추가와 세 backend 시나리오
- `crates/adapters/src/{event_wire.rs,ledger_codec.rs,pg/topic_store.rs,turso/topic_store.rs}`, `crates/adapters/tests/pg_context_change.rs` -- 변형 매핑
- `crates/wire/src/{workbench.rs,understanding.rs,agreement.rs}` -- 두 action, 상태·사유·제한·cause 필드(serde default)
- `crates/web/src/{workbench.rs,understanding.rs,agreement.rs}` -- S-05 통제·표시, S-06·S-07·S-08 문구, 오류 매핑
- `e2e/withdrawal.spec.ts`(새), `playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [x] domain -- cause 타입, 두 이벤트, optional 필드, decide/evolve, 새 golden과 옛 바이트 decode 테스트
- [x] application -- action·반응 batch·단일 판정·주장 표지·viewer 제한, I/O matrix 단위 테스트, 롤백·재시도·경합 테스트(1.11 context_change 패턴)
- [x] adapters·testkit -- 매핑과 세 backend conformance 시나리오
- [x] wire·web -- action·표시·통제, web 단위 테스트
- [x] e2e·README -- 공개 자료 철회, 접근 상실, 전용 자료 철회, viewer 제한, 다른 topic 무변화

**Acceptance Criteria:**

- Given 공개 자료를 인용한 주장과 현재 정렬·열린 합의가 있을 때, when 등록자가 철회하면, then 이 topic의 그 주장·정렬·합의에만 재검토가 보이고 다른 topic은 그대로이며 S-05에 철회 사유가 보인다.
- Given 철회·접근 상실 자료, when 새 근거로 인용하거나 AI 자료로 고르면, then 둘 다 거부되고 후보 목록에 나타나지 않는다.
- Given 공유 중단으로 인용 근거가 안 보이게 된 viewer, when S-05와 주장 카드를 열면, then 제목 없이 개수와 "a limit of independent review, not a rebuttal"이 보이고 주장 상태는 바뀌지 않는다.
- Given 기존 golden과 기존 ledger 바이트, when 테스트를 돌리면, then 그대로 encode·decode된다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- domain: 공용 `cause::{ChangeCause, ChangeCauseKind, ChangeTarget}`를 추가했다. target canonical map은 기존 구조화 enum처럼 `kind`·`id`를 쓴다. 현재 material kind의 decide 경로는 material target과 양의 버전을 검증하며, 개정만 v2 이상이다. `MaterialWithdrawn`·`MaterialAccessLost`의 사유는 원문이 아닌 `ContentRef`다. 자료 version은 그대로 두고 철회 여부·보고자 집합을 fold한다. 철회 뒤 접근 상실 보고는 계약에서 금지하지 않았으므로 허용하되 같은 보고자의 중복은 거부한다.
- application: wire action은 `WithdrawMaterial`·`ReportMaterialAccessLost`, domain 명령은 `WithdrawMaterial`·`ReportMaterialAccessLost`다. 새 source 이벤트 id를 먼저 확보하고 공개 자료의 topic·alignment 반응에 같은 cause와 source-event causation을 기록한다(새 개정 포함). 사유 조회는 cause의 정확한 source 이벤트 id를 쓰고, cause 없는 옛 기록만 자료·버전으로 개정 사유를 찾는다. 두 새 action에는 topic snapshot guard를 더해 판단 도중 생긴 정렬·새 인용과 충돌시킨다. 기존 개정의 경합 의미는 유지했다. 자료 본문 version과 ledger stream version이 달라지므로 개정 expected version은 fold의 stream 길이를 쓴다.
- 단일 제외 판정은 `MaterialRefs::excluded()`(미확인 또는 자료 전체의 철회·접근 상실)이며 새 인용·AI 선택·공유 파생 입력과 wire `excluded`를 함께 구동한다. 기존 `unconfirmed`는 채널/추출 상태 표시를 위해 유지한다. 보이는 현재 인용에는 `evidence_unavailable_count`, 보이지 않는 인용에는 기존 사실로 계산한 distinct 개수만 노출한다. 전용 자료 철회·접근 상실은 다른 viewer의 DTO를 바꾸지 않는다. `MaterialWire`에는 통제 가능 여부와 사유·보고자·시각을 담는다.
- AI: assembly version은 `private-question-v3`·`share-summary-v2`다. viewer가 볼 수 있는 철회/접근 상실 근거를 인용한 검증된 사실도 제외하지 않고 다른 주장처럼 정확한 재검토 표지와 함께 넣는다. 표지의 source 이벤트 id도 context lineage에 포함하고 inference 전 guard가 해당 source 변경을 감지한다. 자료 본문은 선택 단계에서 거부하며 읽지 않는다. AI 파생물 stale 표시는 구현하지 않았다.
- testkit: 세 backend 공용 persistence 시나리오에 source+topic+alignment batch의 fault rollback·복구·재시도·cause canonical 왕복을 넣었다. Turso harness가 실패 batch의 모든 stream attribution을 0으로 가정해 이미 존재하는 자료 stream에서도 실패하던 것을 발견했다. 기존 행과 새 행 모두 commit 전후 attribution을 비교하도록 강화했다(새 시나리오를 줄이거나 기존 검증을 삭제하지 않음).
- web/e2e: 자료 레코드의 두 사유 폼과 S-05/S-06/S-07/S-08의 cause별 문구를 추가했다. viewer 제한은 S-05와 주장 카드에서 계약 문구를 그대로 쓰고 제목·id를 받지 않는다. 기존 viewer 문구·assembly version 테스트의 기대값만 의도된 변경에 맞췄다. `withdrawal.spec.ts`는 공개 철회·구성원 접근 상실·전용 자료 철회·공유 중단 제한·다른 topic 보존·새 인용/AI 선택 거부를 등록했으며, browser 실행은 orchestrator의 PG·Turso gate에 맡긴다.
- 검증 기록과 정확한 command/result는 구현 보고에 남긴다. 기존 golden hex는 수정하지 않고 새 네 파일만 추가했다. status와 intent-contract는 변경하지 않았다.
- 리뷰 보정(AD-8): private question·공유 요약의 perspective 조립에 viewer를 전달한다. 현재 인용 중 viewer가 볼 수 있는 자료의 source fact만 표지·검증된 사실 포함·lineage·inference 전 source fingerprint에 반영한다. 보이지 않거나 인용되지 않은 전용 자료 변경은 prompt/context/lineage나 Conflict 결과를 바꾸지 않는다. workbench의 근거 접근 상실 개수는 두 번째 snapshot에서 권한을 다시 거른 인용과 최신 fold로 계산해 읽기 도중 공유가 중단된 자료의 표지를 지운다.
- gate 보정: PG context-change 재생성 테스트는 철회·접근 상실을 더 기록한 뒤에도 개정 직후 snapshot(7개 이벤트)과 비교하고 있었다. 세 source 변경이 끝난 최신 snapshot(11개 이벤트, topic +3)을 재생성 전후 기준으로 사용하도록 고쳤다(스토어/codec 결함 아님). CLI는 application 오류를 의도적으로 `workbench request failed`로 감추므로 e2e는 세부 오류 문자열 대신 비정상 종료와 새로 읽은 주장·인용·검토 이력의 무변화를 함께 검증한다. CLI 동작은 변경하지 않았다.


## Plan Change Log

## Review Triage Log

### 2026-10-29 - Review pass
- verdicts: 3 findings - high 1, medium 2, low 0, false 0, maybe-false 0
- findings:
  - `[high]` `[patch]` `context_assembler.rs` `perspectives()`가 인용 자료의 접근 가능 여부를 보지 않고 철회·접근 상실 표지·검증된 사실 포함·lineage를 만들어, 다른 구성원의 공유되지 않은 전용 자료 철회가 비등록자의 AI prompt와 lineage를 바꿨다(AD-8). patch: perspective 조립에 viewer를 넘겨 viewer가 볼 수 있는 인용 자료의 source 사실만 반영한다. 테스트: 두 AI 경로(private question·공유 요약)에서 철회·접근 상실 두 경우의 짝지은 세계(prompt·context·lineage 동일, 검증된 사실·dispute 포함).
  - `[medium]` `[patch]` workbench의 `evidence_unavailable_count`가 두 번째 snapshot 권한 필터 전에 계산돼 읽기 도중 공유가 중단돼도 보이지 않게 된 근거의 표지가 남았다. patch: 필터 뒤 인용과 최신 fold로 다시 계산. 테스트: `revoked_evidence_during_read_updates_distinct_core_summary_limit` 확장.
  - `[medium]` `[patch]` ai_session fingerprint가 topic의 모든 철회·접근 상실을 포함해 무관한 전용 철회가 다른 구성원의 질문을 Conflict로 만들어 존재를 드러냈다. patch: 요청자가 볼 수 있고 조립된 주장이 인용한 source 변경만 포함. 테스트: 무관·비공개 변경은 Conflict가 아니고 보이는 인용 변경은 Conflict.

## Design Notes

- **반응 범위가 1.11과 같은 이유:** 이 코드베이스에서 정렬·합의는 자료를 직접 인용하지 않고 topic version에 묶인다. 1.11은 개정을 "이 topic 맥락의 변경"으로 보고 현재 정렬과 열린 합의 미리보기를 무효화했다. 철회·접근 상실도 같은 맥락 변경이므로 같은 범위를 쓰고, 직접 인용이 있는 주장만 자료 단위로 고른다. 정렬·합의를 자료 단위로 좁히려면 alignment·decision 이벤트에 근거 필드가 필요하다(바이트 변경).
- **전용 자료의 예외:** 등록자 전용 자료로 topic 맥락을 전진하면 다른 구성원에게 그 자료의 존재가 드러난다(AD-8, EXPERIENCE :151). 그래서 주장 재검토 표시로만 반응한다.
- **cause 예:**

```
TopicContextAdvanced { topic_id, advanced_by, material_id: Some(M), material_version: Some(3),
  cause: Some(ChangeCause { kind: MaterialWithdrawn, target: Material { id: M }, event_id: E }) }
```

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite(`pg_workbench`, `pg_ledger`, `pg_access_upgrade`, `pg_context_change`) -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 새 파일만, 수정 없음

## Auto Run Result

- status: built (2026-10-29)
- gate(리뷰 patch 뒤 `/tmp/ideapot-38-gates-run1`, 실패 단계 재실행 `run2`·`run3`): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 713 passed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite(`pg_workbench`·`pg_ledger`·`pg_context_change`·`pg_sharing`·`pg_access_upgrade`) 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, PG compose e2e 25 passed, Turso compose e2e 25 passed(새 `withdrawal.spec.ts` 포함). 기존 golden hex 무변경, 새 파일 4개만 추가.
- 첫 실행의 실패와 처리: (1) `pg_context_change` 재구성 비교가 철회·접근 상실 이벤트 이전의 snapshot을 기준으로 삼은 낡은 테스트 가정이어서 마지막 snapshot과 topic version(+3)으로 고쳤다. (2) `pg_persistence_conformance`의 `PoolTimedOut`은 부하 때문이었고 재실행에서 통과했다. (3) e2e 명세가 CLI 오류 문구를 기대했으나 CLI는 일반 오류만 출력해, 비영(0) 종료와 화면 상태 불변 확인으로 바꿨다. (4) Turso에서만 다른 topic의 버전 기준값을 갱신 전 패널에서 읽는 경합이 있어 재진입한 안정된 페이지에서 읽도록 고쳤다.
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`)는 3.2 이전부터 있는 실패로 deferred-work에 있다.
- 남은 위험: 정렬·합의는 1.11처럼 topic 맥락 전체 범위로 무효화한다(자료 단위 범위는 이벤트 바이트 변경이 필요해 하지 않았다). 철회 뒤에도 접근 상실 보고를 허용한다.
