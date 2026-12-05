---
title: '자료에서 주장 초안 제안'
type: 'feature'
ticket: '4'
created: '2026-12-05'
status: done
baseline_revision: '87a9669214d5e19bc5e0777a9374d13d653b4e4b'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: [ReviewClaimAdoptionPrivacy, ReviewClaimFrameContract]
review_loop_iteration: 0
followup_review_recommended: false
context: []
warnings: []
deferred:
  - summary: >-
      데이터 처리 승인 변경을 공통 모델 출력 커밋과 같은 원자 경계에서 감시하지 않는다.
    evidence: |-
      생성 경로는 모델 호출 직전과 결과 저장 직전에 승인 여부를 다시 조회한다. 기존
      ApproveDataProcessing은 매번 독립 stream을 쓰므로 현재 API에서 최종 조회 이후
      승인 교체를 기존 stream version 비교만으로 검출할 수 없다. 문구·요약·질문 경로에도
      있던 공통 경계이며 14.4의 권한·자료·공유 version guard와 별개다. 14.5 공통 호출
      admission 계획에서 비교 위치와 정책 범위를 검토한다.
    location: crates/application/src/services/ai_session.rs:approve_data_processing
    severity: medium
---

<intent-contract>

## Intent

자료의 선택된 버전을 바탕으로 AI가 인용 위치가 포함된 주장 초안을 제안한다. 이는 요청자에게만 보이며, 사람이 기존 주장 폼에서 내용·기여 형태·검증 상태를 확인하고 명시적으로 제출한 것만 새 주장과 계보에 남는다. 출처는 모델이 아니라 서버가 확정한다.

## Boundaries & Constraints

**Always:** 티켓 14.4/E3, CAP-8/11, 14.3 공통 규약. 현재 읽을 수 있고 인용 및 AI 처리가 허용된 자료만 정확한 버전으로 선택한다. 권한·AI 데이터 처리 동의·입력 한도는 모델로 보내기 전에 확인한다. AD-8/11의 재확인과 commit용 stream pins를 유지한다. `DraftProvenance`가 생성 표시, 실제 입력과 누락한 관점을 리뷰 전 보여 주고 생성·검토·편집은 사람 기록을 만들지 않는다. 공용 기록의 등록자는 사람이며 AI 출처는 검증이나 동의를 뜻하지 않는다. 14.2의 요청자 전용 단계·시간 및 미확인 응답 복구 프레임을 재사용한다.

**Never:** 알아서 제출·공유·검증하거나 형태/상태 기본값을 고르기; 보호된 선택이 포함되면 일부만 보내기; 다른 사용자에 원문/미채택 제안/선택 범위/세션 식별자를 보내기; 새 자동질문이나 차감 시점 정책 변경; 기존 일반 주장이나 레거시 원장 바이트 변경; 원격 CI 실행.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected | Handling |
|---|---|---|---|
| 생성 | 권한 있는 현재 자료를 명시 선택 | 같은 유한 세션의 private output 하나, 정확한 버전과 인용 위치, 권한 있는 누락 공개 | 어휘가 같은 구절이 여러 곳에 있거나 지목 자료를 쓰지 않았으면 거절 |
| 검토·채택 | 현재 초안, 본문을 바꿀 수 있는 기존 폼 | 처음엔 사람 형태·상태가 비어 있음; 두 값과 나머지 일반 조건을 충족한 사람 제출만 작성, 원장에 AI 출처 | 유효한 작성 중 초안이나 본문을 조용히 덮지 않음 |
| 권한·버전 | 비공개/없는/철회/개정/AI 제외 자료나 과다 입력 | 모델에 전송하지 않음, 초안을 쓰지 않음 | 입력은 보존, 비공개와 없는 키는 구별 불가 |
| 변경 | 생성 뒤 자료 버전 또는 사용 권한이 바뀜 | stale은 안전한 이력만, revoked는 보호 내용 삭제; 신규 채택 거절 | 이미 제출 결과가 불명이라면 보존된 정확한 명령만 재확인 |
| 공유 경계 | 사용자만 읽을 수 있는 자료가 모델 입력에 포함됨 | 비공개 초안은 가능, 모든 사안 구성원에게 보이는 주장에는 승격할 수 없음 | 인용 목록을 수정해도 차단; 모델이 본 전체 자료를 서버가 재확인 |

</intent-contract>

## Code Map

- `application/src/services/{context_assembler,wording_clarification,ai_impact}.rs`, `ports/ai_session.rs` — 정확한 자료 선택/프레임/receipt, 소유자 전용 출력, 접근에 따른 이력 공개. 기존 PG/Turso/메모리 purpose 분리와 반환값을 확장한다.
- `domain/src/claim.rs`, `wire/src/{workbench,progress,lib}.rs`, `application/src/services/workbench.rs` — 서버가 출처를 검증한 사람 명령으로 원자 채택, 레거시 canonical encoding, 닫힌 진행 타입. 개인 세션/제안 ID는 공유 projection에 보내지 않는다.
- `adapters/src/llm.rs`, `server/src/test_model.rs` — purpose별 응답과 fake-model fixture. Assembler ordinal + 정확한 본문 조각의 유일한 위치를 서버가 검증한다.
- `web/src/{job_progress,private_facilitator,claim_form,claim_record,ai_output}.rs` — private 요청·리뷰와 기존 주장 폼; 절차·거절을 EN/KO로 표현한다.

## Tasks & Acceptance

- [x] Domain/wire에 최소 출처 및 private output DTO를 정하고 레거시 바이트와 caller contract를 유지한다.
- [x] 서버 생성, 모델 스키마, 승인/권한/버전 guarding, private 읽기와 exact retry를 구현한다. 선택 자료와 실제 제공된 본문은 출처로 고정하되 다른 작업의 Q&A/공유 재사용에는 들어가지 않는다.
- [x] 현행 human claim write를 채택에 재사용한다. 검증에 성공한 보존본에만 원장 출처 링크를 연결하고 읽기 모델에는 충분한 표시만 남긴다. pre-commit material pins와 인간 명령의 idempotency를 유지한다.
- [x] 로컬 진행, 생성·누락·정확한 근거 공개와 현재 제안 검토를 기존 UI에 붙이고, 기존 편집과 결과 불명 요청이 유실되지 않게 한다.
- [x] Application, server/ledger 및 두 사용자 Playwright에서 실제 생성/무단 접근 거절/인용 정확성/채택 전 기록 부재/채택 뒤 사람 본문·상태·계보를 입증한다. 새 spec은 README와 gate match에 등록한다.

## Implementation Notes

- 생성은 `claim-draft-proposal` purpose의 비공개 세션 출력을 사용한다. 서버가 자료 버전별 본문과 상태를 인가하고, 전부 담을 수 있을 때만 버전 순서가 고정된 UTF-8 byte frame을 보낸다. `EvidenceUsed`에 모델이 본 모든 자료의 본문 참조와 기록 사건을 남긴다. 모델 인용의 정확한 범위는 서버가 계산한다.
- 채택은 원래 자료 전체가 사안 구성원 범위인지 확인하고, 정상 주장 폼의 사람 입력과 기존 작성 결정을 사용한다. 기존 기록 바이트는 바꾸지 않으며 새 기록의 공개 읽기에는 출처 표시와 사람의 기여자만 보인다.
- 출처 철회가 확인된 에디터는 같은 render에서 보호 문장을 숨긴다. 이전 제출 결과가 불명일 때만 정확한 명령을 보존한다. 새로 사람 주장을 쓰려면 편집한 AI 초안을 버린다는 명시 확인을 거쳐야 하며 내용은 일반 제출로 이전되지 않는다.

## Plan Change Log

## Review Triage Log

### 2026-12-05 — 병렬 리뷰 및 통합 수정
- verdicts: 2 findings — high 0, medium 1, low 1, false 0, maybe-false 0.
- `[low]` `[patch]` 가짜 모델이 첫 자료 프레임 뒤 잘못된 두 번째 프레임을 무시했다. 접두어가 맞는 프레임은 모두 유효해야 하도록 바꾸고 불완전 선택 거절 시험을 추가했다.
- `[medium]` `[defer]` 공통 승인 변경과 결과 ledger 저장 사이 원자 guard가 없다. 14.4에서는 기존 호출·저장 직전 승인 재조회와 출처 stream guard를 지켰으며 전역 승인 보관/버전 계약은 바꾸지 않았다.
- 채택 검토: 요청자 아닌 주체, `Only me` 입력을 섞은 제안, 변경된 입력과 원래 명령 재시도를 각각 검토했다. 공개 DTO는 비공개 원장을 내보내지 않는다. 실제 세션 stream을 사용하는 테스트로 원래 버전 guard를 유지한다.

## Verification

- `cargo fmt --all --check`; 직접 변경한 claim/adoption/session/app/adapter/wire tests, 변경된 SSR 및 wasm `cargo check`; `cargo xtask experience-check`; `npm --prefix e2e run check:helpers`.
- 개발 워크트리의 새 artifact로 로컬 PostgreSQL와 Turso의 명명된 claim-draft 스펙을 실제 Chromium에서 실행한다. 두 사용자의 브라우저와 반영된 서버 읽기를 관찰한다. Synthetic credentials와 실행별 Compose 이름/데이터를 사용하고 검증 로그·trace만 남긴다. Hosted CI 없음.

## Auto Run Result

구성원이 선택한 현재 자료에서 AI 초안을 비공개로 생성하고, 자료 버전과 인용의 정확한 UTF-8 위치를 확인한다. 사람은 일반 주장 편집기에서 기여 형태와 검증 상태를 직접 고른다. 명시적으로 채택한 기록만 주장이 되고, 공개된 기록은 기여자와 AI 출처 표시만 제공한다. 제한된 자료가 모델 입력에 있었으면 문구·인용을 바꿔도 공유 주장으로 채택할 수 없다.

- `domain/{claim,ai_session}`, `wire/{lib,workbench,progress}` · 선택적 원장 출처와 소유자 전용 DTO. 레거시 해시·바이트 그대로.
- `application/services/{claim_drafts,context_assembler,ai_impact,workbench}` · 입력 인가·크기·버전, 정확한 인용과 누락 공개, 철회 redaction, 명시 채택·재시도.
- `adapters/{llm,pg/topic_store,turso/topic_store}`, `application/testkit` · purpose별 모델 응답과 세 저장소의 일반 Q&A 분리. 마이그레이션 없음.
- `server/test_model`, `web/{claim_drafts,claim_form,claim_record,job_progress,routes}` 및 양쪽 카탈로그 · 정확한 프레임/진행과 기존 주장 폼, 철회 시 숨김, 별도 빈 편집 확인.
- `e2e/claim-drafts.spec.ts`, 지원 helper, 등록·README · 두 구성원이 독립 세션과 사람이 채택한 결과를 관찰. 호출자의 호환성 fixture는 기존 응답을 유지한다.

검토: low 1 패치, medium 1 기존 정책 경계 이월(`deferred`); 추가 검토 권고 없음. 로컬 브라우저 초기 실패는 승인 목록을 교체한 두 번째 seed와 미설치 관찰자 SSE probe였다. 합성 사안 하나만 승인하고 실제 SSE가 열린 것을 확인해 고쳤다. 제품의 인가나 개인정보 단언은 완화하지 않았다.

| 최종 관련 검사 | 결과 |
|---|---|
| `cargo fmt --all --check`; `npm --prefix e2e run check:helpers` | 통과, 87 스펙 위반 0 |
| Domain `claim`, `ai_session`, `workbench_golden`; wire unit 및 `envelope_round_trip` | 27 + 140 통과 |
| Application `claim_drafts`, `claim_draft_adoption`, `workbench`, `ai_session`, `wording_clarification`, `breadth_depth`, `persistence_conformance` | 198 통과 |
| Provider `llm_mock`; PostgreSQL·Turso persistence conformance | 6 + 1 + 7 통과 |
| Server `ai_jobs_progress_access` 및 test-kit `claim_draft` | 13 + 2 통과 |
| Web SSR `claim`, `job_progress`, `i18n::tests`; wasm `cargo check` | 67 + 10 + 21 통과, wasm 통과 |
| `cargo xtask experience-check` | 2,478 항목, 위반 0 |
| `claim-drafts.spec.ts` Chromium, 로컬 PostgreSQL / Turso Compose | 각각 4/4 통과 |

증거: `/mnt/build/ideapot-epic14.4-evidence.jojMGvTN/`의 `scoped-summary.tsv`, `browser-summary.tsv`, `pg.log`, `turso.log`, 이전 실패 로그 및 trace. `scoped-summary.tsv`의 `pg`는 PostgreSQL conformance 결과(도구 출력 1 통과), `pg.log`는 최종 브라우저 로그다. 원격 CI와 `main`에는 변경·실행·푸시하지 않았다.
