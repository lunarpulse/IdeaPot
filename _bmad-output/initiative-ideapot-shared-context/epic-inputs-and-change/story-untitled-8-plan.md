---
title: '자료 철회·원본 접근 상실과 변경 원인(cause) 기록'
type: 'feature'
ticket: '8'
created: '2026-10-28'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'high'
review: ''
review_source: ''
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

- [ ] domain -- cause 타입, 두 이벤트, optional 필드, decide/evolve, 새 golden과 옛 바이트 decode 테스트
- [ ] application -- action·반응 batch·단일 판정·주장 표지·viewer 제한, I/O matrix 단위 테스트, 롤백·재시도·경합 테스트(1.11 context_change 패턴)
- [ ] adapters·testkit -- 매핑과 세 backend conformance 시나리오
- [ ] wire·web -- action·표시·통제, web 단위 테스트
- [ ] e2e·README -- 공개 자료 철회, 접근 상실, 전용 자료 철회, viewer 제한, 다른 topic 무변화

**Acceptance Criteria:**

- Given 공개 자료를 인용한 주장과 현재 정렬·열린 합의가 있을 때, when 등록자가 철회하면, then 이 topic의 그 주장·정렬·합의에만 재검토가 보이고 다른 topic은 그대로이며 S-05에 철회 사유가 보인다.
- Given 철회·접근 상실 자료, when 새 근거로 인용하거나 AI 자료로 고르면, then 둘 다 거부되고 후보 목록에 나타나지 않는다.
- Given 공유 중단으로 인용 근거가 안 보이게 된 viewer, when S-05와 주장 카드를 열면, then 제목 없이 개수와 "a limit of independent review, not a rebuttal"이 보이고 주장 상태는 바뀌지 않는다.
- Given 기존 golden과 기존 ledger 바이트, when 테스트를 돌리면, then 그대로 encode·decode된다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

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
