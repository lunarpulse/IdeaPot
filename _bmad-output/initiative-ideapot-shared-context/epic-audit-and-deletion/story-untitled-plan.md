---
title: '8.3 파일·직접 입력의 의존 사본을 찾고 다시 쓰지 못하게 한다'
type: 'feature'
ticket: '3'
created: '2026-12-17'
status: 'done'
baseline_revision: '5eaf8cf1d36fcffc088c38fae155e25d77f3dab5'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-tracer-s-05-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.1은 직접 입력 텍스트의 삭제 요청과 원문 자체의 읽기·재사용 차단만 만들었다. 같은 원문에서 나온 AI 답변·공유 요약처럼 원문 본문을 담은 사본은 요청 뒤에도 소유자와 공유 수신자에게 읽히고 다음 AI 입력·요약·공유에 다시 쓰인다. 파일(첨부)과 오프라인 기록은 요청 자체가 거절된다. 어떤 사본이 제거 대상인지 목록도 없어 8.5의 실삭제와 8.8의 완료 판정이 붙을 곳이 없다.

**Approach:** 삭제 요청 이벤트(원인 ID와 자료 버전)에서 출발해, 원문 각 버전(직접 텍스트·파일 원본 blob·추출본·이미지 해석·오프라인 기록과 참여 맥락)과 그 본문을 입력으로 쓴 AI 출력을 원장의 기록된 입력만 따라 추적한다(새 이벤트·필드·migration 없음). 의존 AI 출력은 기존 stale 경로에 새 사유 `SourceDeletionRequested`로 들어가 읽기에서는 본문이 가려지고 맥락·요약 선택·공유·재사용에서 빠지며, 그 출력을 입력으로 쓴 다음 단계 출력도 같은 사유를 받는다. 8.5가 쓸 버전별 제거 대상 목록과 추적 완결 여부를 읽기 모델로 낸다. 요청 지원 범위를 파일·오프라인 기록까지 넓힌다(권한은 8.1 그대로). 선행: 8.1, 3.7, 3.10.

## Boundaries & Constraints

**Always:**

- **권한 불변:** 요청 권한은 8.1 그대로(등록자와 그 토픽의 지속된 관리자). 읽기·철회·접근 상실 권한으로 넓히지 않는다. 채널만 넓힌다: 첨부(PDF·DOCX·Markdown·이미지)와 오프라인 기록은 허용, connector 자료는 8.4까지 `DeletionUnsupported`.
- **사본의 정의:** 원문 본문·제목을 모델 입력으로 담은 출력만 의존 사본이다. 기록된 경로는 (1) 요약 `materials`와 주장 초안 요청의 고정 자료, (2) 출력 `used_content`가 그 자료 어느 버전의 `ContentRef`(제목·본문·위치·참여 맥락)를 포함, (3) 그 자료 stream 이벤트가 `used_event_ids`에 있음, (4) 위 출력을 선택·입력으로 쓴 출력(요약의 `turns`, 이전 대화, 자동 질문 연쇄)의 전이 폐쇄다. 주장이 자료를 인용했을 뿐인 출력은 사본이 아니다. 주장·반론·결정 문구는 구성원이 쓴 기록이므로 막거나 제거 대상에 넣지 않는다(8.1 경계 유지).
- **가시성과 무관한 차단, 가시성에 묶인 노출:** 출력 소유자와 공유 수신자의 읽기에서 본문은 요청 직후 가려지고 사유 종류만 보인다. 자료 제목·ID·요청자·사본 개수는 어떤 응답에도 새로 실리지 않는다. 다른 구성원의 Only-me 사본(그의 비공개 출력·공유 전 요약)은 요청자·관리자·제3자의 읽기·진행 행·SSE·attention·count·바이트에 어떤 변화도 만들지 않는다. 제거 대상 목록의 `visible_to(viewer)`는 그 사람이 볼 수 있는 자료와 자기 출력·자기에게 공유된 출력만 돌려준다.
- **fail-closed:** 요청 뒤 새 출력·재생성·재색인·접근 복원·공유 재개·재시도 어느 경로도 차단을 풀지 않는다. 모델 입력에 자료 본문·제목을 담는 모든 경로(요약, 주장 초안, 폭·깊이 점검, 직접 공유)는 마지막 snapshot 재확인과 자료 stream version pin에서 요청 commit에 지며 `Conflict`로 끝난다. 이미 전달한 바이트는 회수하지 않는다.
- **원장 도출:** 의존 판정은 읽을 때 원장·세션 읽기 모델에서 매번 계산하며 저장하지 않는다. 읽기 모델은 투영이 아니라 원장·세션 포트의 재읽기이므로 버릴 투영은 없고, 세 backend가 같은 읽기에서 같은 결과를 낸다. 정본 이벤트·golden·저장 JSON·복구 효과 바이트를 바꾸지 않는다.

**Never:** 실제 삭제·본문 제거·blob 삭제·백업 재적용(8.5–8.7), connector 자료(8.4), 완료·"삭제됨" 표시나 판정(8.8·8.9), 외부 전달 회수·자동 통지, 새 삭제 권한·역할·관리자 화면, 새 ledger 이벤트·필드·migration·recovery tag, 주장·반론·결정 문구 차단, 모델이 stale 필드를 정하게 하는 것. 현재 존재하지 않는 검색 인덱스·embedding·캐시를 만들지 않는다: 제거 대상 종류는 닫힌 enum이라 새 저장소가 생기면 컴파일이 깨져 대상 추가를 강제한다.

## I/O & Edge-Case Matrix

| 상태 | 동작 | 기대 결과 |
|---|---|---|
| 자료 M(두 버전), B의 답변 A(M 본문 사용), 요약 S(A와 M 선택), 무관 자료 U와 그 답변·요약. 권한자가 M 삭제 요청 | 소유자·수신자 읽기, 다음 질문·요약·공유 선택·미리보기·확정 | A·S 본문 없음+사유, 맥락·선택·공유 거부. U 계열은 바이트까지 그대로 |
| 요청 뒤 새 질문·요약·초안·점검에 M을 포함하려 함 | 생성 시도 | 거절/Conflict, 새 출력 없음. M 제외 새 출력은 정상이며 의존 아님 |
| 재색인(포트 재읽기)·접근 복원·공유 재개·같은 명령 재전송 | 다시 읽기 | A·S 계속 차단, 다시 활성화되지 않음 |
| 모델 호출 중 요청 commit 도착 | 출력 commit | `Conflict`, 출력·공유 없음. 먼저 끝난 읽기의 회수는 안 함 |
| B의 Only-me 사본이 M에 의존, 요청자는 관리자 | 요청·진행 행·제3자 읽기 | 요청자·제3자 응답·attention·SSE 변화 0. B 자신의 읽기만 사유를 봄 |
| 출처 기록(provenance) 없는 옛 출력 | 목록 계산 | 의존 여부 불명으로 `untraced` 표시, 추적 완결 아님. 사본으로 단정하거나 무관하다고 단정하지 않음 |
| 파일(PDF·이미지)·오프라인 기록 자료 | 등록자·관리자 요청 | 접수. 원본 blob 내려받기·추출본·이미지 해석·참여 맥락 읽기 차단. 그 외 구성원·비구성원은 8.1과 같은 거절 |
| connector 자료 | 요청 | 8.1과 같은 거절(8.4) |

</intent-contract>

## Code Map

기준은 baseline의 8.1 커밋이다. 아래는 기존 앵커이며 `RemovalTargets` 등은 설계다.

- `crates/domain/src/source.rs` `decide_request_deletion`(attachment·offline·connector 모두 `DeletionUnsupported`), `crates/domain/tests/material_deletion.rs` -- 채널 제한을 connector로만 줄인다. 첨부·오프라인 거절을 고정한 기존 단언은 바뀐 계약이므로 갱신한다.
- `crates/application/src/services/workbench.rs` `MaterialRefs::{text_blocked, deletion_supported, excluded, ai_excluded}`, `usable_material`, `TopicWorkbenchService::{original, administrators_for, deletion_administrators}` -- 파일 원본 내려받기는 `usable_material`이 이미 `text_blocked`를 거절한다. `deletion_supported`와 정책 읽기 조건만 채널 기준을 바꾼다.
- `crates/application/src/services/ai_impact.rs` `AiImpact::evaluate`, `connector_derived`·`DependsOnStaleAnswer` 고정점, `impacted_derivatives`; `connector_lineage.rs` -- 같은 모양의 전이 폐쇄 선례. 의존 출력 집합 `deletion_derived`를 여기서 계산한다. 출력 노드는 turns·점검·명확화·주장 초안·자동 질문·단계·요약이다.
- 사용 차단 소비처(모두 `AiImpact`의 stale을 이미 본다): `services/ai_session.rs`(맥락 425–428, 요약 선택 1057–1065, 요약 compose 마지막 snapshot ~1290–1320, replay ~1771), `sharing.rs`(196, 364–430, 받은 사본 850–930), `claim_drafts.rs`(713–760, 884), `breadth_depth.rs`(896), `wording_clarification.rs`(798), `automatic_questions.rs`(674–680, 926, 2405), `key_questions.rs`(141–152), `reuse_candidates.rs`(214), `expert_request.rs`(234), `understanding.rs`(65). 본문 읽기 소비처: `crates/web/src/routes.rs`(session_payload 270–400), `crates/web/src/sharing.rs`(380–393).
- `crates/application/src/ports/ai_session.rs` `ModelAnswer`, `AiSessionView`, `SessionProvenance`, `AiSessionReadPort::{session_content, session_facts_for_topic}` -- 모든 소유자의 세션을 열거해 제거 대상을 만든다.
- `crates/wire/src/lib.rs` `AiStaleReasonWire`(소비: `web/src/ai_output.rs` `stale_reason_label`·`StaleNotice`, `web/src/wording_suggestions.rs` 1711–1750, `application/tests/sharing.rs` 1853–1890의 exhaustive match), `crates/web/src/i18n.rs`+`i18n/{en,ko}.rs` -- 마지막 `Msg::PendingDeletionNote=2526`, 다음 2527부터 append(`EXAMPLES`·`example_index`·en/ko). 8.1 문구 `DeleteMaterialImpact`·`PendingDeletionNote`는 이제 "이 원문으로 만든 AI 답변·요약도 열람·재사용할 수 없다"로 바뀐다(주장·이미 전달된 사본은 여전히 지워지지 않음).
- 테스트 선례: `crates/application/tests/{material_deletion,ai_session,sharing,projection_drop_rebuild}.rs`, `testkit/conformance/persistence/material_deletion.rs`+`conformance/persistence.rs`, `crates/adapters/tests/{pg,turso}_persistence_conformance.rs`, `crates/server/tests/material_deletion_access.rs`, `e2e/{material-deletion,ai-stale}.spec.ts`, `e2e/playwright.config.ts`, README의 spec 수.

## Tasks & Acceptance

**구현 에이전트는 파일을 편집만 한다(CONVENTIONS `Delegated edits`): cargo·컴파일러·포매터·테스트를 실행하지 않는다. 각 batch를 마치면 바꾼 파일과 새 테스트 이름(e2e는 바뀐 spec)을 보고하고 멈춘다. 오케스트레이터가 컴파일·테스트한 뒤 다음 batch를 지시한다.**

1. [x] **요청 범위와 의존 출력 도출.** `crates/domain/src/source.rs`·`tests/material_deletion.rs`: 첨부·오프라인 허용(connector만 거절). `workbench.rs`: `deletion_supported`를 connector 없음으로, 정책 읽기 조건 갱신. `ports/ai_session.rs`: `ModelAnswer::withheld()`(본문·follow_up·모든 optional 비움, stale=[`SourceDeletionRequested`]). `wire/src/lib.rs`: `AiStaleReasonWire::SourceDeletionRequested`. `ai_impact.rs`: 위 사본 정의의 직접 경로 (1)–(3)과 전이 (4)로 `deletion_derived` 계산(요청 이벤트는 `MaterialDeletionRequested`, 보는 사람의 자료 가시성과 무관하게 소유자 출력에 적용), 해당 출력과 후손의 stale에 `SourceDeletionRequested`를 넣고 `AiImpact::withholds(output_id)`를 낸다. 가시성에 묶인 기존 사유의 계산은 바꾸지 않는다. 단위 테스트: 두 단계 파생+무관 자료, 요약 `materials`·`used_content`·`used_event_ids` 각 경로, 전이, 주장 인용만 한 출력은 제외. **Gate:** domain·application 지정 테스트, clippy.
2. [x] **제거 대상 읽기 모델.** `crates/application/src/services/deletion_targets.rs`(새)와 `mod.rs`: 닫힌 `RemovalKind`(OriginalText, OriginalBlob, ExtractedText, ImageInterpretation, OfflineContribution, AiOutput), `RemovalTarget{kind, material_id, material_version, content: Vec<ContentRef>, blob, owner, cause_event_id}`, `RemovalTargets::trace(...)`(요청 이벤트의 원인 ID·요청 버전에서 출발, 모든 소유자의 세션을 `session_facts_for_topic`+`session_content`로 읽어 `AiImpact`와 같은 판정을 쓴다), `trace_status()`(provenance 없는 출력이 있으면 `Incomplete{untraced}`), `visible_to(viewer)`. 목록과 차단 집합이 같은 판정에서 나오게 한다. 제거 확인은 8.5가 더한다는 사실을 문서화하고 확인된 것처럼 표시하지 않는다. 테스트: 버전별 항목, 무관 자료 제외, Only-me 출력이 요청자에게 안 보임, untraced. **Gate:** application 지정 테스트, clippy.
3. [x] **읽기·공유·생성 경로 차단.** 사용 차단 소비처 전부에서 `withholds`인 출력의 본문을 만들지 않는다(owner 읽기, 받은 공유, 공유 미리보기·확정, 점검·명확화·주장 초안·자동 질문 제시). 모델 입력에 자료를 담는 경로의 commit 직전 재확인·version pin이 요청에 지게 한다(요약은 8.1 선례, 주장 초안·폭·깊이 점검·직접 공유 점검 후 보강). `web/src/{routes,sharing,ai_output,wording_suggestions}.rs`, `i18n`+en/ko: `Msg::StaleSourceDeletionRequested`(2527) 등 문구를 en/ko로 더하고 `DeleteMaterialImpact`·`PendingDeletionNote`를 새 계약으로 고친다. 테스트: `crates/application/tests/deletion_dependents.rs`(새)로 I/O 행 전부(두 단계 파생·재색인·접근 복원·재전송·생성 시도·경합 barrier·Only-me 제3자 바이트 동일·untraced), web SSR 단위. **Gate:** application·web(server) 테스트, wasm check, clippy, `xtask experience-check`.
4. [x] **공용 conformance·서버 경계.** `testkit/conformance/persistence/material_deletion.rs`: 같은 시나리오(의존 출력·무관 출력·포트 재읽기 뒤 동일)를 memory·PG·Turso가 같은 transcript로 낸다. `crates/server/tests/material_deletion_access.rs`: 실제 세션으로 요청 뒤 session 읽기·공유 읽기에서 본문 가림과 제3자 불변. 파일·오프라인 요청 접수와 원본 내려받기 거절. **Gate:** 세 backend 지정 케이스(skip은 증거 아님), server 테스트.
5. [x] **브라우저·문서.** `e2e/deletion-dependents.spec.ts`(새, config testMatch·README 수 갱신): 요약·답변이 M에 의존하는 상태에서 요청 뒤 S-03 소유자·S-04 수신자 화면에서 본문이 가려지고 사유가 보이며, 무관 요약은 열리고, 새로고침 뒤에도 같으며, Only-me 사본은 다른 구성원 화면에 없다. 기존 `material-deletion.spec.ts`의 바뀐 문구 단언 갱신. **Gate:** typecheck·check:helpers, 새 spec과 영향받은 spec의 PG 스택 실행.

**Acceptance Criteria:**

- **AC1 (두 단계 차단): Given** M의 본문을 쓴 답변 A, A를 선택한 요약 S, 무관 자료 U의 답변·요약이 있다. **When** 등록자나 관리자가 M의 삭제를 요청한다. **Then** A·S는 소유자와 수신자 화면에서 본문 없이 사유만 보이고 다음 맥락·요약 선택·공유 미리보기·확정에서 거절되며, U 계열은 그대로다.
- **AC2 (제거 대상): Given** 같은 상태, **When** 제거 대상을 계산한다. **Then** 원문 각 버전(채널별 종류)과 A·S가 요청 원인 ID와 함께 들어 있고 U 계열·주장은 없으며, provenance 없는 출력은 추적 불완결로 드러난다.
- **AC3 (복귀 금지): Given** 요청이 끝났다. **When** 투영을 지우고 다시 만들거나 접근을 복원·공유를 재개·같은 명령을 재전송하거나 M을 담은 새 생성을 시도한다. **Then** 차단은 풀리지 않고 새 출력이 생기지 않는다. 모델 호출 중 요청이 도착하면 출력은 `Conflict`로 끝난다.
- **AC4 (비공개): Given** B의 Only-me 사본이 M에 의존한다. **When** 관리자가 요청한다. **Then** 요청자·제3자의 응답·attention·SSE·바이트에 B의 사본 존재를 드러내는 변화가 없다.
- **AC5 (범위): Given** 파일·오프라인 자료와 connector 자료. **When** 권한자가 요청한다. **Then** 앞의 둘은 접수·원본 읽기 차단, connector는 8.1과 같이 거절된다. 권한 판정은 8.1과 동일하다.

## Implementation Notes

- Batch 1: `decide_request_deletion` refuses only connector materials (`deletion_supported` = no connector); `AiStaleReasonWire::SourceDeletionRequested`, `ModelAnswer::withheld()`, `AiAnswerWire::withheld(..)`. `AiImpact` computes the dependent copies on every read from the ledger and the session (`deleted_originals`, `deletion_derived: output -> requested originals`, `untraced`): the paths are summary `materials` and claim-draft request materials, `used_content` by content id (title, body, location, participation context of any version) and `used_event_ids` of the material stream, then the closure through `dependencies.outputs`; a legacy summary with no provenance is a copy when its own `materials` or selected `turns` say so. The reason is pushed once; `DependsOnStaleAnswer` is not added to a withheld output. `present(output, &mut ModelAnswer)` is the one way a reader's answer is shaped.
- Batch 2: `services/deletion_targets.rs` (`RemovalKind`, `RemovalTarget`, `RemovalTargets::{trace, targets, trace_status, untraced, visible_to}`, `TraceStatus`); it holds no "removed" state. Beyond the plan's sketch a target carries private `readers` so `visible_to` needs only the viewer; `trace` takes the snapshot, the session reader and the request event's id.
- Batch 3: consumers that already refused stale outputs refuse the new reason with no further change; the places that returned text were changed: `present_result`, `reflect_stale` (received and own shares), `session_payload` turns and summaries, breadth/depth areas and proposals, and `source_revoked`/`source_state` of claim drafts, automatic questions, key questions and wording suggestions. New checks against a request that arrives late: summary compose (before the model call and before recording, whoever may read the original) and `handle_share_items` (a fresh snapshot after `stable`). `ensure_answer_sendable` refuses to send a withheld answer to an expert. Web: `Msg::StaleSourceDeletionRequested` (2527), `StaleSourceDeletionNote` (2528); `SharingAnswer` shows the reason alone for a withheld answer; `DeleteMaterialImpact` and `PendingDeletionNote` carry the new contract.
- Tests: `crates/application/tests/deletion_dependents.rs`, `ai_output` unit test, `material_deletion` domain test, the `dependent_copies` conformance scenario, the server cases in `material_deletion_access`, `e2e/deletion-dependents.spec.ts`.
- Known limits: a request that commits on a material the summary's owner cannot read is caught by the final snapshot recheck, not by a stream pin (pinning a hidden stream would tell the owner it changed); `visible_to` shows an output to the members it is currently shared with, not to those it once was; the conformance contract re-reads the ports instead of dropping a projection because the workbench and session reads are not projections.

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 24 findings — high 1, medium 5, low 5, false 2, maybe-false 0 (rest rejected as notes/descriptive: 11)
- findings:
  - `[high]` `[patch]` A resend of the same command id for a breadth/depth check, wording clarification or claim draft replayed the stored answer after the request (edge-case) — patched: `withhold_replay` in `ai_session.rs` applied at the three replay sites; owner and topic access were already judged before.
  - `[medium]` `[patch]` `trace_status` reported Complete when a listed session could not be read (blind, edge) — patched: an unreadable session is recorded as untraced.
  - `[medium]` `[resolved]` No late-request recheck on claim-draft and breadth/depth generation (blind, gap) — checked and already closed by the existing mechanism, no second convention added: a claim draft re-judges every pin with `judge_source` (`ai_excluded()` includes the request) before the call and before recording, and breadth/depth compares the visible materials' stream versions at both points, which a request event on a visible material changes; a hidden original never enters the input. Both end in `Conflict` before the call and `CallConflict` after it, with the one debit kept and no output recorded. Now pinned by `a_deletion_request_during_the_draft_wins_before_or_after_the_model_call` and `a_deletion_request_during_the_check_wins_before_or_after_the_model_call`.
  - `[medium]` `[resolved]` No tests for the expert-send refusal, the share race between `select` and `stable` and the replay path (blind, gap) — added: `a_withheld_dependent_copy_is_neither_asked_about_nor_sent_to_an_expert` (new request and send of an earlier recorded one refused, an unrelated answer still allowed); `a_request_that_lands_between_selection_and_confirmation_wins_over_the_share` (the original is another member's Only-me material, so only the withheld recheck after `stable` can catch it; verified to fail with that recheck disabled); and for the replay of the same command id on claim draft, breadth/depth and wording the tests assert no second call or debit, no text in the replay, and the stored output reading withheld. Those three receipts store no answer (`answer: None`), so `withhold_replay` returns before it can change anything today: it is a guard for a receipt that later carries one, and no test can reach its withholding branch through these entry points.
  - `[medium]` `[resolved]` Conformance "rebuild" only re-reads the ports, no projection is dropped (blind, gap, intent) — the workbench and session reads are not projections, so there is nothing to drop; the plan's drop/rebuild wording is replaced by "re-read the ports".
  - `[low]` `[reject]` Combined stale reasons, wording "text" for files, hidden-stream pin, over-withholding by any stream event, per-request rescans, empty `if` branch, test-only component duplicates, README/plan hygiene (blind) — judged cosmetic or intended: any stream event naming the material is a recorded input; `visible_to` limited to current recipients is documented.
  - `[low]` `[reject]` Connector revision after a non-connector registration, `untraced` topic-wide scope (blind, gap) — the 8.4 boundary is by registration; the topic-wide flag is the documented "unknown" and 8.8 must treat it so.
  - `[low]` `[reject]` `visible_to` cause id, untraced accessors without viewer, `reflect_stale` Some-answer (edge, low confidence) — `visible_to` is not a production caller yet and the cause id is a body-free id; recipients already hold the share.
  - `[false]` `[reject]` Claim that `AiImpact` ignores combined reasons breaks the wire — the wire carries a list of reasons.
  - Intent-alignment lens: descriptive; implements the ledger-derived reading, no stored index/cache exists in this codebase, deliberately not R2/R3/R4.

## Auto Run Result

**Built.**
- **Scope:** deletion requests now accepted for files and offline records (connector still refused until 8.4); authority unchanged.
- **Dependent copies:** `AiImpact` derives from the ledger which AI outputs carry a requested original's text (summary materials, `used_content`, `used_event_ids`, transitive), adds the reason `SourceDeletionRequested`, withholds their text on every read and replay, blocks selection, sharing, expert send and new generation; summary compose and share confirmation lose to a late request.
- **Removal targets:** `deletion_targets.rs` lists per-version targets and AI outputs with `Incomplete{untraced}` status; no confirmation state (8.5, 8.8).
- **Surface:** wire reason, `Msg` 2527-2528 en/ko, updated deletion copy, `deletion-dependents.spec.ts`.
- **Files changed:** see the commit; main code in `ai_impact.rs`, `deletion_targets.rs`, `ai_session.rs`, `sharing.rs`, `workbench.rs`, domain `source.rs`, web `ai_output.rs`/`sharing.rs`.
- **Review breakdown:** patches 2 (1 high, 1 medium), the 3 deferred items resolved afterwards (late-request check confirmed to be covered by the existing stream pins and source judgment and now tested, test gaps closed, drop/rebuild wording corrected), rejected rest with reasons in the log.
- **Follow-up review recommended:** false (one high patched, narrow and covered by existing replay tests).
- **Verification (after last edit):** `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire` exit 0 (2765 passed, 0 failed); `cargo clippy -p ideapot-application -p ideapot-adapters --features ideapot-adapters/pg --all-targets -D warnings` exit 0; `cargo fmt --check` exit 0; `cargo test -p ideapot-server --test material_deletion_access` (turso) exit 0; `cargo xtask verify` exit 0 (ALL GUARDS PASSED). Earlier in the run (before the patches, not repeated): web tests 1560, adapters/server 388, experience-check, PG/Turso conformance, e2e on the PG stack.
- **Gap closure (after the commit):** `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast` exit 0 (2772 passed, 0 failed); clippy (`-D warnings`, adapters `pg`) exit 0; `cargo fmt --all -- --check` exit 0; `cargo xtask verify` exit 0.
- **Residual risks:** `withhold_replay` guards a receipt answer that no current receipt stores, so its withholding branch is untested; Turso e2e not run.

## Design Notes

**주장은 복사본이 아니다.** 주장이 자료를 인용했다는 사실은 AD-5의 stale 근거이지 본문 복제가 아니다. 인용만으로 출력을 사본으로 보면 그 주장을 쓴 모든 AI 출력이 재생성으로도 영영 풀리지 않는다. 사본은 입력에 자료 본문·제목이 실린 경로로 한정하고, 그 경로(요약 materials, used_content, 자료 stream 이벤트)는 요청 이후 새 출력에 실릴 수 없다.

**stale 경로의 재사용.** 새 사유를 기존 stale 집합에 넣어 맥락·요약·공유·재사용 차단을 한 번에 얻는다. 다만 stale은 본문을 보여 주는 "과거 기록"이고 삭제 요청은 본문을 보이면 안 되므로 읽기에서만 `withholds`로 본문을 가린다.

## Verification

A8에 따라 원래 종료 코드·run-owned 로그를 남긴다.

- `cargo test -p ideapot-domain --test material_deletion`; `cargo test -p ideapot-application --test deletion_dependents --test material_deletion --test ai_session --test sharing`.
- `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance material_deletion`; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance material_deletion`; `cargo test -p ideapot-server --test material_deletion_access`.
- `cargo xtask experience-check`; e2e 새 spec과 `material-deletion`·`ai-stale` spec; 끝으로 `cargo xtask verify`.
