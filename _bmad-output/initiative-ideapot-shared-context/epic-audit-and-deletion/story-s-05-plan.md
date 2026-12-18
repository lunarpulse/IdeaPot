---
title: '8.20 S-05 자료 목록이 갱신돼도 다시 확인 중인 행과 초점을 유지한다'
type: 'bugfix'
ticket: '20'
created: '2026-12-18'
status: 'done'
baseline_revision: '8e216a99f1f376b090d9770f08401cfbfbbbc5f1'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-9-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-e2e-pgturso-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** S-05의 한 자료 칸은 본문 읽기가 먼저 "삭제 확인 중"(`Pending`)을 알리면 `SourceRecord` 안의 진행 행(`PendingDeletionRecord`)으로 바뀌고, 목록이 요청을 따라잡으면 `MaterialSlot`이 그 칸을 다른 부모 아래의 진행 행으로 다시 그린다. 두 위치의 컴포넌트가 달라 행이 다시 mount되면서, 확인 중이던 "다시 확인"의 상태·응답과 버튼의 키보드 초점이 사라지고 읽기가 새로 시작된다(8.9 seam 항목, 8.12 이월).

**Approach:** 진행 행이 한 칸 안에서 항상 같은 위치의 같은 컴포넌트로 그려지게 해 목록 갱신이 행을 다시 mount하지 않게 한다. 확인 도중 목록이 갱신돼도 확인은 중단·재시작되지 않고, 초점은 버튼에 남고, 결과는 한 번만 낭독된다.

## Boundaries & Constraints

**Always:**

- 화면 기준은 `ux-ideapot-shared-context/EXPERIENCE.md`의 S-05와 CONVENTIONS의 공용 컨트롤(`ActionControl`, `FeedbackMessage`)·로케일 카탈로그다. 새 사용자 문구·`Msg`·컨트롤을 만들지 않는다. 경험 게이트(F1–F5)를 예외 없이 통과한다.
- 목록 갱신으로 진행 행이 다시 mount되지 않는다: 확인 도중의 `busy`·`notice`·읽은 단계와 그 확인의 응답이 그대로 이어지고, 목록이 따라잡는 순간 진행 읽기를 다시 시작하지 않는다.
- 확인이 끝나 버튼이 사라질 때(확인된 삭제)는 기존대로 결과 문장(`delete-progress-{id}-notice`)으로 초점이 간다. 그 밖의 결과는 "다시 확인" 버튼이 초점을 유지한다.
- 결과 안내(`status`/`alert`)는 확인 한 번에 한 번만 낭독된다(요소가 다시 만들어져 같은 문장이 두 번 들어가지 않는다).
- 권한·응답 모양·서버 함수·wire·ledger·카탈로그는 바꾸지 않는다. 읽기 실패·`Unreadable` 처리와 `confirmed` 초점 규칙은 그대로다.

**Never:** 서버·wire·i18n 변경, 새 `Msg`, 새 컨트롤·시각 값·예산 수치 변경, 경험 게이트의 `exclude`·행별 예외, 완료로 버튼이 사라질 때의 초점 규칙 변경, 8.21 범위(PG·Turso 본문 조회 공통화).

## I/O & Edge-Case Matrix

| 상태 | 동작 | 기대 결과 |
|---|---|---|
| 본문을 연 칸이 `Pending`을 읽었고 목록은 아직 자료로 보임, "다시 확인" 진행 중 | 목록이 요청을 반영해 이 칸이 `pending_deletions` 행이 됨 | 같은 DOM 행·버튼이 이어지고 진행 읽기·재시도 요청이 늘지 않으며, 응답이 오면 알림이 한 번 낭독되고 초점이 버튼에 있다 |
| 같은 상황에서 응답이 목록 갱신 전에 도착 | 이어서 목록 갱신 | 알림은 한 번이고 갱신이 알림을 다시 만들거나 지우지 않는다 |
| 응답이 `Confirmed` | 목록 갱신 전후 | 버튼이 사라지고 초점은 결과 문장으로 간다(기존) |
| 목록이 먼저 따라잡은 칸(본문 읽기 없음) | 행이 처음 그려짐 | 진행 읽기 한 번, 기존 동작과 같다 |
| 확인 중 응답이 읽기 실패 | 목록 갱신 | 행은 그대로이며 `Unreadable` 경고와 같은 버튼이 초점을 유지한다 |

</intent-contract>

## Code Map

- `crates/web/src/materials.rs` -- `MaterialSlot`(`#[key]`로 칸마다 유지됨)이 `material: Some`이면 `SourceRecord`, `None`이면 `PendingDeletionRecord`를 그린다. `SourceRecord`는 본문 읽기가 `Unreadable::DeletionPending`이면(`body_read.deletion_pending`) 자기 안에서 `PendingDeletionRecord`를 그린다. 이 둘은 다른 부모 아래라 목록이 따라잡으면 행이 언마운트→재마운트된다(`PendingDeletionRecord`의 `read`·`busy`·`notice`·`generation` 신호와 spawn된 확인이 사라진다).
- `crates/web/src/materials.rs` `PendingDeletionRecord`/`DeletionProgressView`/`ProgressRead`/`notice_of` -- 행의 상태·낭독·초점 규칙. 바꾸지 않는다.
- `crates/web/src/materials.rs` 테스트 모듈(`mod tests`, `Harness`, `render_in`, `ProgressHarness`) -- 웹 시험을 여기에 둔다.
- `e2e/material-deletion.spec.ts` -- S-05 삭제 행의 e2e(`checkAgainByKeyboard` 등). 새 시험을 여기에 더한다. `e2e/support.ts`의 `recordAnchor`, `materialAction`, `deletionStage`, `expectExperienceFloor`, `compactViewport`, `workbench`, `seedTopicAccounts`, `openEvidence`를 쓴다.
- `crates/web/src/workbench.rs` -- 서버 함수 이름(`read_topic_workbench_reflected`, `read_workbench_material_state_reflected`, `read_workbench_deletion_progress`, `retry_workbench_deletion`)은 e2e의 `page.route("**/*<name>*")`에 쓴다. 바꾸지 않는다.

## Tasks & Acceptance

**Execution:**
- [ ] `crates/web/src/materials.rs` -- `MaterialSlot`이 "이 칸에 본문 읽기가 삭제 확인 중을 알렸는가"를 가진 신호(칸이 사는 동안 유지, 한 번 참이면 유지)를 `SourceRecord`에 넘기고, `material`이 `None`이거나 그 신호가 참이면 하나의 `if` 분기 안에서 `PendingDeletionRecord`를 그리고 아니면 `SourceRecord`를 그린다. `SourceRecord`는 본문 읽기 답이 `DeletionPending`일 때 같은 spawn 안에서 그 신호를 세우고, 자기 렌더에서는 `PendingDeletionRecord`를 더 그리지 않는다. 같은 칸의 두 상태가 한 위치·한 컴포넌트라 Dioxus가 diff로 이어 간다 -- 재마운트 제거.
- [ ] `crates/web/src/materials.rs` (tests) -- 칸이 "본문이 삭제 확인 중"에서 "목록이 따라잡음"으로 바뀌어도 진행 행의 DOM이 새로 만들어지지 않음을 보이는 웹 시험, 그리고 `Confirmed`가 아닌 stage에서 버튼이 유지되는 SSR 시험. 시험은 되돌리면(제거 전 구조) 실패해야 한다.
- [ ] `e2e/material-deletion.spec.ts` -- 시험 하나(영·한 로케일 중 en, 키보드): 자료 A(첫째)·B를 가진 주제에서 요청자가 A 본문을 열고, 목록 읽기(`read_topic_workbench_reflected`)를 막아 둔 채 CLI로 A의 삭제를 요청해 행이 본문 읽기로 먼저 나타나게 하고, "다시 확인"을 키보드로 눌러 응답(`retry_workbench_deletion`)을 막은 뒤 목록을 풀어 따라잡게 하고, 응답을 풀어 (a) 같은 DOM 버튼 노드(표식으로 확인)가 남고 `toBeFocused`, (b) 확인 요청 1건·진행 읽기 요청 0건 추가, (c) 결과 `status`가 한 번만 DOM에 들어옴(MutationObserver로 센다)을 단언한다. 행은 `expectExperienceFloor`를 1440×900·390×844에서 통과한다. 종료 시 막아 둔 route를 모두 푼다.
- [ ] `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.9 seam 항목(진행 행 remount)의 줄을 해소로 표시하고 8.20 절을 더한다.

**Acceptance Criteria:**
- Given 본문을 연 칸이 삭제 확인 중을 읽었고 "다시 확인"이 진행 중일 때, when 목록이 그 요청을 반영하면, then 행은 다시 mount되지 않고 확인은 중단·재시작되지 않는다(진행 읽기·재시도 요청 수 불변).
- Given 같은 상황에서 응답이 도착하면, then 키보드 초점은 "다시 확인" 버튼에 남고 결과 안내는 한 번만 낭독된다.
- Given 확인된 삭제로 버튼이 사라지면, then 초점은 결과 문장으로 간다(기존 e2e 단언 그대로 통과).
- Given 삭제 행 화면, when 경험 게이트를 돌리면, then `cargo xtask experience-check`·브라우저 floor가 통과하고 PG·Turso e2e의 새 시험이 통과한다.

## Implementation Notes

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 28 findings — high 0, medium 6, low 13, false 9, maybe-false 0
- findings:
  - blind-hunter
  - `[low]` `[patch]` The 8.20 note in deferred-work.md calls itself resolved while it says the tests have not run — the line is rewritten with the observed verification after the runs (done).
  - `[false]` `[reject]` `answer`'s return type may not compile with `let current = ...` — `BodyRead::answer` returns `bool` (it did before this change); the crate compiled and 62 materials tests ran.
  - `[false]` `[reject]` An empty record if `deletion_pending` is set another way — `deletion_pending` is set only by `BodyRead::answer` on `Err(DeletionPending)`, and `settle_body_read` sets the slot's signal in the same call whenever that answer is the current one; `answer` returns `false` exactly when it changes nothing.
  - `[low]` `[reject]` `deletion_seen` never resets — a requested deletion has no path back to a readable material in a session (a recovery replay needs a restart of the page's read); a reset needs a second source of truth for what the list means and is more than a direct correction.
  - `[medium]` `[patch]` The unit test sets the signal by hand and never runs the read's hand-off — the hand-off moved into `settle_body_read` and `only_the_current_body_read_that_says_deletion_is_unconfirmed_tells_the_slot` covers stale, refused and current answers; the browser test covers the real read.
  - `[low]` `[patch]` `a_check_that_does_not_confirm_…` passes without the change — deleted; the claim is held by the slot test and the e2e.
  - `[medium]` `[patch]` Matrix rows (answer before the list) and other orderings untested — the e2e runs both orders (`list-first`, `answer-first`) on PG and Turso; the stage-independent structural claim is the slot test (the stage lives in the row's own signals).
  - `[medium]` `[patch]` The MutationObserver may count a moved element or miss the node — counts each notice element once by identity (`WeakSet`), so a reorder is not an addition.
  - `[low]` `[patch]` Test-only seam, `#[allow(clippy::too_many_arguments)]`, leftover listener, stalled list read, stale Design Notes — `SlotRecord` is now a component (no `allow`), Design Notes rewritten; the request listener lives with the page and the held list read is the test's point. The deferred-work seam line did change (item (e) marked resolved).
  - edge-case-hunter
  - `[low]` `[reject]` carried: `deletion_seen` is never cleared — same claim and code as the blind-hunter row above.
  - `[medium]` `[patch]` The notice counter counts a moved node — same root cause as the counter row above (identity set).
  - `[false]` `[reject]` Moving the focused row's node may drop focus — the test asserts the focus only after the answer and the answer-first order observed it kept after the list reordered A behind B (PG and Turso).
  - `[medium]` `[patch]` No web test drives the `SourceRecord` hand-off — same root cause as the hand-off row above (`settle_body_read` test).
  - `[false]` `[reject]` The tests would not fail on a revert — the slot test failed when the one `PendingDeletionRecord` site was wrapped in a `div` (observed), and the PG e2e failed at `sameButton` with the old `materials.rs` (observed).
  - `[false]` `[reject]` A blank slot when `deletion_pending` is true but the signal is not — both are set by the same `settle_body_read` call.
  - verification-gap
  - `[medium]` `[patch]` The `SourceRecord` to `deletion_seen` hand-off has no test that fails when it breaks — same root cause as the hand-off row above.
  - `[low]` `[patch]` `a_check_that_does_not_confirm_…` does not observe a remount — deleted (second row above).
  - `[low]` `[reject]` carried: the signal is sticky for the slot's life — same claim as the first reject above.
  - `[low]` `[patch]` The 8.20 note says the tests have not run — rewritten after the runs (first row above).
  - intent-alignment (descriptive; each divergence is a row)
  - `[low]` `[patch]` Only the body-read-first ordering is tested — the answer-first order was added; the list-first-without-a-body-read ordering is the existing row drawn from the list, covered by the existing keyboard check-again tests.
  - `[low]` `[reject]` The refresh is an artificial route release, not a live update — the held request is the server's real `read_topic_workbench_reflected` answer delayed; the CLI request that makes it is the live trigger. No other refresh path mounts the row differently.
  - `[low]` `[reject]` "Announced once" is counted from DOM insertions and status count, not an audible announcement — a browser test cannot hear a screen reader; one inserted status element is what a live region announces.
  - `[false]` `[reject]` No mutation evidence — observed (see the edge-case row above).
  - `[false]` `[reject]` PG and Turso not shown — both compose stacks ran the specs (21 passed each).
  - `[low]` `[reject]` The experience gate runs on one row in English only — `experience-gate.spec.ts` ran on both backends and `cargo xtask experience-check` passed; the row has the same markup in Korean.
  - `[low]` `[reject]` The `Confirmed` focus rule is checked only by SSR here — the existing `deletion-audit-flow` S4 and `checkAgainByKeyboard` assert it in the browser on both backends and passed.
  - `[false]` `[reject]` The server-side request path is untouched — the intent is the S-05 row; nothing in it excludes that.
  - `[false]` `[reject]` Incidental edits unexplained — `recoveryEnv` moved to `support.ts` for the new spec; the deferred-work seam line is item (e) marked resolved.

## Auto Run Result

**Summary.** The S-05 progress row is now one component at one place in a material's slot, so the list catching up with a deletion request no longer mounts it again. `MaterialSlot` owns a `deletion_seen` signal (kept for the slot's life); `SlotRecord` draws `PendingDeletionRecord` in one `match` arm when the material is no longer listed or the signal is set, and `SourceRecord` otherwise. `SourceRecord` tells the slot through `settle_body_read` when the current body read says the deletion is unconfirmed and draws nothing itself in that state. A check under way keeps its `busy`/`notice`/response, the progress read is not restarted, the result is announced once, and the existing rule gives the focus back to the button when the answer arrives (a busy button is `disabled`, a shared `ActionControl` rule left alone). A confirmed deletion still moves the focus to its result sentence. No server, wire, catalog or permission change.

**Files changed.**
- `crates/web/src/materials.rs` -- `deletion_seen` signal, `SlotRecord` component, `settle_body_read`, `SourceRecord` no longer draws the row; two web tests (`a_progress_row_the_body_read_started_stays_mounted_when_the_list_catches_up`, `only_the_current_body_read_that_says_deletion_is_unconfirmed_tells_the_slot`).
- `e2e/material-deletion.spec.ts` -- two browser tests (list catches up first, answer first) with held list and check responses, same-node/request-count/focus/announce-once/experience-floor assertions.
- `e2e/support.ts`, `e2e/deletion-audit-flow.spec.ts` -- `recoveryEnv` moved into support and imported.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- the 8.9 seam item (e) marked resolved; new `## 8.20` section.
- this plan.

**Review.** 28 findings from four lenses (blind-hunter, edge-case-hunter, verification-gap, intent-alignment): high 0, medium 6, low 13, false 9. Patches applied (grouped): the hand-off from `SourceRecord` to the slot extracted and tested (`settle_body_read`), the answer-first ordering added to the e2e, the notice counter made identity-based, a redundant SSR test deleted, `SlotRecord` made a component (no clippy `allow`), Design Notes and the deferred-work verification line corrected. Deferred 0. Rejected with reasons in the triage log: `deletion_seen` never reset (no path back to readable in a session), claims of compile/blank-row/focus-loss/revert-blindness (false, evidence recorded), artificial refresh/announce-count/Korean-only/Confirmed-by-SSR observations (low, covered elsewhere). Follow-up review recommended: false (patched entries are all verified by the tests below; no unverified risk named).

**Verification (A8; `RUST_LOG=warn`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, logs under `/tmp/b820`, run-owned env file `COMPOSE_ENV_FILES=/tmp/b820/run.env` and evidence dir `/tmp/b820/evidence`).**
- `cargo fmt --all` exit 0.
- `cargo test -p ideapot-web --features server --lib materials` exit 0 (62 passed, new tests included).
- Mutation: wrapping the `PendingDeletionRecord` of one arm in a `div` made the slot test fail (exit 101); reverted.
- `cargo clippy -p ideapot-web --all-targets --features server -- -D warnings` exit 0; `cargo clippy -p ideapot-web --target wasm32-unknown-unknown --no-default-features --features web -- -D warnings` exit 0.
- `cargo xtask experience-check` exit 0 (0 violations in 2781 scoped items).
- `cargo xtask verify` exit 0 (ALL GUARDS PASSED).
- `scripts/verify-browser.sh . /tmp/b820/evidence both --project=existing --no-deps material-deletion.spec.ts deletion-audit-flow.spec.ts deletion-dependents.spec.ts experience-gate.spec.ts` exit 0: PG 21 passed (175s), Turso 21 passed (161s), each run after `npm run check:helpers` and `npm run typecheck` (both exit 0 inside the run); both compose projects taken down by the script.
- Mutation in the browser: the same new test against the baseline `materials.rs` failed on PG at the same-button assertion; restored.
- Build note: the compose image build logs `wasm-opt failed ... unsupported version of DWARF` (existing, not from this change); the stack still built and served.

**Residual risks.** `deletion_seen` never clears within a slot's life (no path makes a requested deletion readable again in a session). "Announced once" is measured as one inserted status element, not through a screen reader. The ko row is covered by the existing Korean check-again test, not by the new ordering tests.

## Design Notes

Dioxus는 같은 template·같은 위치의 같은 컴포넌트를 diff하고 위치나 부모가 다르면 언마운트 후 새로 만든다. 그래서 `match { Some => SourceRecord{..PendingDeletionRecord..}, None => PendingDeletionRecord }`처럼 두 갈래에 따로 쓴 같은 컴포넌트는 같은 컴포넌트가 아니다. 한 `match`의 한 갈래(`Some(material) if !seen => SourceRecord`, `_ => PendingDeletionRecord`)에 두면 목록이 자료를 내렸든 본문 읽기가 먼저 알렸든 이어진다. 신호는 `MaterialSlot`(키 칸)이 가지므로 `SourceRecord`가 언마운트돼도 남는다. 칸 선택은 시험이 부를 수 있게 컴포넌트 `SlotRecord`로 뺐고, 본문 읽기 답을 신호에 알리는 일은 `settle_body_read`가 한다.

"다시 확인"이 busy인 동안 버튼은 `disabled`라 브라우저가 초점을 내려놓는다(공용 `ActionControl`의 규칙이며 바꾸지 않는다). 초점은 답이 오면 기존 규칙(`focus_element_when_settled`)이 버튼으로 돌려준다. 이 티켓이 지키는 것은 그 규칙이 닿을 행·작업이 목록 갱신으로 사라지지 않는 것이다.

## Verification

**Commands:**
- `cargo test -p ideapot-web --features server materials` -- expected: exit 0, 새 시험 통과
- `cargo clippy -p ideapot-web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- `cargo fmt --all` -- expected: exit 0
- `cargo xtask experience-check` -- expected: exit 0
- `cargo xtask verify` -- expected: exit 0
- `scripts/verify-browser.sh` PG·Turso, `check:helpers` + `typecheck` + `material-deletion.spec.ts`(+ `deletion-audit-flow.spec.ts`) -- expected: exit 0

**Manual checks (if no CLI):**
- PG·Turso 실행 로그에서 새 e2e 둘이 통과했음을 확인한다.
