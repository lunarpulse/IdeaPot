---
title: '여는 정리: 명령 인자 묶음과 안전한 구성원 식별'
type: 'refactor'
ticket: '2'
created: '2026-11-02'
status: 'built'
baseline_revision: 'a1b574bdbe8354366cf5c2ad106a117c24c75a6d'
route: 'one-shot'
route_source: 'pinned'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-officialization-and-impact/epic-officialization-and-impact.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-facilitation-depth/story-refactor-sweep-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 엔트리 2의 description은 application 명령 21곳의 `too_many_arguments` 예외와 attention의 handle 역매핑을 정리하라고 한다. 실제 시작 검색은 application 서비스 21곳과 테스트 파일 수준 2곳, 총 23곳이다. 선행 조건은 `after = [1, "4.7", "4.9"]`이며 5.1 공식화 코드는 이미 allow가 없다.

**Approach:** 4.9의 `AdoptKeyQuestionsPorts`/`AdoptKeyQuestionsRequest`, `UnderstandingReads`처럼 서비스 의존성을 ports, 명령 입력을 request로 묶는다. 호출부를 모두 한 번에 옮기고 낡은 시그니처·예외를 남기지 않는다. 테스트 helper도 작은 ports/request 구조체로 옮긴다. agreement 구성원 id는 **직렬화하지 않는 application 내부 carrier**로만 attention에 전달한다. 공용 wire DTO는 handles-only를 유지하여 일반 topic 구성원에게 계정 UUID가 새로 노출되지 않는다.

## Boundaries & Constraints

**Always:** 관측 동작·검증 순서·오류·digest·이벤트·읽기 수·DOM·테스트 개수와 단정은 보존한다. web/server/application/adapters/xtask의 해당 호출부를 모두 맞춘다. 같은 pinned snapshot에서 wire 구성원과 id를 같은 순서로 조립한다.

**Never:** persisted 이벤트·persistence port 계약·migration·`.hex`·다른 plan을 바꾸지 않는다. 새 allow·호환 래퍼·새 테스트·단정 변경·추가 DB 읽기를 만들지 않는다. 공용 wire에 account/member UUID를 넣지 않는다.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected | Error |
|---|---|---|---|
| 명령 호출 | 기존 ports·입력 | 묶음으로 같은 값과 순서를 전달 | 기존 오류 그대로 |
| 테스트 helper | 기존 ledger append | 같은 event와 id 생성 순서 | 기존 단정 그대로 |
| 이견 attention | 동일/변경된 handle | 내부 member id로 기존 statement event 식별 | handle 역조회 없음 |
| 일반 agreement 응답 | topic 구성원 | 기존 handles-only DTO와 바이트 모양 | UUID 추가 없음 |
| 빈 결정 | 결정 없음 | 빈 내부 id 목록, 기존 빈 attention | 기존 결과 그대로 |

</intent-contract>

## Code Map

시작 검색의 정확한 위치와 선택한 묶음(행 번호는 baseline):

| 파일 (`crates/application/src/services/` 기준) | allow 행 / 함수 | 묶음 |
|---|---|---|
| agreement.rs | 500 `handle_agreement_inner` | 내부 AgreementCommandPorts + 기존 wire request |
| ai_session.rs | 245 `ask_question`, 711 `record_insight`, 831 `compose_summary`, 1200 `raise_question_limit` | 각 서비스 ports + 명령 request |
| artifact_handler.rs | 455 `handle_link_artifact` | ports + 기존 명령 입력 |
| attachments.rs | 38 `store_attachment` | ports + 저장 request |
| breadth_depth.rs | 198 `check_breadth_depth` | ports + 점검 request |
| context_assembler.rs | 365 `share_summary`, 811 `private_question`, 927 `breadth_depth_check` | 각 내부 조립 입력 params |
| expert_exchange.rs | 241 `answer_expert_request`, 327 `decline_expert_request`, 415 `withdraw_expert_answer`, 487 `withdraw_expert_request` | ExpertExchangePorts + 각 request |
| expert_request.rs | 191 `request_expert_clarification`, 325 `dispatch_expert_request` | ExpertRequestPorts + 각 request |
| sharing.rs | 889 `handle_share_items`, 1012 `handle_stop_sharing` | sharing ports + 기존 wire request |
| workbench.rs | 1823 `handle_workbench`, 1873 `handle_workbench_inner` | workbench ports + 기존 wire request |
| `crates/application/tests/projection_drop_rebuild.rs` | 5 파일 수준, `append_comment` | AppendCommentPorts/Request |
| `xtask/tests/projection_two_pole.rs` | 5 파일 수준, `append_event` | AppendEventPorts/Request |

- `agreement.rs`, `attention/{mod,items}.rs`: 내부 `AgreementRead`가 wire와 같은 순서의 ids를 가지고, attention은 zip으로 id를 사용한다. 외부 읽기는 id 목록을 만들지 않는 경로를 써 불필요한 할당을 피한다.
- `application/src/lib.rs`, web/server 및 application·adapter 테스트·testkit 호출부: 새 묶음 시그니처로 전환한다.

## Tasks & Acceptance

- 위 23개 예외를 모두 제거한다. 동작·계약 변경이 필요한 예외는 현재 발견되지 않았다.
- Given 기존 명령과 helper 입력, when 구조체로 옮긴 뒤 실행하면, then 기존 테스트 개수·단정·결과가 같다.
- Given topic agreement를 읽는 일반 구성원, when 응답을 받으면, then 기존 wire 그대로이며 추가 UUID가 없다. attention은 handle 비교 없이 내부 id로 이견을 찾는다.
- Given 최종 소스, when `crates`와 `xtask`에서 allow를 검색하면, then 0건이다. `.hex` 변경도 0건이다.
- 요청된 최종 검증: pg/turso workspace check, application 전체 test, web/server server-feature test, 변경 호출부 adapter 대상 test, workspace/wasm clippy `-D warnings`, fmt. persistence port는 변경하지 않으므로 conformance 재실행은 필요 없다. DOM 변경이 없으므로 compose e2e는 하지 않는다.

## Implementation Notes

23개 allow를 모두 제거했다(최종 crates·xtask 검색 0건, 남긴 예외 없음). 서비스 21곳과 테스트 helper 2곳을 처리했다. `.hex` 변경은 0건이고 변경 Rust 파일의 테스트 attribute·assert 매크로 개수는 baseline과 모두 같다. 테스트 추가·삭제·단정 변경은 없다.

**구현:** `AiSessionModelPorts`/`AiSessionCommandPorts`와 각 request, `ExpertExchangePorts`/`ExpertRequestPorts`와 각 request, `WorkbenchCommandPorts`, `ShareItemsPorts`, `StopSharingPorts`, `ArtifactLinkPorts`, `StoreAttachmentPorts`/`StoreAttachmentRequest`로 전환했다. assembler는 `ShareSummaryInput`, `PrivateQuestionInput`, `BreadthDepthCheckInput`을 받는다. agreement 내부 명령은 `AgreementCommandPorts`, projection helper는 `AppendCommentPorts`/`AppendCommentRequest`, `AppendEventPorts`/`AppendEventRequest`를 쓴다. web/server/CLI와 adapter·application 테스트·testkit 호출부를 모두 옮겼다.

**개인정보:** `AgreementRead`는 pub(crate)이며 Serialize가 없다. 내부 읽기만 wire와 동일 loop에서 ids를 수집하고 attention이 zip으로 연결한다. 공개 read/read_reflected는 `read_internal::<false>`로 id 목록을 할당하지 않는다. wire·API·DOM과 snapshot 읽기 수는 같다.

**검증 중 수정:** 최초 workspace check에서 join/저장된 future에 임시 ports를 빌려 주던 7곳이 E0716으로 실패했다. named binding으로 수명을 연장하고 같은 check가 통과했다. 단정·request 값·평가 순서는 유지했다.

로그 루트: `/tmp/ideapot-52-cleanup-20261102/`. 시간은 명령 전체 시간이다. 각 로그의 Cargo Finished와 test result에 빌드·실행 시간이 따로 있으므로 긴 전체 시간을 test runtime으로 해석하지 않는다.

| 명령 | exit | 초 | 로그·결과 |
|---|---:|---:|---|
| `cargo metadata --no-deps --format-version 1` | 0 | 0.05 | `metadata.log` |
| `cargo fmt --all` 최초 | 0 | 0.94 | `fmt.log` |
| `cargo check --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso` 최초 | 101 | 21.69 | `workspace-check.log` |
| 같은 workspace check 수정 뒤 | 0 | 2.39 | `workspace-check-fixed.log` |
| `cargo test -p ideapot-application` | 0 | 30.11 | `application-tests.log`, 503 passed |
| `cargo test -p ideapot-web --features server` | 0 | 21.57 | `web-server-tests.log`, 139 passed |
| `cargo test -p ideapot-server --features server` | 0 | 2332.08 | `server-tests.log`, 50 passed |
| `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55434/postgres cargo test -p ideapot-adapters --features pg --test pg_ai_session --test pg_understanding --test pg_workbench --test pg_context_change -- --ignored` | 0 | 21.29 | `pg-caller-tests.log`, 5 passed |
| `cargo test -p ideapot-adapters --features turso --test turso_tracer` | 0 | 41.13 | `turso-caller-tests.log`, 13 passed, 1 child fixture ignored(부모 cross-process 테스트가 실행) |
| `cargo clippy --workspace --all-targets --features ideapot-adapters/pg,ideapot-adapters/turso -- -D warnings` | 0 | 26.83 | `workspace-clippy.log` |
| `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings` | 0 | 6.71 | `wasm-clippy.log` |
| `cargo fmt --all` 최종 | 0 | 0.96 | `fmt-final.log` |
| `cargo fmt --check` | 0 | 0.87 | `fmt-check.log` |
| `cargo test -p xtask --test projection_two_pole` | 0 | 37.51 | `xtask-projection-test.log` |
| `git cat-file -e a1b574bdbe8354366cf5c2ad106a117c24c75a6d^{commit}` | 0 | 0.00 | `baseline-exists.log` |
| `git merge-base --is-ancestor a1b574bdbe8354366cf5c2ad106a117c24c75a6d HEAD` | 0 | 0.00 | `baseline-ancestor.log` |

`git rev-parse HEAD`가 front matter의 40자리 SHA를 반환했다. printenv에서 지정된 target/sccache와 RUST_LOG=debug를 확인하고 검증에서는 RUST_LOG를 제거했다. Eval subprocess의 상속 환경이 비어 지정된 세 build 변수만 동일 값으로 복구하고 RUST_BACKTRACE=1을 썼다. df로 target·로그 여유 공간을 확인했고 docker inspect에서 PG·RustFS는 running이었다. git diff의 `.hex` 이름 목록은 비었고 변경 Rust 파일의 baseline/현재 테스트·assert 개수 비교는 차이 0건이었다. 최종 allow grep도 0건이다.

**미실행:** persistence port 변경이 없어 PG/Turso 전체 persistence conformance를 재실행하지 않았다(application memory conformance는 통과). DOM 변경이 없어 compose e2e는 하지 않았다. workspace 전체 test·repo-wide xtask gate는 targeted 범위 밖이다. 다른 plan·persistence port는 변경하지 않았다. commit/stage 없이 요청대로 in-progress를 유지한다.

## Design Notes

엔트리의 “agreement wire 구성원 id”보다 4.8 개인정보 경계를 우선하여 내부 carrier를 선택했다. 직렬화 DTO·API 응답·DOM은 바뀌지 않고 attention 내부에 이미 있는 계정 식별자만 연결된다. id 목록은 wire의 관련 구성원 순서와 동일한 BTreeSet 순회에서 만들어 handle 충돌이나 표시명 변경에 의존하지 않는다.

## Plan Change Log

- 2026-11-02: 사용자 지시에 따라 21 application site 외의 같은 패턴 테스트 2곳을 포함했다. 공유 wire id 추가는 하지 않고 내부 carrier로 대체했다. 요청된 targeted gate만 실행하고 compose e2e는 제외한다.

## Review Triage Log

- quick: 읽기 전용 reviewer가 diff·주변 코드에서 인자 순서, 내부 id carrier 비직렬화, wire·단정·golden 불변을 확인했으며 findings 없음. transient E0716은 이후 실제 check로 발견·수정하고 재검증했다. 미룬 finding은 없다.

## Auto Run Result

- 결과: built. 2026-11-02.
- 게이트(전부 통과): fmt, clippy(+s3/extract), workspace_test 1219 passed, local_blob, s3_blob, extraction, pg_ignored, conformance(memory/PG/Turso), xtask_verify, wasm_build, wasm_clippy, license, e2e_pg 76 passed, e2e_turso 76 passed.
- Turso e2e 첫 실행에서 기존 `topic-workbench.spec.ts:321`(오래된 purpose 초안이 라이브 갱신 뒤 유지되는지)가 한 번 실패했으나 같은 단계 재실행에서 통과했다. 이 변경은 DOM을 바꾸지 않는 인자 묶음 정리이고 PG e2e는 통과했으므로 간헐 flake로 기록하며, 재발하면 조사한다.
- `#[allow(clippy::too_many_arguments)]` 23곳 → 0곳. golden 변경 없음. attention의 handle 역매핑은 직렬화하지 않는 내부 `AgreementRead`로 대체(wire는 handles-only 그대로).
