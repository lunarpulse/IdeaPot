---
title: 'Refactor sweep(에픽 5 정리)'
type: 'refactor'
ticket: '11'
created: '2026-11-03'
status: 'built'
baseline_revision: '783563f242827d8561d2645d4d74819447564d36'
route: 'full'
route_source: 'pinned'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/epic-officialization-and-impact.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-refactor-sweep-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/AGENTS.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 에픽 5(5.1–5.10)가 끝난 HEAD `783563f`에는 같은 코드의 복사본이 남아 있다. topic 범위 명령 네 모듈(`official`·`execution`·`reconsideration`·`scope_objection`)이 사람 확인·idempotency key·guard+snapshot+구성원 판정·길이 접두 해시·입력 문구 변환을 각자 다시 쓰고, 반환 전 최종 접근 재확인이 세 읽기 서비스에 복사되어 있으며, 4.8·4.9·5.6이 함께 쓰는 `proposal_text`가 `breadth_depth.rs`에 있다. 웹의 결과 미확인 명령 장치(`Retry`·`Failure`·`check`)는 `execution.rs` 안에 있어 `reconsideration.rs`·`scope_objection.rs`가 그 파일에서 가져오고 `Outcome`·`RecoveryWording`을 다시 정의한다. 테스트 쪽에는 UUID 검사·JSON key·관련 구성원 fixture가 application·server 테스트 16개 파일에 바이트 단위로 복사되어 있고, 공용 conformance 파일은 12412줄(에픽 5에서 +5215)이며, e2e spec 11개가 같은 상수·문구를 복사했다. `deferred-work.md`에는 5.2가 이미 해결한 항목 두 개가 열린 채 남아 있다.

**Approach:** 시작 시점의 5.1–5.10 plan Review Triage Log·Implementation Notes, `deferred-work.md`, 코드 크기·복사본 조사(md5 그룹)로 후보를 모으고, 관측 동작·바이트·wire·DOM·이벤트·golden·테스트 단정을 바꾸지 않는 정리 8개만 낮은 위험 순으로 한다. 복사본은 본문이 같음을 확인한 곳(각 항목에 적은 위치)에서만 합친다. 동작·공개 규약·제품 판단이 필요한 후보는 이유와 함께 범위 밖으로 기록한다.

## Boundaries & Constraints

**Always:**

- 정리만 한다: HTTP 응답·DOM(id·문구·속성)·SSE·이벤트 바이트·ledger·idempotency digest에 들어가는 바이트 순서·오류 문구와 그 판정 순서·PG/Turso 읽기 수가 같다.
- 옮기는 함수·테스트는 본문을 그대로 옮긴다(가시성과 경로만 바뀐다). 옮긴 테스트는 단정·입력·타입을 그대로 유지한다.
- 각 항목 뒤 해당 crate를 `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso`(e2e 항목은 `--list`)로 확인하고 다음 항목으로 간다.
- 정리 때문에 우연한 구현 세부(비공개 helper 이름·파일 위치·주석 문장)만 고정하던 테스트가 깨지면 그 테스트를 다시 고정하지 말고 지운 뒤, 이름·이유·테스트 수 변화를 Implementation Notes에 적는다(예상 0건).
- 정리 뒤 전체 gate(fmt, clippy(+s3/extract), workspace test, local_blob, s3_blob, extraction, pg_ignored, conformance memory/PG/Turso, xtask verify, wasm build, wasm clippy, license, RustFS를 쓰는 PG·Turso compose e2e)가 통과한다.

**Never:**

- 새 기능, migration, 새/변경 persisted 이벤트, golden `.hex` 변경, wire/DTO·서버 함수·공개 `*Ports`/요청 struct 이름 변경, 제품 결정이 필요한 변경.
- 새 `#[allow(...)]`(conformance 하위 모듈은 부모 파일의 `#![allow]`를 물려받으므로 다시 적지 않는다), `serde_json::Value`, 새 테스트 추가, 기존 단정의 수정·약화, e2e 테스트 수·이름 변경.
- 본문이나 반환 모양이 다른 복사본을 억지로 합치기(Design Notes의 "범위 밖" 목록).
- tuple 패턴에서 command guard를 `_`로 받기(즉시 drop되어 직렬화가 깨진다; 반드시 `_guard`처럼 이름 있는 binding).
- `.env*`, `_bmad-output/initiative-ideapot-shared-context/walkthrough-spike-2-1-turso-tracer/` 수정.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|---|---|---|---|
| topic 명령 prelude | 사람 아닌 principal, 잘못된 id, 비구성원, 비관련, 같은 command replay | 네 명령이 지금과 같은 순서로 같은 `WorkbenchError`(문구 포함)를 내고, replay는 권한 판정 뒤에만 | 기존 문구 그대로 |
| idempotency digest | 같은 요청 | `length_prefixed` 공용화 전후 같은 바이트를 같은 순서로 hash | 없음 |
| 반환 전 접근 재확인 | 읽기 중 구성원 제거·사안 전진 | official·execution·impact 읽기가 지금처럼 `NotFound`/`Conflict` | 없음 |
| 웹 명령 장치 이동 | 응답 유실·Conflict·Reload | 같은 retained request·같은 문구·같은 focus | 기존 문구 그대로 |
| 테스트 helper 이동 | UUID 검사·key 목록·관련 fixture | 같은 판정·같은 commit batch 바이트 | 없음 |
| conformance 분할 | memory·PG·Turso | transcript가 정리 전과 바이트 동일 | 없음 |
| e2e 상수 이동 | 표의 spec | `--list` 동일, `test(`/`expect(` 줄 변화 없음 | 없음 |

</intent-contract>

## Code Map

- `crates/application/src/services/mod.rs` -- 공용 입력 검증(`LineProblem`·`one_line`·`text_block`)·`member_name`이 있는 곳
- `crates/application/src/services/{official,execution,reconsideration,scope_objection}.rs` -- 에픽 5 topic 범위 명령; prelude 복사본
- `crates/application/src/services/{official,execution,impact}.rs` -- 반환 전 접근 재확인 복사본
- `crates/application/src/services/{breadth_depth,wording_clarification,key_questions}.rs` -- `proposal_text` 정의·호출
- `crates/web/src/{execution,reconsideration,scope_objection,lib}.rs` -- 결과 미확인 명령 장치와 그 사용처
- `crates/application/src/testkit/{mod.rs,conformance/persistence.rs}` -- 테스트 지원·공용 conformance
- `crates/application/tests/{execution,execution_freeze,officialization,reconsideration,scope_objection,impact_review}.rs`, `crates/server/tests/{execution_access,execution_freeze_access,impact_review_access,officialization_access,premise_links_access,reconsideration_access,scope_objection_access,topic_agreement_access,wording_clarification_access,wording_refinement_access}.rs` -- helper 복사본
- `e2e/support.ts`, `e2e/{execution-freeze,execution-records,expert-request,expert-response,impact-review,officialization,premise-links,reconsideration,scope-objection,wording-clarification,wording-refinement}.spec.ts` -- 상수 복사본
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`

## Tasks & Acceptance

**Execution (낮은 위험 순):**

- [ ] 1. `crates/application/src/services/breadth_depth.rs`, `services/mod.rs`, `services/wording_clarification.rs` -- `proposal_text`(`breadth_depth.rs:132-157`, 상수 `MAX_PROPOSAL_CHARS` 포함)를 `services/mod.rs`의 `one_line`·`text_block` 옆으로, 그 단위 테스트 `proposal_text_rejects_disallowed_controls_before_trimming`만 담은 `breadth_depth.rs:852-872`의 `#[cfg(test)] mod tests`를 통째로 `services/mod.rs` 끝으로 본문 그대로 옮기고(`use super::proposal_text;` 그대로), 호출부 `breadth_depth.rs:169,179`와 `wording_clarification.rs:158`은 `super::proposal_text`로 바꾼다 -- 4.8·4.9·5.6 공용 helper가 한 모듈의 사적 위치에 있음(5.6 Review Triage Log). 증명: `cargo test -p ideapot-application --lib proposal_text`, `--test breadth_depth --test individualized_questions --test wording_clarification`.
- [ ] 2. 새 `crates/application/src/services/topic_command.rs`(`services/mod.rs`에 `mod topic_command;`) -- `execution.rs`와 `scope_objection.rs`에 같은 본문으로 있는 `invalid`(`execution.rs:163-165`/`scope_objection.rs:133-135`), `length_prefixed`(`:212-216`/`:168-172`), `person`(`:218-230`/`:194-206`; `NOT_HUMAN` 문구를 인자로 받는 `person(principal, not_human)`), `command_key`(`:232-244`/`:208-220`; `topic_command_key`), `member_snapshot`(`:246-265`/`:222-241`; `ports` 대신 `commit: &dyn CommitPort, reads: &dyn WorkbenchReadPort`)과 `LineProblem` → 문구 세 개 변환(`execution.rs:167-173` `problem`, `scope_objection.rs:138-144`의 match; `line_problem_error(found, [&str; 3])`)을 `pub(super)`로 둔다. 두 모듈의 지역 정의를 지우고 호출한다(모듈 한도를 담은 지역 `block` wrapper는 남김). 같은 prelude를 inline으로 쓰는 `reconsideration.rs:186-229`(사람 확인, `text_block` 문구 match, `:211-212` 길이 접두, key, guard·snapshot·구성원 판정)와 `official.rs:137-160`(사람 확인, key, guard·snapshot·구성원 판정)도 같은 helper로 바꾼다. 판정 순서(사람 → 입력 → digest → key → guard → snapshot → 구성원 → 관련 → replay)와 hash에 넣는 바이트는 그대로이고, guard는 `let (_guard, snapshot) = member_snapshot(...).await?;`로 받는다 -- 에픽 5 명령 네 개의 prelude 복사본 제거. 증명: `cargo test -p ideapot-application --test officialization --test execution --test execution_freeze --test reconsideration --test scope_objection --test persistence_conformance`.
- [ ] 3. `crates/application/src/services/{mod,official,execution,impact}.rs` -- 반환 전 최종 접근 재확인 복사본 `official.rs:587-603`(method `recheck_access`, 호출 `:472`·`:617`), `execution.rs:1248-1257`, `impact.rs:137-146`을 `services/mod.rs`의 `pub(super) async fn recheck_topic_access(access: &Arc<dyn AccessReadPort>, viewer: Uuid, topic_id: Uuid, topic_version: u64) -> Result<(), WorkbenchError>`(본문: `AccessService::new(access.clone()).topic_access(viewer, topic_id)` → 없으면 `NotFound`, `!allowed`면 `NotFound`, 버전 다르면 `Conflict`) 하나로 바꾸고, 호출 위치(모든 본문 hydration 뒤)는 옮기지 않는다. `official.rs`의 method는 지운다 -- 5.4 리뷰(`recheck_access` 공통화)가 한 파일 안에서만 한 공통화를 세 읽기에 맞춤. 증명: `--test officialization --test execution --test impact_review --test premise_links`(port 호출 순서 단정 포함).
- [ ] 4. 새 `crates/web/src/command.rs`(`lib.rs`에 `pub(crate) mod command;`), `crates/web/src/{execution,reconsideration,scope_objection}.rs` -- `execution.rs`의 일반 장치 `CONFLICT`·`Failure`·`failure`(`:405`, `:409-432`), `TextProblem`·`checked`·`Wording`·`check`(`:447-496`), `Command` trait(`:672-675`), `retained`·`Retry`(`:704-786`), `Outcome` struct(`:790-795`), `use_retry`(`:854-869`), `RecoveryWording` struct(`:896-901`)를 본문 그대로 `command.rs`로 옮긴다(`Failure` doc의 "this execution"만 "the target"처럼 일반 문장으로; 주석만). `CONFLICT_TEXT`, `Command` impl 세 개, `OutcomeSlot`·`OutcomeLine`·`settle`·recovery 상수는 `execution.rs`에 남긴다. `reconsideration.rs:248-253`·`scope_objection.rs:390-395`의 `Outcome`과 `scope_objection.rs:159-164`의 `RecoveryWording`을 지우고 `crate::command`에서 가져온다. import는 `crate::execution::{check, failure, ...}`(`reconsideration.rs:10`, `scope_objection.rs:16`)과 `crate::execution::CONFLICT`(`reconsideration.rs:855`, `scope_objection.rs:1282,1335,1477,1511,1523`)를 `crate::command`로. `execution.rs`의 테스트(`:1404` 이하; `retained`·`failure`·`Retry` 상태 전이 테스트 `:2061-2287`은 실행 wire 요청으로 검사함)는 옮기지 않고 `use crate::command::...`로 컴파일되게 한다; 이를 위해 테스트가 부르는 `retained`만 `pub(crate)`로 연다 -- 5.3 장치를 5.8·5.10이 `execution.rs`에서 빌려 쓰고 struct를 복사함. 증명: `cargo test -p ideapot-web --features server`(테스트 수 동일), wasm clippy.
- [ ] 5. 새 `crates/application/src/testkit/inspection.rs`·`testkit/relation_fixture.rs`(`testkit/mod.rs`에 `pub mod`) -- 본문 그대로 `pub fn contains_uuid(text: &str) -> bool`, `pub fn uuids(text: &str) -> BTreeSet<Uuid>`, `pub fn json_keys(json: &str) -> Vec<String>`, `pub async fn relate_member(store: &MemoryCommitPort, owner: Uuid, topic: Uuid, member: Uuid)`(`actor(owner).actor` 자리에 같은 `Actor { kind: Human, id: owner.to_string() }`)를 둔다. 호출 파일은 지역 정의(바로 위 doc 주석 포함)를 지우고 alias import로 호출부를 유지한다: `has_uuid` ← `contains_uuid as has_uuid`: application `execution.rs:172-183`, `execution_freeze.rs:123-134`, `officialization.rs:98-109`, `reconsideration.rs:125-136`, `scope_objection.rs:171-182`; `contains_uuid`: server `execution_access.rs:65-76`, `officialization_access.rs:60-71`, `scope_objection_access.rs:61-72`; `uuids`(`BTreeSet<Uuid>`판만): application `impact_review.rs:130-136`, server `execution_freeze_access.rs:86-92`, `impact_review_access.rs:84-90`, `premise_links_access.rs:48-54`, `reconsideration_access.rs:66-72`; `keys` ← `json_keys as keys`(JSON 문자열판만): server `execution_access.rs:57-63`, `execution_freeze_access.rs:78-84`, `impact_review_access.rs:72-78`, `officialization_access.rs:52-58`, `reconsideration_access.rs:58-64`, `scope_objection_access.rs:49-55`, `wording_clarification_access.rs:99-105`, `wording_refinement_access.rs:69-75`; `relate` ← `relate_member as relate`: server `officialization_access.rs:133-191`, `premise_links_access.rs:114-172`, `topic_agreement_access.rs:166-224`, `wording_clarification_access.rs:245-303`, `wording_refinement_access.rs:194-252`. 쓰지 않게 된 import는 지운다. application crate는 `clippy::expect_used`를 켜지 않으므로(`ideapot-domain`만 deny, `crates/domain/src/lib.rs:6-8`) 옮긴 본문의 `.expect`는 allow 없이 그대로 둔다; clippy가 막으면 멈추고 보고한다 -- 테스트 16개 파일(application 6, server 10)의 바이트 동일 helper. 증명: 해당 application test target, `cargo test -p ideapot-server --features test-kit --test <위 10개>`.
- [ ] 6. `crates/application/src/testkit/conformance/persistence.rs` → 새 하위 파일 `testkit/conformance/persistence/{officialization,execution,scope_objection}.rs`(부모에 `mod officialization; mod execution; mod scope_objection;`, 비-`mod.rs` 하위 모듈이라 파일 이름 변경 없음) -- 에픽 5 구간 `:6861-11783`(공식화 상수·`officialization_events`·`officialization_statement`·`officialization_fixture`, `decision_officialization`, `execution_records`, `decision_premise_change`, `decision_reconsideration`, `execution_freeze`, `participation_scope_objection`; 바깥에서 이 구간의 정의를 쓰는 곳은 `run`뿐)을 본문 그대로 옮긴다: `officialization.rs` = 공식화 상수·helper·`decision_officialization`·`decision_premise_change`·`decision_reconsideration`, `execution.rs` = `execution_records`·`execution_freeze`, `scope_objection.rs` = `participation_scope_objection`. 각 파일은 `use super::*;`(부모의 사적 정의·`use`도 하위 모듈에서 보임), 형제가 쓰는 helper·상수와 시나리오 함수만 `pub(super)`, `run`(`:1107-1112`)의 호출 순서는 그대로. 하위 파일에 `#![allow]`를 다시 적지 않는다(부모 `:3`의 lint 수준을 물려받음) -- 12412줄 파일 중 에픽 5가 더한 5215줄의 기계적 분리(4.10 attention 분할과 같은 방식). 증명: 정리 전후 memory transcript `cmp` 동일, PG·Turso conformance 통과.
- [ ] 7. `e2e/support.ts`와 spec 11개 -- 바이트 동일(또는 매개변수 이름만 다른) 상수를 `support.ts` 새 절 "Shared expectations (epic 5)"로 `export`하고 spec은 import한다(이름·본문 그대로, 주석 "Waits for another browser's live refresh, or a CLI-triggered one." 포함): `live`(`execution-freeze:74`, `execution-records:77`, `impact-review:71`, `scope-objection:87`, `wording-clarification:14`, `wording-refinement:42`), `cliLive`(`execution-freeze:75`, `execution-records:78`, `impact-review:72`, `reconsideration:56`, `scope-objection:88`), `conflict`(`execution-freeze:53`, `execution-records:46`, `officialization:25`, `scope-objection:62`, `wording-refinement:39`), `notificationKeys`(`execution-records:72`, `expert-request:24`, `expert-response:25`, `officialization:39`, `premise-links:40`, `scope-objection:84`), `uuid` `/…/i`(`execution-freeze:72`, `execution-records:73`, `officialization:40`, `scope-objection:85`), `uuids` `/…/gi`(`impact-review:69`, `premise-links:41`, `reconsideration:54`; `wording-clarification:18`의 같은 `/gi` `uuid`는 지우고 `:91` 한 곳을 `uuids`로), `escape`(`execution-records:75`, `reconsideration:405-407`, `scope-objection:643-645`), 실행 판단 문구 `holdsOnly`·`missing`·`differ`·`holds`(`execution-freeze:55-58`, `execution-records:49-52`), 정지 문구 `haltedState`·`haltedOpen`·`haltedClosed`(`execution-freeze:39,41-44`, `scope-objection:65-69`), 재논의 문구 `openHeading`·`closedByOfficial`(`execution-freeze:62-63`, `reconsideration:29,39`), 두 인자 `statusLine`(`execution-freeze:64`, `reconsideration:49`, `scope-objection:72`; `officialization:32`의 세 인자판은 그대로), `opened`(`premise-links:39`, `reconsideration:46`, `scope-objection:70`), `reofficializedLine`(`reconsideration:45`, `scope-objection:71`). 테스트 이름·순서·`expect(`·대기·timeout은 한 글자도 바꾸지 않는다 -- 에픽 5 spec 상수 복사본. 증명: `--list` 동일, 아래 diff grep.
- [ ] 8. `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- (a) 4.7 `dissent_items` handle 매핑 항목(`:147-149`)에 `resolved:` 줄: 5.2가 내부 carrier로 해결(`services/agreement.rs:36,502-506`, `attention/items.rs:646-656`, wire·DTO 변화 없음). (b) 4.10 `too_many_arguments` 항목(`:179-181`)에 `resolved:` 줄: 5.2가 23곳 모두 port·request struct로 옮김(`git grep 'too_many_arguments' -- crates xtask` 0건). (c) Design Notes "범위 밖(새로 기록)" 항목을 `## Deferred from: epic-officialization-and-impact inception (2026-11-01)` 절 끝에 `source_plan: …/epic-officialization-and-impact/story-refactor-sweep-plan.md`로 더한다. 기존 문장은 지우지 않는다.

**Acceptance Criteria:**

- Given baseline 기준, when 8개 항목을 마치면, then 전체 gate가 통과하고 workspace test 수는 정리 전 측정값(5.10 gate 1693)과 같으며(우연한 구현 세부만 고정한 테스트를 지웠다면 그 수만큼만 적고 Implementation Notes에 이름을 적음), e2e는 stack마다 100 passed이고 `--list` 출력(이름·파일·project)이 정리 전과 같다.
- Given 같은 기준, when `git diff <baseline> --stat -- '*.hex' crates/domain/tests/golden/`를 보면, then 출력이 없다.
- Given 같은 기준, when `git grep -c '#\[allow(' -- crates xtask`의 합을 세면, then 정리 전과 같다(새 allow 없음).
- Given 바뀐 Rust 코드, when diff를 보면, then 새 `serde_json::Value`, 새 테스트, 오류 문구·digest 입력·wire/이벤트 변경이 없고 옮긴 테스트의 단정은 그대로다.
- Given 바뀐 e2e spec, when diff를 보면, then `test(`·`expect(`·timeout 줄이 바뀌지 않고 정의 삭제와 import·식별자 변경만 있다.

## Implementation Notes

- 2026-11-03 구현: 항목 1–8의 코드·문서 정리를 모두 반영했다. status·baseline_revision·`<intent-contract>`는 보존했고 stage·commit은 하지 않았다.
  1. `proposal_text`·한도 상수·기존 단위 테스트를 `services/mod.rs`로 본문 그대로 옮겼다.
  2. 네 topic 명령이 `topic_command`의 입력 오류·사람 판정·key·길이 접두·guard/snapshot helper를 쓴다. `_guard` binding을 유지하고 검증→digest→guard→snapshot→구성원/관련 판정→replay 순서와 digest update 순서를 diff로 확인했다.
  3. official·execution·impact의 최종 접근 재확인은 hydration 뒤 원래 위치에서 공용 helper를 호출한다.
  4. 웹 일반 명령 장치는 `command.rs`로 옮겼으며 명령별 controller·settle·문구 상수·테스트는 원래 모듈에 둔다. 중복 `Outcome`·`RecoveryWording`만 제거했다.
  5. inspection·relation fixture를 testkit으로 옮기고 application 6개·server 10개 테스트 파일은 alias import로 기존 호출·단정을 유지한다.
  6. conformance 에픽 5 시나리오를 세 하위 파일로 옮겼다. 부모 run 순서와 기존 allow는 그대로이며 자식 파일에 allow를 추가하지 않았다.
  7. e2e 공통 상수는 support.ts로 옮겼다. `wording-clarification`의 기존 `/gi` 이름은 `uuids as uuid` import로 유지하여 `expect(` 줄도 바꾸지 않았다.
  8. deferred-work의 이미 해결된 두 항목에 resolved 줄을 더하고 승인된 범위 밖 네 항목만 추가했다.
- 증거 디렉터리: `/tmp/ideapot-511-sweep-20261103`. `commands.jsonl`에 실행 명령·원 exit code·초 단위 소요·전체 로그 경로를 기록했다. 첫 광범위 before `--list` 빌드는 3600초 제한으로 중단되어 성공 증거로 쓰지 않았고, 남은 자기 rustc/linker 자식만 종료한 뒤 cargo를 하나씩 실행했다.
- 정리 전 workspace 기준은 오케스트레이터가 확인한 5.10 `cargo test --workspace`의 **1693 passed**다. 삭제된 이전 gate 로그 때문에 crate별 before runtime 수를 재구성하지 않고, 정리 전후 crate별 테스트 이름 multiset과 assertion/panic 줄 multiset을 각각 파일로 보존하여 `cmp` exit 0을 확인했다. 테스트 추가·삭제·단정 수정은 0건이다. 정리 후 구현자 실행 수는 domain 400, application 701, web(server) 241, wire 100, server 접근 10, adapter event-wire 17 passed다. 전체 workspace after 1693 및 전체 PG/Turso 각 100건 gate는 오케스트레이터가 이어서 실행한다.
- 구현자 검증은 모두 exit 0: `cargo fmt --all`·`cargo fmt --check`, workspace all-targets check(pg,turso), workspace all-targets clippy(pg,turso, `-D warnings`), wasm web clippy(`-D warnings`), 위 여섯 crate 대상 테스트, memory conformance 1건, PG ignored conformance 1건, Turso conformance 7건. memory transcript before/after `cmp` exit 0이다.
- 불변성 증거: golden `.hex` diff 출력 없음, tracked crates·xtask의 `#[allow(` 합 **31→31** 및 파일별 count `cmp` exit 0, 새 allow·`serde_json::Value` diff 줄 없음, e2e 새 `test(`/`expect(` 줄 없음. `--list`는 **100 tests / 39 files→100 tests / 39 files**이며 이름·파일·project를 담은 정규화 출력 `cmp` exit 0이다. 저장소 루트 `target/`는 생성되지 않았다.
- 대표 PG compose 검증: 이미지 build 1회(exit 0, 508.99초), startup 18.66초, HTTP readiness·npm 준비 3.25초를 분리 기록했다. 변경된 11개 spec(`execution-freeze`, `execution-records`, `expert-request`, `expert-response`, `impact-review`, `officialization`, `premise-links`, `reconsideration`, `scope-objection`, `wording-clarification`, `wording-refinement`)과 회귀 5개(`ai-stale`, `private-revision`, `invariant-impact`, `topic-workbench`, `consensus`)를 각각 별도 invocation으로 실행하여 **43 passed, 실패 0**(브라우저 invocation 합 685.74초)을 확인했다. 마지막 `docker compose --profile e2e down -v`도 exit 0이다. 전체 PG/Turso suite는 이 대표 검증과 구분하여 오케스트레이터 gate에 맡긴다.


## Plan Change Log

- 2026-11-03: 독립 파일 집합(서비스·웹·testkit·conformance·e2e)은 병렬로 이동하고 모든 변경이 모인 뒤 단독 cargo로 check·clippy·대상 테스트를 실행했다. 항목마다 동일 workspace check를 중복 실행하지 않았으며 전체 항목의 컴파일·정적 검사 범위는 동일하다.
- 2026-11-03: 계획의 dummy env만으로는 e2e `--list`가 `IDEAPOT_CONTEXT_INPUT_BUDGET` 누락 때문에 exit 1이므로 동일 before/after 환경에 `4096`을 추가했다. 원 실패 로그도 보존했다. 정의 삭제로 source line/column이 이동하므로 raw 출력은 보존하되 그 좌표만 정규화하여 이름·파일·project 전체를 `cmp`했다.
- 2026-11-03: 항목 7의 `.match(uuids)` 호출 변경 대신 `uuids as uuid` import를 택했다. 동일 `/gi` 정규식이며 사용자의 `expect(` diff 줄 0건 제약을 만족한다.
- 2026-11-03: 광범위 before all-feature 목록 빌드가 중단된 뒤, 오케스트레이터 지시에 따라 기존 workspace 기준 1693을 사용하고 전체 gate 재실행은 오케스트레이터에 맡긴다. 구현자는 대상 crate·세 backend conformance·대표 PG spec 검증을 담당한다.


## Review Triage Log

## Design Notes

**범위를 정한 방법.** 5.1–5.10 plan의 Review Triage Log는 정리성 지적을 모두 patch로 닫았다(5.1 응답 유실 복구, 5.3 R1/R2, 5.4 여섯 건, 5.5 두 건, 5.6 `proposal_text` 제어 문자, 5.7 세 건; 5.2는 findings 없음; 5.8·5.9·5.10은 기록 없음). 남은 `[defer]`는 없고, Implementation Notes의 "공통화" 메모 두 개(5.4 `recheck_access`, 5.6 공유 제안 helper)가 항목 3·1의 근거다. `deferred-work.md`의 에픽 5 항목은 기능·결정(결정별 무효화, AI 추론 전제, 공식화 Conflict, 가역성 재분류)이라 정리가 아니고, 5.2가 해결한 4.7·4.10 항목 두 개는 열린 채라 항목 8에서 닫는다. 나머지는 코드 조사에서 나왔다: 서비스·웹·테스트·e2e 최상위 정의의 md5 그룹(본문 동일 복사본만 채택)과 에픽 5 전후 줄 수(`a1b574b~1` 대비: conformance 7197→12412, `web/agreement.rs` 658→1750, `attention/items.rs` 883→1282, `context_reason.rs` 381→723, `e2e/support.ts` 418→1116).

**항목 2의 동일성.** `execution.rs`와 `scope_objection.rs`의 `invalid`·`length_prefixed`·`person`·`command_key`·`member_snapshot`은 port 타입 이름과 `NOT_HUMAN` 문구만 다르다. 네 `*Ports` struct는 필드(`commit`·`reads`·`ids`·`clock`)가 같으므로 helper가 `&dyn CommitPort`·`&dyn WorkbenchReadPort`를 받으면 모두 쓸 수 있다. `reconsideration.rs`·`official.rs`의 inline 판정은 같은 호출을 같은 순서로 한다. 길이 접두는 `update(len as u64 BE)` 뒤 `update(bytes)` 두 호출이라 inline과 바이트가 같다.

**범위 밖으로 둔 것(이유).**

- 네 `*Ports` struct(`ExecutionPorts`·`OfficializationPorts`·`ReconsiderationPorts`·`ScopeObjectionPorts`, 필드 동일)를 하나로: 공개 이름 변경이 20개 파일 115곳에 퍼지고 5.2가 정한 "명령마다 port 묶음" 규약을 바꾼다. 리뷰 근거 없음.
- `body`/`optional_body` method 복사본(`agreement`·`execution`·`official`·`scope_objection`·`understanding`·`workbench` + `impact.rs:618-636` free fn, 호출 68곳): 각 서비스의 `content` 필드 타입이 달라(`Arc`/`&dyn`) 5줄 wrapper를 없애는 대신 호출 모양이 모두 바뀐다. 이득이 작다.
- 에픽 5 이전 명령(`agreement`·`understanding`·`workbench`·`sharing`·`topic_membership`·`topic_opening`·`expert_request`·`key_questions`·`breadth_depth`)의 inline key·길이 접두: 다른 접근 경로(guard 전 `AccessService::topic_access`)와 오래된 digest라 바이트 위험에 비해 이득이 없다. `attention`·`sharing_policy`의 `human_id`·`command_key`·`record`는 4.10 deferred 그대로(오류 타입·scope marker가 다름).
- `wording_clarification::field_text`(`:110-131`, 여러 줄 정규화) / `proposal_text`(한 줄, 공백 치환) / `text_block`(거부만): 규칙이 달라 합치지 않는다. `attention/items.rs:86`의 `member_name(…, fallback)`은 대체 문구가 달라 `services::member_name`과 다르다. conformance `persistence.rs:7180-7188`의 이름 closure는 기대값을 독립 계산하는 oracle이라 둔다.
- 웹 `agreement.rs::TopicAgreement`(`:190-740`, 약 550줄) 분할: 결과 미확인 요청을 소유하는 안정 컴포넌트라(Added lessons) 나누면 unmount·task 취소 위험. 5.1·5.5·5.6의 개별 retry 상태(`official_retry`, refinement fieldset, clarification lock)를 `Retry<T>`로 옮기는 것과 `reconsideration::NoChangeController`/`scope_objection::Controller<T>` 통합도 focus·잠금·settle 반환 모양이 달라 동작 변경 위험이 있어 미룬다.
- `workbench.rs`(3136)·`context_assembler.rs`(2373)·`web/workbench.rs`(3496)·`routes.rs`(2718): 에픽 5 이전 부채(에픽 5 증가 +151/+485/+14/+31). `attention/items.rs`는 항목 도출 한 관심사라 4.10 분할 기준에 맞지 않는다.
- 테스트: `Recording` commit spy(application 4곳 + 다른 변형 3곳)는 `ports()`가 명령별 port 타입에 묶이고 변형 본문이 다르다. server `actor`(19곳)는 대부분 에픽 5 이전 파일이고 8줄이다. domain `id`·`r`·golden support 복사본은 에픽 1–2부터의 관례다. `uuids -> BTreeSet<String>`판(`wording_clarification_access.rs:83`, `wording_refinement_access.rs:113`)과 `attention.rs`·`individualized_questions.rs`의 `keys`는 반환·본문이 달라 둔다.
- e2e: spec별 `setup`, 두 모양의 `consensusOn`·`statusLine`, 문장이 다른 `onlyRelated`, 이름이 일반적인 `read`·`OWNER`·`RELATED`는 옮기지 않는다.
- adapters·testkit의 기존 `#[allow(clippy::disallowed_*)]`·`expect_used` allow: 범위 밖(새로 더하지 않는 것만 지킨다).

**범위 밖(새로 기록, 항목 8c).**

- 네 topic 명령 `*Ports` struct 통합(공개 이름 변경; 다음 규약 정리와 함께).
- 서비스 `body`/`optional_body` wrapper 7벌과 에픽 5 이전 명령의 inline prelude·길이 접두.
- 웹 5.1·5.5·5.6 retry 상태와 `NoChangeController`/`Controller<T>`를 `command.rs`의 `Retry<T>` 하나로(동작·focus 회귀 테스트와 함께), `TopicAgreement` 분할.
- 테스트 `Recording` spy와 server `actor` 복사본의 testkit 이동.

**사용자 결정:** 없음. 모든 항목은 동작이 같은 정리이고, 범위 밖 항목은 근거와 함께 deferred-work에 남는다.

**위험과 대응.** 항목 2는 guard 수명(`_guard` binding)과 판정 순서가 주 위험이라 replay-before-authorization·Conflict 테스트가 막는다. 항목 4는 import 경로와 `pub(crate)` 가시성만 바뀌고 wasm clippy가 확인한다. 항목 6은 이동만이라 transcript `cmp`와 `--color-moved`로 본문 동일을 본다. 항목 7은 이름 가림(spec 지역 정의와 import가 같은 이름)이 주 위험이라 항목마다 `--list`와 타입 검사로 확인한다.

## Verification

**Commands:** (`set -o pipefail`, run-owned 로그, `unset RUST_LOG`, `RUST_BACKTRACE=1`, 컨테이너에서 물려받은 `CARGO_TARGET_DIR`·`RUSTC_WRAPPER`·`SCCACHE_DIR`, cargo는 한 번에 하나)

- 정리 전 기준 기록: `npx --prefix e2e playwright test --config=e2e/playwright.config.ts --list`(더미 env `IDEAPOT_CLI=/bin/false IDEAPOT_QUESTION_LIMIT=10` + 모든 `TRACER_*_PASSWORD`·`DEMO_*_PASSWORD=x`), `IDEAPOT_CONFORMANCE_REPORT=<log>/before.txt cargo test -p ideapot-application --test persistence_conformance`, `git grep -c '#\[allow(' -- crates xtask` 합 -- expected: 각 항목 뒤·마지막에 같은 출력
- 항목마다: `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` -- expected: exit 0
- `cargo fmt --all && cargo fmt --check`; `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings`; `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` -- expected: exit 0
- `cargo test -p ideapot-application`, `cargo test -p ideapot-web --features server`, `cargo test -p ideapot-server --features test-kit --test <항목 5의 server 10개>` -- expected: 실패 0, 수 정리 전과 같음
- PG·Turso conformance(impl-rules 명령) -- expected: exit 0; memory transcript `cmp before.txt after.txt` 동일
- 전체 gate(오케스트레이터): fmt, clippy(+s3/extract), workspace test, local_blob, s3_blob, extraction, pg_ignored, conformance, xtask verify, wasm build/clippy, license, RustFS를 쓰는 PG·Turso compose e2e -- expected: workspace 정리 전 수와 동일, e2e 각 100 passed
- `git diff <baseline> --stat -- '*.hex' crates/domain/tests/golden/` -- expected: 출력 없음
- `git diff <baseline> -- e2e/ ':!e2e/support.ts' | grep -E '^\+.*\b(test|expect)\('` -- expected: 출력 없음
- `git diff <baseline> -- crates | grep -E '^\+.*(serde_json::Value|#\[allow\()'` -- expected: 출력 없음

**Manual checks (if no CLI):**

- `git diff <baseline> --color-moved=zebra -- crates/application/src/testkit/conformance crates/web/src/command.rs crates/web/src/execution.rs`로 항목 4·6이 이동뿐인지 본다.
- 항목 2의 네 명령에서 판정 순서와 digest `update` 호출 순서가 정리 전과 같은지 diff로 본다.

## Auto Run Result

- 결과: built. 2026-11-03.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1693 passed(기준 1693과 동일), local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 100 passed, e2e_turso 100 passed.
- 리뷰: gpt-6.1-sol 리뷰어 1회, low 1건(deferred-work 문서의 타입 이름 오기)을 수정. 동작 보존 결함 없음.
- 동작 보존: golden·wire·DOM·e2e 개수 변경 없음, 새 `#[allow]` 없음(31→31).
