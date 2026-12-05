---
title: '14.3 — 초안 제안 공통 규약'
type: 'feature'
ticket: '3'
created: '2026-11-29'
status: done
baseline_revision: '2b0bf213cf048e0a51125a22339d283d9768e3dc'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: [DraftAccessReview, DraftAdoptionReview, DraftBoundaryReview, DraftBrowserReview, ConfirmHistoricalAccess, ConfirmRevokedReplay]
review_loop_iteration: 0
followup_review_recommended: false
context: []
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Problem:** Private key-question and wording drafts have separate displays. Wording does not report missing perspectives, and its read path can retain proposal text on a withdrawn-source result.

**Approach:** Give both drafts the same private generation, evidence-use, freshness and review presentation. Review opens editable inputs, not a write. Only the existing human commands commit a private question set or a new wording version.

## Boundaries & Constraints

**Always:** AD-5/8/9/10; owner-only payload, DOM and notifications; evidence use from the server, not the model. Stale accessible drafts remain history, not usable; source withdrawal or lost source access redacts protected proposal data before serialization. No new effects on budget, consensus, stances or alignment. Keep 5.6's human-authored revision and blank reason, and 4.9's private source-linked adoption. Guard a filled wording editor against known stale/unavailable source state before a new submit; retain exact-command recovery for unknown outcomes. The ordinary server wording command still enforces its existing topic and wording pins, not AI-source lineage.

**Never:** Claim generation or automation (14.4+), raw omission/source IDs in the wording response, new ledger shape, event/golden change, migration, prompt scope expansion, alternate adoption endpoint, broad refactor, or edits to 13.8. The only wire extension is optional, ID-free wording disclosure; legacy responses without it still decode.

## I/O & Edge-Case Matrix

| Scenario | Input | Expected | Error handling |
|---|---|---|---|
| Review | Current owner proposal | AI origin, source-use record and partial-context disclosure precede editable review; no write on open/edit | Unchanged wording has no review action |
| Changed or revoked | Input changed or source no longer usable | Stale history has no adoption; revoked body, change points and associated disclosure absent | Keep safe reason; no protected retry through a new submit |
| Legacy wording | No captured perspective coverage | Explain original scope and known premise omissions; never imply full coverage | Decode without backfill |

</frozen-after-approval>

## Code Map

- `crates/application/src/services/{key_questions,breadth_depth,wording_clarification,context_assembler,ai_impact}.rs`: `proposal_sources`, `adopt_key_questions`, `present_breadth_depth_checks`, `present_wording_clarifications`, `ContextAssembler::perspectives`. Reuse viewer-safe dependencies and current snapshot; avoid duplicate folds or extra port reads. The wording provider gets only decision fields and included linked premises.
- `crates/application/src/ports/ai_session.rs`, `crates/wire/src/lib.rs`, `crates/web/src/{routes,wording_clarification}.rs`: stored `ModelAnswer.partial_perspective` and owner-only session mapping. Keep 5.6's ordinal-only identity and E2's evidence-use receipt.
- `crates/web/src/{ai_output,breadth_depth,key_questions,wording_suggestions,agreement,wording_refinement}.rs`: shared output primitives, `FormDisclosure`, `adoptable`, `adopted_refinement`, existing refinement submit and recovery. Preserve focus, locale and edit protection.

## Tasks & Acceptance

**Execution:**
- [x] `services/{context_assembler,wording_clarification}.rs`: use authorized current perspective records to identify records absent from the actual assembled refs/events. Store only capture-time omissions; projection rechecks present visibility before aggregating by kind. Do not read omitted bodies or send new inputs. Fold and classify revoked wording separately from stale in the existing session read.
- [x] `crates/wire/src/lib.rs` and `crates/web/src/{routes,wording_clarification}.rs`: expose the optional typed counts to the owner only; no raw targets or source IDs; preserve legacy exact keys when absent.
- [x] `crates/web/src/{ai_output,breadth_depth,key_questions,wording_suggestions,agreement,wording_refinement}.rs`, catalogs: reuse one draft presentation and review convention; preserve key-question links and give wording a safe route to the topic evidence view. Preserve existing editor confirmation, stale prevention, and recovery.
- [x] `crates/application/tests/{individualized_questions,wording_clarification}.rs`, `crates/server/tests/wording_clarification_access.rs`, `crates/wire/tests/envelope_round_trip.rs`, `e2e/{individualized-questions,wording-clarification}.spec.ts`: cover both owner/observer paths, actual omission, stale/revoked transition, no human records before submit, and exact authorized records after submit. Retain existing selectors/contracts coverage when replacing markup assertions.

**Acceptance Criteria:**
- Given an owner and another member, when either draft is generated and reviewed, only the owner can see or infer it; opening or editing creates no human record, and submitting records only the appropriate human action.
- Given visible relevant evidence not in the AI input and separately inaccessible evidence, when the owner reads either proposal, the supplied evidence and visible omissions are distinguishable; inaccessible records do not contribute to the disclosure.
- Given a changed or withdrawn input, when the owner next reads the proposal, review is unavailable; no blocked source text survives on the revoked path. A prior unknown commit can be confirmed without a second action.

## Implementation Notes

- Omissions are captured in the existing stored `ModelAnswer.partial_perspective` of a wording clarification (`input_budget` set = captured; absent = legacy, no backfill). Only claims that entered as premises count as supplied; invariants, disputes and non-premise claims are omissions.
- `present_wording_clarifications(viewer, snapshot, view, impact)` re-checks present visibility, aggregates by kind into the optional `perspective_omissions` wire counts, and classifies revoked (`SourceWithdrawn`/`OriginalLocationUnavailable`, or a lost source title) separately from stale; revoked drops text, change points, counts and omissions before serialization.
- Shared web head: `ai_output::DraftProvenance` (origin mark, then source-use/scope notes) used by wording items and key-question proposals; wording gets a topic-evidence link; a filled editor whose adopted suggestion is known stale/revoked refuses a new submit (`adopted_source_unusable`), never the retained unknown-outcome command.

## Plan Change Log

- 2026-11-29: User chose a separate worktree and approved implementation; leave the original worktree and 13.8 changes untouched.
- 2026-12-05: 사용자 승인 계획과 코드 22개 파일을 SHA-256이 일치하는 보존본에서 별도 에픽 브랜치로 복구했다. 기존 승인과 기준 revision은 유지한다. `main`과 Turso hosted CI는 변경하지 않는다.

## Review Triage Log

### 2026-12-05 — 복구본 병렬 검토
- verdicts: 10 findings — high 0, medium 8, low 2, false 0, maybe-false 0.
- `[medium]` `[patch]` 과거 누락의 종류를 현재 분류와 비교하면 기록이 사라진다. 보기 권한을 현재 snapshot에서 대상별로 다시 판정하되 저장된 분류를 유지한다.
- `[medium]` `[patch]` 인용 변경 사건을 원장 계보에 기록하는 것과 그 증거 한계를 모델에 제공하는 것은 다르다. 인용 자료가 개정된 검증된 전제를 누락으로 세고 회귀 시험을 추가했다.
- `[low]` `[patch]` 누락 집계가 가진 fold를 버리고 전체 스냅샷을 또 접었다. 캡처와 읽기에서 호출자가 가진 fold를 재사용한다.
- `[medium]` `[patch]` 출처 철회가 에디터 밖의 유효한 포커스를 빼앗았다. 사라진 필드에 포커스가 있었을 때만 안전한 위치로 복구한다.
- `[medium]` `[patch]` 원래 제출이 진행 중인데 결과 불명이라고 알렸다. 실제 결과 불명일 때만 같은 요청을 다시 확인한다.
- `[medium]` `[patch]` 출처 변경 전에 채운 폼의 제출 차단을 검사하지 않았다. 차단에서 새 수정 요청과 기록이 없음을 본다.
- `[medium]` `[patch]` 출처 철회 전에 응답이 끊긴 편집의 복구 증거가 없었다. 커밋한 응답을 잃고 철회한 뒤 원래 명령을 재전송해 기록이 하나인 것을 본다.
- `[medium]` `[patch]` 채택 시험이 실제로 기록된 문구·근거·이유를 확인하지 않았다. 요청과 반영된 버전의 값까지 비교한다.
- `[medium]` `[patch]` 채택 전 질문 집합을 읽지 않았다. 검토 열기 전과 편집 직후의 사람 기록을 비교한다.
- `[low]` `[reject]` 브라우저 픽스처에 권한 없는 관점을 별도로 추가하지 않았다. 서버의 대상별 권한 재확인과 역사적 분류 보존은 application, 다른 사용자의 권한 차이와 payload/DOM 비노출은 두 사용자 스펙이 검사한다.
- Wire 및 비공개 경계 검토에서 추가 결함은 없었다.

### 2026-12-05 — 패치 후 재검토
- verdicts: 3 findings — high 0, medium 1, low 2, false 0, maybe-false 0.
- `[medium]` `[patch]` 누락 수집 경로에서 읽을 수 있는 이의를 누락으로 세지 않았다. 모델 입력을 늘리지 않고 topic에서 읽을 수 있는 주장에 관한 이의의 누락만 표시한다.
- `[low]` `[patch]` 최초 wording stream version 계산이 이미 접은 snapshot을 다시 접었다. 검증용 다음 snapshot과 버전 확인은 유지하고 첫 fold를 재사용한다.
- `[low]` `[patch]` 철회 뒤 모델이 제안한 조건의 본문 노출을 브라우저 시험으로 검출하지 못했다. 예시의 사람 조건을 별도로 작성·저장하고 비공개 모델 조건은 payload/DOM에 없음을 검사한다.

## Verification

- Scoped application/server/wire/SSR proposal tests; run existing browser specs for key questions and wording on PG and Turso, with relevant experience-gate checks. Inspect actual S-03 and S-08 views, including focus and narrow viewport. Record command, exit, runtime and evidence separately.
- Use `/mnt/build/wt-ideapot-epic14` and its dedicated `CARGO_TARGET_DIR=/mnt/build/cargo-ideapot-wt-epic14` only, and `env -u RUST_LOG`. Run Compose serially with a run-owned project name and synthetic credentials; recheck disk before each backend. Preserve reviewed evidence and the worktree.

## Auto Run Result

요청자의 핵심 질문·문구 제안에서 근거·누락·생성 표시를 통일했다. 문구 제안은 권한을 다시 확인한 역사적 누락 종류의 개수만 제공한다. 출처 개정 뒤 신규 채택은 차단하고, 철회 뒤 보호 텍스트를 숨긴다. 사람이 검토하고 제출해야 기록이 생긴다. 응답이 끊긴 제출은 원래 요청으로만 다시 확인한다.

- Application 컨텍스트 조립, 핵심 질문/문구 서비스·시험: 실제 제공된 입력과 capture-time 누락, 현재 권한, stale/revoked 상태. 숨겨진 원문은 처리하지 않는다.
- Wire와 web read route: 레거시 응답도 허용하는 선택적 개수 필드. SSR·카탈로그·실제 폼에서 생성 표시, 에디터 가드, 포커스와 복구를 보존한다.
- 서버 접근 시험과 두 Playwright 스펙·지원 helper: 권한을 나눈 두 사용자, 채택 전후의 원장 반영 읽기, 응답 상실/철회 재현. README는 사용자에게 보이는 새 제안 계약을 설명한다.

최초 검토 패치 medium 8, low 1; low 1은 위 근거로 기각했다. 후속 패치 medium 1, low 2; high 0으로 추가 검토 권고 없음. 미전환 legacy 제안은 확인 가능한 전제 누락만 표시한다.

최종 코드에서 실행한 검사(모두 exit 0):

| 검사 | 결과 |
|---|---|
| `cargo fmt --all --check` | 통과 |
| `npm --prefix e2e run check:helpers` | 86 스펙, 위반 0 |
| `cargo test --locked -p ideapot-application --test individualized_questions --test wording_clarification` | 29 + 43 |
| `cargo test --locked -p ideapot-wire --test envelope_round_trip` | 104 |
| `cargo test --locked -p ideapot-web --features server --lib wording` | 69 |
| `cargo test --locked -p ideapot-server --test wording_clarification_access --test individualized_questions_access` | 1 + 1 |
| `cargo check --locked -p ideapot-web --features web --target wasm32-unknown-unknown` | 통과 |
| `cargo xtask experience-check` | 2,449 항목, 위반 0 |
| 14.3 표적 Playwright — PostgreSQL / Turso 로컬 Compose | 각각 8/8, Chromium |

증거: `/mnt/build/ideapot-epic14-evidence.mm3zhVEA/{scoped-summary.tsv,browser-summary.tsv,pg.log,turso.log}`. 최초 로컬 PG 실패는 채택된 사람의 문장에 모델 표시 문자열을 포함한 픽스처 오류였다. 사람 문구·조건을 별도 값으로 바꿔 기록과 비공개 미채택 문장을 각각 단언했다. 최종 이미지를 다시 만들어 두 로컬 프로필을 확인했다. 호스티드 CI에는 접근하지 않았다.
