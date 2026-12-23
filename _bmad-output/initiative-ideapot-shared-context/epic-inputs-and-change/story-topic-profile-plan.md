---
title: '사안의 요구·제약·산출물·제품 오너 갱신'
type: 'feature'
ticket: '18'
created: '2026-12-22'
status: done
risk: 'high'
---

## Intent

CAP-1/I7: 구성원이 사안의 요구(requirements)·제약(constraints)·원하는 산출물(desired outputs)·제품 오너(product owner)를 버전 있는 명령으로 고치고 작업대(S-02 증거 영역의 "Topic profile")에서 현재 값과 변경 기록(버전별 값·사유·행위자·시각)을 다시 읽는다. 사용자 결정(2026-12-22): 제품 오너 재지정은 현재 제품 오너만, 현재 topic 구성원에게만 할 수 있고 접근 권한은 바뀌지 않는다. topic 생성자가 첫 제품 오너다.

## Invariant

- 새 topic stream 이벤트 `TopicProfileRevised{requirements, constraints, desired_outputs, product_owner, reason, revised_by}`는 네 항목을 한 번에 담는다. 최신 이벤트가 현재 프로필이고 프로필 버전은 이벤트 수다(0 = 아직 고친 적 없음, 텍스트는 비어 있고 오너는 `TopicOpened.owner_id`). 세 텍스트는 목적과 같은 규칙으로 content id를 유지하며 버전이 정확히 하나씩 오른다. 빈 텍스트는 "적지 않음"으로 허용하고 변경 사유는 필수다.
- 명령 경로는 목적 개정과 같다: 사람 확인 → 입력 검증 → topic 구성원 권한 → 멱등 재전송 → `domain::decide_profile` → CommitPort. 읽은 버전(`profile_version`)이 현재가 아니면 Conflict(아무것도 기록하지 않음), topic stream expected version이 동시 변경을 막는다.
- 오너가 바뀌는 명령(`product_owner`가 현재 오너와 다름)은 행위자가 현재 오너이고 대상이 현재 topic 구성원일 때만 받는다. 오너를 그대로 두는 수정에는 오너의 구성원 여부를 묻지 않는다(오너가 구성원이 아니게 되어도 텍스트 수정이 막히지 않는다). 재지정은 구성원·관련 구성원·접근 사실을 바꾸지 않는다.
- 하류 처리는 목적 개정과 같다: topic stream 이벤트라 topic 버전이 오르고(`evolve_topic_access`, 접근 버전 projection, 알림 `ChangeKind::Topic`), 그 버전에 묶인 정렬·합의는 현재가 아니게 된다. 별도 `TopicContextAdvanced`·`AlignmentInvalidated`는 쓰지 않는다. 기존 이벤트 바이트·golden은 바꾸지 않는다. migration 없음(이벤트 소싱 snapshot).
- AI 맥락 조립은 바꾸지 않는다. 목적 개정도 AI 파생물을 stale로 만들지 않고(stale은 증거·불변 조건·주장 lineage에 한정) 프롬프트는 제목·목적·관점만 쓴다. 프로필 세 텍스트를 프롬프트에 넣으면 모든 조립 버전 문자열과 기존 프롬프트 바이트가 바뀌므로 이 티켓 밖이다.

## Files

- domain: `topic.rs`(이벤트·`decide_profile`·`evolve_workbench`·오류), `lib.rs`, `access.rs`(알림·접근 버전), 닫힌 목록 `artifact/mod.rs`·`comment.rs`·`constitution/mod.rs`·`substrate/mod.rs`
- application: `workbench.rs`(Fold·읽기 `profile_wire`·`ReviseProfile` 처리), `ports/persistence.rs`(`workbench_topic_of`), projection/anchoring/round_opening/delivery 닫힌 목록, 테스트 `tests/workbench.rs`, conformance `persistence/topic_profile.rs`
- adapters: `event_wire.rs`, `ledger_codec.rs`, `pg|turso/topic_store.rs`
- wire: `workbench.rs`(`ReviseProfile`, `TopicProfileWire`, `ProfileHistoryWire`)
- web: `topic_forms.rs`(ProfileSpec·폼), `workbench.rs`(`TopicProfileSection`), `topic_frame.rs`, `form.rs`(`Landing::Profile`), i18n `// <3.18>` 블록
- e2e: `topic-workbench.spec.ts`(새 케이스), `support.ts`(폼 이름)

## Tests

- domain `tests/workbench.rs`: 버전 규칙, 오너 재지정 규칙(비오너·비구성원·유지·전 오너) — 변경 없이는 `decide_profile`이 없어 컴파일 실패.
- application `tests/workbench.rs`: 구성원이 텍스트 수정, 다른 구성원이 값·이력을 읽음, 낡은 버전 Conflict, 재전송 replay, 외부인 거부, 비오너 재지정·비구성원 대상 거부, 재지정 뒤 접근 불변 — `ReviseProfile`이 없어 실패.
- conformance `topic_profile`: memory·Turso·PG가 같은 명령 경로 결과를 낸다(핸들을 아는 backend는 오너 재지정 규칙까지).
- web `topic_forms.rs` 단위, e2e 새 케이스(네 항목 변경, 다른 구성원 읽기, 비오너 재지정·비구성원 지정 거부, 오너 재지정).

## Residual risk

- 현재 오너가 topic 구성원에서 빠지면 오너 재지정은 누구도 못 한다(사용자 결정: 현재 오너만). 텍스트 수정은 계속 가능하다.
- 프로필 이벤트 golden hex는 이 환경에서 실행 없이 만들 수 없어 더하지 않았다(`workbench_golden.rs`에 케이스를 더하고 파일을 생성해야 한다).
- AI 프롬프트에 세 텍스트를 넣을지는 별도 결정이다.

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 2 findings — patch 2
- findings:
  - `[P2]` `[patch]` Browser locators matched current values and history alike.
  - `[P2]` `[patch]` Ownership checks were skipped on backends without handles.

## Auto Run Result

**Summary.** Requirements, constraints, outputs and product owner are versioned and editable; only the owner reassigns.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
