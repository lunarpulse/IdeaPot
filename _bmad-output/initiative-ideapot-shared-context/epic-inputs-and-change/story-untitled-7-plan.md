---
title: '오프라인 기록 입력: 기록자·시각·참여 맥락, 인용과 해석 구분, 누락 표시'
type: 'feature'
ticket: '7'
created: '2026-10-28'
status: 'ready-for-dev'
baseline_revision: ''
route: 'full'
route_source: 'auto'
risk: 'medium'
review: ''
review_source: ''
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/epic-inputs-and-change.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-inputs-and-change/story-untitled-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 회의·종이 기록처럼 구성원이 직접 가진 오프라인 기록을 등록할 길이 없다. 기록자·알려진 시각·참여 맥락, 직접 인용과 기록자 해석의 구분, 그리고 "기록이 없다"는 사실을 남길 수 없어서 기록 없는 논의가 빈칸으로 사라지거나 복원된 것처럼 보일 위험이 있다.

**Approach:** 자료 등록에 오프라인 기록 입력을 더한다. 기록 종류는 직접 기록(인용 있음), 기록자 설명(인용 없음), 누락 기록(기록 없음) 세 가지다. 직접 기록만 근거로 쓸 수 있고, 설명과 누락은 기존 미확인 경로로 근거·AI 맥락·공유에서 빠진다. S-05는 기록자·알려진 시각·참여 맥락과 인용·해석을 따로 보이고, 누락은 "근거 아님"으로 보인다.

## Boundaries & Constraints

**Always:**

- 이벤트 `MaterialRegistered`에 optional `offline { kind, participation_context }`를 더한다. `kind`는 `Record` | `Explanation` | `Missing`. None이면 key를 생략해 기존 이벤트 바이트와 golden은 그대로다.
- 본문(ContentRef)은 application이 구조화된 wire 필드에서 고정 표지 블록으로 만든다: `[quote]` 블록(직접 인용), `[interpretation]` 블록(기록자 해석), 누락이면 `[missing record]` 블록(사유). 3.5·3.6의 표지 관례를 따른다.
- 필수: 모든 종류에 참여 맥락(누가 어떤 역할로 있었는지, 자유 텍스트). `Record`는 인용 필수·해석 선택, `Explanation`은 해석 필수·인용 없음, `Missing`은 사유 필수·인용과 해석 없음. 길이 상한은 입력 예산 config에서 읽는다.
- 기록자는 등록한 principal(`registered_by`)이고, 알려진 시각은 기존 `authored_at_micros`(비면 "Unknown")를 쓴다.
- 미확인 판정을 한 곳으로 모은다. 버전 단위 `is_unconfirmed()`가 첨부 미확인과 오프라인 `Explanation`·`Missing`을 함께 판정하고, 근거 거부·AI 맥락 제외·공유 제외는 그 판정만 쓴다.
- `MaterialWire`에 `unconfirmed: bool`(serde default)을 더하고 web `citable()`은 문자열 대신 이 값을 쓴다. 상태 label은 첨부는 기존 그대로, 오프라인 설명은 "Recorder explanation — not verified", 누락은 "Missing record — not evidence"다.
- 입력 예산 config를 한 단계 올리고 `offline { max_quote_chars, max_interpretation_chars, max_context_chars, max_reason_chars }`를 fixture 기준 값(20000, 4000, 1000, 1000)으로 둔다.
- 채널 label은 "Offline record"다. 같은 요청 재전송은 기존 idempotency digest로 replay된다.

**Never:**

- 오프라인 기록에 파일을 붙이지 않는다. 첨부는 기존 PDF·DOCX·이미지 채널로 따로 등록한다.
- AI가 누락 기록을 채우거나 요약에 복원하지 않는다. AI 맥락에 누락·설명 기록의 본문을 넣지 않는다.
- 오프라인 기록의 개정을 만들지 않는다. 오프라인 자료에 대한 개정 요청은 "Offline records cannot be revised; register a new record"로 거부한다.
- 참석자를 topic 구성원과 연결하거나 접근 모델을 바꾸지 않는다(참여 범위 이의는 epic officialization 소유).
- 기존 MD·PDF·DOCX·이미지 동작과 기존 이벤트 바이트를 바꾸지 않는다. migration을 만들지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 직접 기록 | 인용 + 해석 + 참여 맥락 + 알려진 날짜 | v1 등록, `kind=Record`, 본문 `[quote]`·`[interpretation]` 블록, 근거 후보·AI 자료에 나타남 | 없음 |
| 기록자 설명 | 해석 + 참여 맥락, 인용 없음 | 등록, 미확인, 근거 후보·AI·공유에서 빠짐 | 서버 직접 인용은 미확인 오류 |
| 누락 기록 | 사유 + 참여 맥락 | 등록, "Missing record — not evidence", 근거·AI·공유에서 빠짐 | 서버 직접 인용은 미확인 오류 |
| 필수 누락 | 종류별 필수 필드 빈 값, 참여 맥락 빈 값 | commit 없음 | Invalid, 빠진 필드를 말하는 메시지 |
| 금지 조합 | `Missing`에 인용 또는 해석, `Explanation`에 인용 | commit 없음 | Invalid |
| 길이 초과 | 어느 필드든 상한 초과 | commit 없음 | Invalid, 상한을 말하는 메시지 |
| 시각 미상 | 날짜 비움 | "Unknown"으로 보임 | 없음 |
| 개정 시도 | 오프라인 자료에 ReviseMaterial | commit 없음 | Invalid: "Offline records cannot be revised; register a new record" |
| 재시도 | 같은 요청 재전송 | 첫 결과 replay | 없음 |

</intent-contract>

## Code Map

- `crates/domain/src/source.rs` -- `OfflineRecord`·`OfflineKind`, `MaterialRegistered.offline`, canonical encoding(None 생략), 버전 단위 미확인 판정, decide 검증
- `crates/domain/tests/workbench.rs`, `workbench_golden.rs`, `golden/` -- 종류별 decide 테스트와 오프라인 등록 golden
- `crates/wire/src/workbench.rs` -- `RegisterMaterial.offline` 입력 필드, `MaterialWire`의 `unconfirmed`·오프라인 표시 필드
- `crates/application/src/input_budget.rs`, `config/input-budget.json`, `crates/server/tests/ai_input_budget_config.rs` -- 예산 version 증가와 `offline` 절
- `crates/application/src/services/workbench.rs` -- 오프라인 등록 분기, 본문 블록 구성, 개정 거부, label·channel, 미확인 판정 단일화
- `crates/application/src/services/ai_session.rs`, `sharing.rs` -- 단일 미확인 판정 사용 확인
- `crates/application/src/testkit/conformance/persistence.rs` -- 오프라인 등록 왕복 시나리오(세 backend)
- `crates/web/src/workbench.rs`, `crates/web/src/sharing.rs` -- 입력 선택(파일 / 오프라인 기록), 종류별 필드, S-05 표시, `citable()`의 `unconfirmed` 사용, 새 오류 매핑
- `e2e/topic-workbench.spec.ts` 또는 새 `e2e/offline-records.spec.ts`(+ `playwright.config.ts` testMatch, README spec 목록) -- 세 종류 흐름
- `README.md` -- 오프라인 기록 절

## Tasks & Acceptance

**Execution:**

- [ ] domain -- 오프라인 타입·검증·미확인 판정, 테스트와 golden
- [ ] wire·budget -- 새 필드와 config 증가, 파싱 테스트, e2e·서버 config 테스트 갱신
- [ ] application -- 등록 분기·본문 블록·개정 거부·label, I/O matrix 단위 테스트, 근거·AI·공유 제외 테스트
- [ ] testkit -- 세 backend conformance 시나리오
- [ ] web -- 등록 폼 오프라인 입력, S-05 표시, `citable()` 교체, 오류 매핑과 단위 테스트
- [ ] e2e·README -- 직접 기록·설명·누락 흐름

**Acceptance Criteria:**

- Given 직접 기록이 등록됐을 때, when S-05를 열면, then 기록자·알려진 시각·참여 맥락과 "Direct quote"·"Recorder interpretation"이 따로 보이고 주장 근거로 인용할 수 있다.
- Given 누락 기록과 기록자 설명, when 주장 근거 후보와 AI 자료 선택을 열면, then 둘 다 나타나지 않고 S-05에 각 상태 label과 사유가 보인다.
- Given PG·Turso compose, when 등록된 e2e 전체를 돌리면, then 모두 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

## Design Notes

- **직접 기록만 근거인 이유:** MD 자료처럼 구성원이 제공한 실제 기록의 인용은 근거가 될 수 있다. 인용 없는 설명은 3.6 이미지 해석과 같은 "사람의 해석"이라 검증 사실로 쓰지 않는다. 누락은 내용이 없으므로 근거가 될 수 없다(spec CAP-2, EXPERIENCE S-05 :132·:208·:266).
- **블록 본문:** 인용·해석은 wire에서 구조화해 받고 저장은 고정 표지 블록이다. 버전·content store·본문 표시를 그대로 쓰고 migration이 없다. 예:

```
[quote]
"다음 주까지 초안을 돌린다" — 회의록 2쪽

[interpretation]
일정 합의로 읽었다.
```

- **개정 거부:** 오프라인 기록의 종류 전환(누락 → 직접 기록)은 새 기록 등록으로 남겨 이력이 덮이지 않게 한다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `RUST_LOG` 해제, 공유 `CARGO_TARGET_DIR=/mnt/build/cargo`)
- `cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg -- -D warnings` -- expected: exit 0
- `cargo test --workspace` -- expected: exit 0
- `DATABASE_URL=… cargo xtask conformance`; PG ignored suite(`pg_workbench`, `pg_ledger`, `pg_access_upgrade`, `pg_context_change`) -- expected: exit 0
- RustFS가 있는 PG·Turso compose e2e -- expected: 전체 spec 통과
- 라이선스 deny와 NOTICE diff -- expected: exit 0
