---
title: '전문가 요청 작성기: 기존 답 조회가 끝나기 전에는 미리보기를 열지 않음'
type: 'bugfix'
ticket: '12'
created: '2026-12-22'
status: done
risk: 'low'
---

## Intent

전문가 요청 작성기는 질문 입력 후 600 ms debounce로 기존 답을 조회하지만, 조회가 끝나기 전에도 "Preview request"(그리고 보내기)가 열렸다. 기존 답을 보기 전에 같은 질문을 다시 보낼 수 있었다.

## Invariant

현재 질문 텍스트(수신자+질문 key)의 조회가 끝나기(빈 결과·결과 있음·실패) 전에는 미리보기가 열리지 않는다. 눌렀을 때 조회 중이면 안내(`Checking for earlier answers first…`)만 보이고, 조회가 비어 끝나면 자동으로 열린다. 기존 답이 있거나 조회가 실패하면 그것이 먼저 보이고(실패는 alert) 미리보기는 열리지 않으며 `Choose Preview request again to continue.` 후 다시 누르면 열린다. 편집은 대기 의도를 지우고, 미리보기 이후 편집의 무효화는 기존 그대로다.

## Files changed

- `crates/web/src/answer_reuse.rs`: `LookupOutcome`, `ExpertAnswerReuse.onsettled`, 조회 실패 표시.
- `crates/web/src/expert_forms.rs`: `PreviewIntent`, 작성기의 gate.
- `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs`: `ExpertLookupPending`, `ExpertLookupContinue`.
- `e2e/expert-response.spec.ts`: 조회 응답을 잡아 두는 사례.

## Tests

`e2e/expert-response.spec.ts` "the request preview waits for the earlier-answer lookup…": 수정 전에는 조회가 잡혀 있어도 Preview가 즉시 열려 `requestPreview` count 0 단언이 실패한다.

## Residual risk

질문 길이 3 미만은 조회 없이 즉시 비어 끝난다. 4.13의 AI 수신자 제안은 이 작성기에 따로 더해진다(미구현).

## Review Triage Log

### 2026-12-22 — Review pass
- verdicts: 3 findings — patch 3
- findings:
  - `[P2]` `[patch]` A-B-A edits reused an earlier settlement; settlement follows the lookup instance.
  - `[P2]` `[patch]` A lookup that never returned blocked Preview; it times out as a failure.
  - `[P2]` `[patch]` Pasting identical text cleared a settled lookup; only a changed value clears it.

## Auto Run Result

**Summary.** Preview opens only after the earlier-answer lookup of the current question has ended.

**Verification.** clippy (pg features and wasm), workspace tests, memory/Turso/PostgreSQL conformance, xtask verify and the Turso compose e2e (381/381) passed at 492c0be; on PostgreSQL every spec that failed in the full run passed in the reruns.
