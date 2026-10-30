---
title: 'S-07 무효화 사유 표시(원인 유형별, read-side)'
type: 'feature'
ticket: '14'
created: '2026-10-31'
status: 'built'
baseline_revision: 'b52d16d8eccb80d42bb4a7431f7cb4ed4c68afff'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-untitled-8-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-objection-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-invariant-impact-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** S-07은 무효화된 이해 확인에 원인 유형별 사유를 보이지 않는다. 자료 개정·철회·접근 상실의 `AlignmentInvalidated` cause는 `invalidation`에 material 문구로만 쓰이고, 3.11(주장 정정)과 3.13(불변 조건 개정) cause는 일반 "Topic context changed — review your understanding again."로만 보인다. 구성원은 왜 다시 확인해야 하는지 알 수 없다.

**Approach:** read-side만 바꾼다. S-07의 무효화된 확인이 `AlignmentInvalidated`(또는 확인 시점 버전과 현재 사이의 `TopicContextAdvanced`)의 cause를 읽어 원인 유형마다 해당 사유 문구를 보이고, cause가 없는 이전 이벤트는 기존 문구 그대로 둔다. 새 이벤트·필드(영속)·migration은 없고 wire에는 선택적 사유 필드만 더한다.

## Boundaries & Constraints

**Always:**

- 사유 유형과 문구(보는 사람이 볼 수 있는 사실만 쓴다): `MaterialRevised` — 기존 "“<title>” changed from vN to vM" 유지; `MaterialWithdrawn` — "“<title>” was withdrawn"(기존); `MaterialAccessLost` — "“<title>” original location unavailable"(기존); `ClaimCorrected` — "A claim was corrected after an objection: “<claim 본문 발췌>” <이전 상태> → <새 상태>"; `InvariantRevised` — "Invariant “<statement 발췌>” was revised to v<N>". cause가 없는 이전 `TopicContextAdvanced`·`AlignmentInvalidated`는 지금과 같은 문구다. 문구는 3.8·3.11·3.13이 이미 쓰는 용어와 맞춘다.
- 사유 원천은 cause의 `event_id`가 가리키는 source 이벤트를 현재 topic snapshot에서 확인해 읽는다(자료는 보는 사람이 볼 수 있을 때만 제목을 쓰고 그렇지 않으면 제목 없는 일반 문구, 등록자 전용 자료의 존재를 새로 드러내지 않는다). source를 찾을 수 없거나 검증이 안 되면 일반 "Topic context changed — review your understanding again."로 안전하게 떨어진다(조용히 버리지 않는다).
- 한 무효화에 cause가 여러 개면(여러 번의 변경) 모두 순서대로 보이고 같은 이벤트의 중복은 한 번만 보인다. S-08(합의)의 맥락 변경 설명도 같은 사유 해석기를 재사용해 같은 문구를 쓴다(이미 있는 material 문구와 일치).
- 보는 사람 권한: 이해 확인은 소유자만 본다. 사유는 claim 본문·불변 조건 문구처럼 topic 구성원에게 이미 보이는 사실만 쓰며, 숨은 인용 자료·등록자 전용 자료 정보는 쓰지 않는다.
- 새 wire 필드는 `#[serde(default)]`, 비면 생략한다. 기존 JSON·golden·ledger 바이트는 그대로다.

**Never:**

- 새 persisted 이벤트·필드·migration·`ChangeKind`를 만들지 않는다. cause를 만드는 쪽(3.8·3.11·3.13)의 동작을 바꾸지 않는다.
- 사유로 확인을 자동 갱신하거나 합의를 바꾸지 않는다. S-07의 확인·입장 입력 흐름은 바꾸지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 자료 개정 | `AlignmentInvalidated{MaterialRevised}` | 기존 "changed from vN to vM" 문구 | 없음 |
| 철회·접근 상실 | 해당 cause | 기존 문구 | 없음 |
| 주장 정정 | `ClaimCorrected` cause | "A claim was corrected after an objection: …" 이전→새 상태 | 없음 |
| 불변 조건 개정 | `InvariantRevised` cause | "Invariant “…” was revised to v<N>" | 없음 |
| cause 없음 | 이전 이벤트 | 기존 문구 그대로 | 없음 |
| source 불명 | source 이벤트를 못 찾음·topic 불일치 | 일반 "Topic context changed" | 없음 |
| 숨은 자료 | 보는 사람이 못 보는 자료 cause | 제목 없는 일반 문구, 존재 비노출 | 없음 |
| 여러 cause | 연속 변경 | 모두 순서대로, 중복 없음 | 없음 |
| 다른 topic | 다른 topic | 사유 없음 | 없음 |
| S-08 | 합의 맥락 변경 설명 | S-07과 같은 사유 문구 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/services/{understanding.rs,agreement.rs}` -- cause→사유 해석기(공유), 안전한 fallback
- `crates/wire/src/understanding.rs`(필요 시 `agreement.rs`) -- 선택적 사유 필드
- `crates/web/src/{understanding.rs,agreement.rs}` -- 원인별 문구 표시, 기존 문구 유지
- `crates/application/tests/{understanding,agreement,context_change,objection_impact,...}.rs` -- 유형별·fallback·숨은 자료·중복·S-08 일치 테스트, 기존 단정 보존
- `e2e/s07-reasons.spec.ts`(새) 또는 기존 spec 확장, `e2e/playwright.config.ts` testMatch, README spec 목록

## Tasks & Acceptance

**Execution:**

- [ ] application -- 사유 해석기와 S-07·S-08 연결, 테스트
- [ ] wire·web -- 선택적 사유 필드와 문구 렌더링, web 테스트
- [ ] e2e·README -- 원인 유형(자료 개정·주장 정정·불변 조건 개정)마다 무효화된 확인의 사유와 cause 없는 기존 문구

**Acceptance Criteria:**

- Given 자료 개정·주장 정정·불변 조건 개정 각각으로 무효화된 이해 확인, when S-07을 열면, then 원인 유형에 맞는 사유가 보인다.
- Given cause 없는 이전 이벤트로 무효화된 확인, when 열면, then 기존 문구가 그대로 보인다.
- Given 보이지 않는 자료나 찾을 수 없는 source, when 열면, then 존재를 새로 드러내지 않는 일반 문구가 보인다.
- Given 기존 golden과 ledger 바이트, when 테스트를 돌리면, then 그대로다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

- `services/context_reason.rs` 하나로 S-07·S-08의 source 검증과 표시 문구를 공유한다. 현재 권한 snapshot에서 source event id·stream·topic·kind·target을 확인하며, 숨은 자료/검증 불가 source는 제목·id 없이 일반 문구로 남긴다. claim은 인용 자료를 읽지 않고 기존 본문과 source 직전/직후 검토 상태만 쓴다.
- 확인/진술 버전 뒤의 topic 맥락 변경과 해당 alignment 무효화를 순서대로 합쳐 source event id로 중복 제거한다. 불변 조건 개정은 별도 맥락 전진 이벤트 없이 개정 source 자체를 쓴다. 같은 source의 명시적 alignment cause가 어긋나면 추론한 cause로 덮어 숨기지 않고 일반 fallback을 보인다.
- 자료의 기존 S-07 전체 문구(`No longer current`, Topic 버전, 원본 변경 사유 포함)를 유지하고 S-08도 새 사유가 있으면 같은 문구를 쓴다. cause 없는 옛 material 이벤트와 빈 사유 DTO는 기존 렌더링 경로를 유지한다. claim/불변 조건 발췌는 Unicode 문자 160개 후 `…`로 제한한다.
- wire에는 비어 있으면 생략하고 누락 시 빈 벡터인 `invalidation_reasons`(S-07), `reasons`(S-08)만 추가했다. persisted 이벤트·migration·ChangeKind·기존 golden은 수정하지 않았다.
- 유형별·다중/중복 원인·source 불명/다른 topic·숨은 자료·옛 cause 없음·S-08 문구 일치 application 테스트, wire 호환성 4개와 web SSR 표시 테스트를 추가했다. 최초 통합 검사에서 같은 id의 잘못된 명시 cause가 topic source에 가려지는 중복 제거 결함을 고쳐 재검사했다.
- `s07-reasons.spec.ts`의 실제 자료 개정·공개 근거 이의 수용·불변 조건 개정 세 흐름을 등록하고 README spec 목록을 갱신했다. 기존 objection/invariant-impact 및 S-08 자료 문구를 검사하는 withdrawal/stale/kf2-demo 기대값도 새 공용 문구에 맞췄다. 현재 seed/명령은 cause 없는 과거 이벤트를 만들 수 없어 그 경우는 application/web에서 검증한다(영속 이벤트를 조작하는 e2e는 만들지 않음).
- 지정 범위 통합 검증: `cargo test -p ideapot-domain -p ideapot-application -p ideapot-wire -p ideapot-web --features ideapot-web/server`, 변경 3개 crate의 all-targets clippy(`-D warnings`), web wasm check가 모두 exit 0이다. 로그는 `/tmp/ideapot-s07-314-moyxd4hi/`에 있다. PG·Turso compose/browser 전체 e2e와 repo-wide gate는 실행 금지 범위이므로 미검증이며, adapter는 변경하지 않았다.
- 리뷰 4건 보정: S-07의 cause 없는 material 무효화 문구는 뒤의 원인별 사유와 함께 남긴다(이력도 같은 CheckRecord 경로 사용). S-08은 새 사유가 있으면 application에서 legacy material 설명과 source 사유를 topic 버전 순으로 병합해 완전한 `reasons` 목록을 만든다. legacy-only 응답의 빈 목록/기존 렌더링은 그대로다.
- 중복 제거 전에 모든 topic/alignment 명시 cause를 각각 검증하며, 같은 source id 중 하나라도 불일치하면 한 번의 일반 fallback을 유지한다. material 반응의 id·version도 source 당시 버전과 대조해 불일치 시 상세 DTO를 만들거나 `Unavailable`로 실패하지 않는다.
- 새 회귀 검사는 legacy 변경이 앞/중간/뒤에 있는 S-08 순서·S-07 legacy 상세 보존, 잘못된 topic kind/target과 유효 alignment cause의 중복, material id/version 누락·불일치 여섯 경우의 성공 조회와 일반 fallback, 양쪽 SSR 표시를 다룬다. 보정 후 application/wire/web(server) 전체 지정 crate 테스트, 세 crate all-targets clippy, wasm check 모두 exit 0이다(`review-tests.log`, `review-clippy.log`, `review-wasm-check.log`).


## Plan Change Log

## Review Triage Log

### 2026-10-31 - Review pass (gpt-6.1-terra high)
- verdicts: 4 findings - high 0, medium 4, low 0, false 0, maybe-false 0
- findings:
  - `[medium]` `[patch]` cause 없는 legacy material 무효화 뒤 cause 있는 변경이 생기면 S-07이 `invalidation_reasons`만 그려 legacy의 제목·버전·사유가 사라졌다. patch: legacy 상세를 먼저 보이고 뒤 사유를 잇는다.
  - `[medium]` `[patch]` S-08도 `change.reasons`가 생기면 legacy `change.changes` 설명을 버렸다. patch: application이 legacy 변경과 해소된 cause를 topic 버전 순서로 합친다.
  - `[medium]` `[patch]` 잘못된 `TopicContextAdvanced` cause가 같은 event id의 유효한 alignment cause로 중복 제거돼 S-07이 일반 fallback 대신 구체 사유를 보였다. patch: 중복 제거 전에 모든 명시 cause를 검증하고 불일치가 하나라도 있으면 일반 fallback 하나를 유지한다.
  - `[medium]` `[patch]` source는 맞지만 반응의 material id·version이 source와 다르면 `source_change_reason` 조회가 None이 되어 읽기 전체가 `Unavailable`로 실패했다(S-08 같은 패턴). patch: 필드를 source 당시 값과 대조하고 불일치 시 일반 사유로 성공한다.

## Design Notes

- **read-side만인 이유:** 원인은 이미 3.8·3.11·3.13이 cause로 기록한다. 표시에 새 사실이 필요 없다.
- **source를 다시 확인해 읽는 이유:** cause는 종류·대상·이벤트 id만 담는다. 제목·상태·문구는 보는 사람의 현재 권한으로 source에서 읽어야 숨은 자료가 새지 않는다.
- **S-08과 해석기를 공유하는 이유:** 같은 변경이 두 화면에서 다른 말로 보이면 혼란스럽다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0(기존 golden 파일 무변경 포함)
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
- `git diff --stat <baseline> -- crates/domain/tests/golden/` -- expected: 변경 없음

## Auto Run Result

- status: built (2026-10-31)
- gate(리뷰 patch 뒤 `/tmp/ideapot-314-gates-run1`, 단일 실행 전체 통과): fmt·workspace clippy(pg)·clippy(s3)·clippy(extract) 0, `cargo test --workspace` 826 passed / 0 failed, extraction 0, local blob·RustFS s3 blob 0, PG 18.6 ignored suite 0, `cargo xtask conformance`(세 backend) 0, `cargo xtask verify` 0, wasm build 0, 라이선스 deny·NOTICE diff 0, PG compose e2e 40 passed, Turso compose e2e 40 passed(새 `s07-reasons.spec.ts` 세 시나리오 포함). golden hex 무변경.
- 리뷰는 gpt-6.1-terra high(`reviewer`)로 수행했다. 지적 4건(medium)은 모두 patch로 닫았다.
- 실패로 남은 것: wasm32 clippy(`crates/web/src/live_updates.rs:160` `clone_on_copy`)는 3.2 이전부터 있는 실패로 deferred-work에 있다.
- 남은 위험: cause 없는 옛 이벤트는 seed·현재 명령으로 만들 수 없어 e2e가 아니라 application·web 테스트로만 덮는다.
